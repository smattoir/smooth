//! Apple-inspired Liquid Glass optics on the Windows compositor:
//! 1. Live GPU curved-bezel refraction & colour vibrancy boost (`CompositionMaskBrush` + `HostBackdropBrush`).
//! 2. Procedural SDF curved glass Fresnel bevel with chromatic RGB diffraction/dispersion (`CompositionNineGridBrush`).
//! 3. Cursor-reactive specular sheen & interactive rim flare (`CompositionRadialGradientBrush` tracking the pointer).
//!
//! Fork-owned module; `glass.rs` only keeps a single optional handle and delegates all work here.
use crate::effect::Effect;
use crate::gfx::Gfx;
use crate::glass::{fade, ui_color, Backdrop, Glass, GlassStyle};
use crate::painter::Painter;
use smooth_shapes::color::{rgb, Color, Palette};
use smooth_shapes::{rect, Rect};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;
use windows::core::*;
use windows::Graphics::Effects::IGraphicsEffectSource;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

/// Optical parameters for Liquid Glass on Smooth's own surfaces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiquidOptics {
    /// Colour saturation through the live backdrop blur (`1.0..=2.0`).
    pub vivid: f32,
    /// Strength of curved-bezel refraction and chromatic diffraction (`0.0..=1.0`).
    /// `0.0` keeps Smooth's standard glass.
    pub refract: f32,
    /// Specular shine intensity (`0.0..=1.0`).
    pub shine: f32,
    /// Optional glass tint colour (`None` = pure crystal).
    pub tint: Option<Color>,
    /// Intensity of `tint` (`0.0..=1.0`).
    pub tint_strength: f32,
    /// Light that follows the pointer (`0.0` = none, `1.0` = full, more is brighter).
    pub glow: f32,
}
impl Default for LiquidOptics {
    fn default() -> Self {
        Self { vivid: 1.55, refract: 0.0, shine: 0.65, tint: None, tint_strength: 0.0, glow: 0.0 }
    }
}

#[derive(Default)]
pub(crate) struct LiquidStyle {
    pub(crate) optics: LiquidOptics,
    pub(crate) scale: f32,
    lens_mask: Option<CompositionNineGridBrush>,
    bezel: Option<CompositionNineGridBrush>,
}
impl LiquidStyle {
    pub(crate) fn vivid(&self, dark: bool) -> f32 {
        if self.scale > 0.0 {
            self.optics.vivid.clamp(1.0, 2.0)
        } else if dark {
            1.55
        } else {
            1.35
        }
    }
    pub(crate) fn active(&self) -> bool {
        self.optics.refract > 0.01 && self.bezel.is_some()
    }
}

/// Glass no higher than this has no room for the bevel: its two edges would lie on each other.
const SMALL: f32 = 31.0;

impl GlassStyle {
    /// Attach Liquid Glass optical textures and dynamic backdrop saturation to this shared `GlassStyle`.
    pub fn with_liquid(mut self, gfx: &Rc<Gfx>, scale: f32, dark: bool, optics: LiquidOptics) -> Result<Self> {
        let mut ls = LiquidStyle { optics, scale, lens_mask: None, bezel: None };
        if optics.refract > 0.01 {
            let band = (13.0 * scale).round().max(8.0);
            let corner = (22.0 * scale).round().max(12.0);
            let inset = (band + corner).round();
            let n = (inset * 2.0) as u32 + 4;

            let mask_px = lens_mask_pixels(n, band, corner);
            let mask_layer = gfx.layer()?;
            mask_layer.paint(n as f32, n as f32, 1.0, |p| p.raw(n, n, &mask_px))?;
            mask_layer.stretch()?;
            let mask_nine = gfx.compositor.CreateNineGridBrush()?;
            mask_nine.SetInsets(inset)?;
            mask_nine.SetSource(mask_layer.brush())?;
            ls.lens_mask = Some(mask_nine);

            let bezel_px = bezel_pixels(n, band, corner, scale, dark, optics);
            let bezel_layer = gfx.layer()?;
            bezel_layer.paint(n as f32, n as f32, 1.0, |p| p.raw(n, n, &bezel_px))?;
            bezel_layer.stretch()?;
            let bezel_nine = gfx.compositor.CreateNineGridBrush()?;
            bezel_nine.SetInsets(inset)?;
            bezel_nine.SetSource(bezel_layer.brush())?;
            ls.bezel = Some(bezel_nine);
        }
        self.liquid = ls;
        Ok(self)
    }
}

/// Per-`Glass` compositor visuals for Liquid Glass refraction, chromatic bevel and cursor-reactive specular light.
pub(crate) struct LiquidLayer {
    lens: SpriteVisual,
    bezel: SpriteVisual,
    glow: SpriteVisual,
    glow_brush: CompositionRadialGradientBrush,
    flare: ShapeVisual,
    flare_brush: CompositionRadialGradientBrush,
    lit: Cell<bool>,
    glows: Cell<bool>,
    scale: Cell<f32>,
    enabled: Cell<bool>,
}

impl LiquidLayer {
    fn new(glass: &Glass) -> Result<Self> {
        let c = &glass.gfx.compositor;
        let overlay = glass.overlay;

        let pos3 = glass.expr(h!("Vector3(g.px - g.w * g.ax, g.py - g.h * g.ay, 0)"))?;
        let size = glass.expr(h!("Vector2(g.w, g.h)"))?;

        let lens = c.CreateSpriteVisual()?;
        lens.StartAnimation(h!("Offset"), &pos3)?;
        lens.StartAnimation(h!("Size"), &size)?;
        lens.SetIsVisible(false)?;
        // Above backdrop (and optional frost), below tint.
        glass.tint.Parent()?.Children()?.InsertBelow(&lens, &glass.tint)?;

        let bezel = c.CreateSpriteVisual()?;
        bezel.StartAnimation(h!("Offset"), &pos3)?;
        bezel.StartAnimation(h!("Size"), &size)?;
        bezel.SetIsVisible(false)?;
        // Above tint, below UI content so text and icons stay crisp.
        glass.tint.Parent()?.Children()?.InsertAbove(&bezel, &glass.tint)?;

        let glow = c.CreateSpriteVisual()?;
        glow.SetSize(Vector2 { X: overlay.0, Y: overlay.1 })?;
        glow.SetOpacity(0.0)?;
        let glow_brush = c.CreateRadialGradientBrush()?;
        glow_brush.SetMappingMode(CompositionMappingMode::Absolute)?;
        glow.SetBrush(&glow_brush)?;
        glass.tint.Parent()?.Children()?.InsertAbove(&glow, &bezel)?;

        let flare = c.CreateShapeVisual()?;
        flare.SetSize(Vector2 { X: overlay.0, Y: overlay.1 })?;
        flare.SetOpacity(0.0)?;
        let shape = c.CreateSpriteShapeWithGeometry(&glass.line_geo)?;
        shape.SetStrokeThickness(2.0)?;
        let flare_brush = c.CreateRadialGradientBrush()?;
        flare_brush.SetMappingMode(CompositionMappingMode::Absolute)?;
        shape.SetStrokeBrush(&flare_brush)?;
        flare.Shapes()?.Append(&shape)?;
        glass.root.Children()?.InsertAbove(&flare, &glass.rim)?;

        Ok(Self { lens, bezel, glow, glow_brush, flare, flare_brush, lit: Cell::new(false), glows: Cell::new(false), scale: Cell::new(1.0), enabled: Cell::new(false) })
    }

    fn apply(&self, gfx: &Rc<Gfx>, s: &GlassStyle, p: &Palette, small: bool) -> Result<()> {
        let c = &gfx.compositor;
        let ls = &s.liquid;
        let active = ls.active() && p.edge.is_none() && !small;
        self.enabled.set(active);
        if !active {
            self.lens.SetIsVisible(false)?;
            self.bezel.SetIsVisible(false)?;
            self.glow.SetIsVisible(false)?;
            self.flare.SetIsVisible(false)?;
            self.lit.set(false);
            return Ok(());
        }
        let scale = ls.scale.max(1.0);
        self.scale.set(scale);
        let o = ls.optics;
        let refract = o.refract.clamp(0.0, 1.0);
        let shine = o.shine.clamp(0.0, 1.0);

        // 1. Live GPU curved-bezel refraction / caustic concentration on Backdrop::Live.
        let live_lens = matches!(s.backdrop, Backdrop::Live) && ls.lens_mask.is_some();
        if live_lens {
            if let (Some(mask), Ok(behind)) = (&ls.lens_mask, c.CreateHostBackdropBrush()) {
                let src = CompositionEffectSourceParameter::Create(h!("behind"))?;
                let sat = Effect::saturation(src.cast::<IGraphicsEffectSource>()?, (o.vivid + 0.35 * refract).clamp(0.0, 2.0));
                let exp = Effect::exposure(sat.cast::<IGraphicsEffectSource>()?, ((if p.dark { 0.24 } else { 0.14 }) * refract).clamp(-2.0, 2.0));
                let fx_brush = c.CreateEffectFactory(&exp)?.CreateBrush()?;
                fx_brush.SetSourceParameter(h!("behind"), &behind)?;
                let masked = c.CreateMaskBrush()?;
                masked.SetSource(&fx_brush)?;
                masked.SetMask(mask)?;
                self.lens.SetBrush(&masked)?;
                self.lens.SetOpacity((0.75 * refract).clamp(0.0, 1.0))?;
                self.lens.SetIsVisible(true)?;
            } else {
                self.lens.SetIsVisible(false)?;
            }
        } else {
            self.lens.SetIsVisible(false)?;
        }

        // 2. Procedural SDF Fresnel bevel + chromatic RGB diffraction.
        if let Some(bezel) = &ls.bezel {
            self.bezel.SetBrush(bezel)?;
            self.bezel.SetOpacity(1.0)?;
            self.bezel.SetIsVisible(true)?;
        }

        // 3. Cursor-reactive specular surface sheen + prismatic rim flare.
        let glow = o.glow.clamp(0.0, 2.0);
        self.glows.set(glow > 0.01);
        if !self.glows.get() {
            self.lit.set(false);
            self.glow.SetIsVisible(false)?;
            return self.flare.SetIsVisible(false);
        }
        let tint_col = o.tint.unwrap_or(p.accent);
        let ts = if o.tint.is_some() { o.tint_strength.clamp(0.0, 1.0) } else { 0.0 };
        let glow_core = Color::WHITE.mix(tint_col, 0.26 * ts);
        let glow_peak = ((if p.dark { 0.14 + 0.14 * shine } else { 0.24 + 0.18 * shine }) * glow).min(1.0);
        let radius = 115.0 * scale;
        self.glow_brush.SetEllipseRadius(Vector2 { X: radius, Y: radius })?;
        let gs = self.glow_brush.ColorStops()?;
        gs.Clear()?;
        gs.Append(&c.CreateColorGradientStopWithOffsetAndColor(0.0, ui_color(glow_core.alpha(glow_peak)))?)?;
        gs.Append(&c.CreateColorGradientStopWithOffsetAndColor(0.42, ui_color(glow_core.alpha(glow_peak * 0.34)))?)?;
        gs.Append(&c.CreateColorGradientStopWithOffsetAndColor(1.0, ui_color(glow_core.alpha(0.0)))?)?;
        self.glow.SetIsVisible(true)?;

        let flare_r = 135.0 * scale;
        self.flare_brush.SetEllipseRadius(Vector2 { X: flare_r, Y: flare_r })?;
        let fs = self.flare_brush.ColorStops()?;
        fs.Clear()?;
        let core_a = ((0.58 + 0.38 * shine) * glow).min(1.0);
        let cyan = rgb(0x8ae0ff).mix(tint_col, 0.45 * ts);
        let rose = rgb(0xf5b2ff).mix(tint_col, 0.45 * ts);
        fs.Append(&c.CreateColorGradientStopWithOffsetAndColor(0.0, ui_color(Color::WHITE.alpha(core_a)))?)?;
        fs.Append(&c.CreateColorGradientStopWithOffsetAndColor(0.36, ui_color(cyan.alpha(core_a * 0.46)))?)?;
        fs.Append(&c.CreateColorGradientStopWithOffsetAndColor(0.72, ui_color(rose.alpha(core_a * 0.18)))?)?;
        fs.Append(&c.CreateColorGradientStopWithOffsetAndColor(1.0, ui_color(Color::WHITE.alpha(0.0)))?)?;
        if let Ok(shape) = self.flare.Shapes()?.GetAt(0).and_then(|s| s.cast::<CompositionSpriteShape>()) {
            shape.SetStrokeThickness((1.8 * scale).max(1.5))?;
        }
        self.flare.SetIsVisible(true)?;
        Ok(())
    }

    fn resize(&self, w: f32, h: f32) -> Result<()> {
        let s = Vector2 { X: w, Y: h };
        self.glow.SetSize(s)?;
        self.flare.SetSize(s)
    }

    fn bare(&self, on: bool, time: Duration) -> Result<()> {
        if !self.enabled.get() {
            return Ok(());
        }
        let target = if on { 0.0 } else { 1.0 };
        fade(&self.lens, None, if on { 0.0 } else { 0.75 }, time, Duration::ZERO)?;
        fade(&self.bezel, None, target, time, Duration::ZERO)?;
        if on && self.lit.replace(false) {
            fade(&self.glow, None, 0.0, time, Duration::ZERO)?;
            fade(&self.flare, None, 0.0, time, Duration::ZERO)?;
        }
        Ok(())
    }

    fn point(&self, at: Option<(f32, f32)>, r: Rect) -> Result<()> {
        if !self.enabled.get() || !self.glows.get() {
            return Ok(());
        }
        let reach = 145.0 * self.scale.get();
        let near = at.filter(|&(x, y)| x >= r.x - reach && x <= r.right() + reach && y >= r.y - reach && y <= r.bottom() + reach);
        match near {
            Some((x, y)) => {
                let pt = Vector2 { X: x, Y: y };
                self.glow_brush.SetEllipseCenter(pt)?;
                self.flare_brush.SetEllipseCenter(pt)?;
                if !self.lit.replace(true) {
                    fade(&self.glow, None, 1.0, Duration::from_millis(120), Duration::ZERO)?;
                    fade(&self.flare, None, 1.0, Duration::from_millis(120), Duration::ZERO)?;
                }
            }
            None => {
                if self.lit.replace(false) {
                    fade(&self.glow, None, 0.0, Duration::from_millis(220), Duration::ZERO)?;
                    fade(&self.flare, None, 0.0, Duration::from_millis(220), Duration::ZERO)?;
                }
            }
        }
        Ok(())
    }
}

impl Glass {
    /// How bright its edge is all around, and the light there that follows the pointer.
    pub(crate) fn shines(&self) -> (f32, Option<CompositionBrush>) {
        let l = self.liquid.borrow();
        let l = l.as_ref().filter(|l| l.enabled.get());
        (if l.is_some() { 0.34 } else { 0.0 }, l.filter(|l| l.glows.get()).and_then(|l| l.flare_brush.cast().ok()))
    }
    /// For tips: glass without the bevel. Say it before `style`.
    pub fn small(&self) {
        self.small.set(true);
    }
    pub(crate) fn style_liquid(&self, s: &GlassStyle, p: &Palette) -> Result<()> {
        if s.liquid.active() && !self.small.get() && p.edge.is_none() && self.liquid.borrow().is_none() {
            self.liquid.replace(Some(LiquidLayer::new(self)?));
        }
        if let Some(l) = &*self.liquid.borrow() {
            l.apply(&self.gfx, s, p, self.small.get())?;
        }
        Ok(())
    }
    pub(crate) fn resize_liquid(&self, w: f32, h: f32) -> Result<()> {
        if let Some(l) = &*self.liquid.borrow() {
            l.resize(w, h)?;
        }
        Ok(())
    }
    pub(crate) fn bare_liquid(&self, on: bool, time: Duration) -> Result<()> {
        if let Some(l) = &*self.liquid.borrow() {
            l.bare(on, time)?;
        }
        Ok(())
    }
    /// Update cursor-reactive Liquid Glass specular highlight and rim flare (physical overlay pixels).
    pub fn pointer(&self, at: Option<(f32, f32)>) {
        if let Some(l) = &*self.liquid.borrow() {
            let _ = l.point(at, self.target().rect);
        }
    }
}

/// Signed distance and outward unit normal for a rounded rectangle centred at `(half, half)`.
fn sd_round_rect(x: f32, y: f32, half: f32, corner: f32) -> (f32, f32, f32) {
    let sx = x - half;
    let sy = y - half;
    let (ax, ay) = (sx.abs(), sy.abs());
    let inner = (half - corner).max(0.0);
    let (qx, qy) = (ax - inner, ay - inner);
    let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - corner;
    let (nx, ny) = if qx > 0.0 || qy > 0.0 {
        let len = qx.max(0.0).hypot(qy.max(0.0)).max(1e-5);
        ((qx.max(0.0) / len).copysign(sx), (qy.max(0.0) / len).copysign(sy))
    } else if qx > qy {
        (1.0f32.copysign(sx), 0.0)
    } else {
        (0.0, 1.0f32.copysign(sy))
    };
    (d, nx, ny)
}

/// Procedural alpha mask for the curved-bezel optical refraction ring (premultiplied BGRA).
pub(crate) fn lens_mask_pixels(n: u32, band: f32, corner: f32) -> Vec<u8> {
    let half = n as f32 / 2.0;
    let mut out = Vec::with_capacity((n * n * 4) as usize);
    for y in 0..n {
        for x in 0..n {
            let (d, _, _) = sd_round_rect(x as f32 + 0.5, y as f32 + 0.5, half, corner);
            let depth = -d;
            let a = if depth <= 0.0 || depth >= band {
                0.0
            } else {
                // Smooth convex lens profile peaking near the outer curved rim.
                let t = 1.0 - (depth / band).clamp(0.0, 1.0);
                let edge_aa = (depth / 1.0).clamp(0.0, 1.0);
                (t * t * (3.0 - 2.0 * t) * edge_aa).clamp(0.0, 1.0)
            };
            let q = (a * 255.0).round() as u8;
            out.extend_from_slice(&[q, q, q, q]);
        }
    }
    out
}

/// Procedural SDF Fresnel double-bezel + chromatic RGB diffraction + inner caustic (premultiplied BGRA).
pub(crate) fn bezel_pixels(n: u32, band: f32, corner: f32, scale: f32, dark: bool, o: LiquidOptics) -> Vec<u8> {
    let half = n as f32 / 2.0;
    let refract = o.refract.clamp(0.0, 1.0);
    let shine = o.shine.clamp(0.0, 1.0);
    let ts = if o.tint.is_some() { o.tint_strength.clamp(0.0, 1.0) } else { 0.0 };
    let tc = o.tint.unwrap_or(Color::WHITE);
    let mut out = Vec::with_capacity((n * n * 4) as usize);

    for y in 0..n {
        for x in 0..n {
            let (d, nx, ny) = sd_round_rect(x as f32 + 0.5, y as f32 + 0.5, half, corner);
            let depth = -d;
            if depth <= 0.0 || depth >= band {
                out.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let aa = depth.clamp(0.0, 1.0);
            let norm = (depth / band).clamp(0.0, 1.0);
            let fresnel = (1.0 - norm).powf(2.35);

            // Apple Liquid Glass signature double-bezel lighting: crisp top-left key light + bottom-right bounce.
            let key = (nx * -0.58 + ny * -0.81).max(0.0).powf(1.55);
            let bounce = (nx * 0.58 + ny * 0.81).max(0.0).powf(2.15) * 0.52;
            let ridge_pos = 1.35 * scale;
            let ridge_w = (1.15 * scale).max(1.0);
            let ridge = (-((depth - ridge_pos) / ridge_w).powi(2)).exp();

            let spec = (ridge * (0.28 + 0.72 * (key + bounce)) + fresnel * (0.12 + 0.44 * (key + bounce * 0.8))) * (0.35 + 0.65 * shine) * refract;

            // Chromatic RGB dispersion along the curved bevel (slightly different optical focal depths for R/G/B).
            let disp_shift = 1.15 * scale;
            let lobe = |shift: f32| -> f32 {
                let z = (depth - (2.4 * scale + shift)) / (1.85 * scale).max(1.2);
                (-z * z).exp()
            };
            let graze = (nx.abs() * ny.abs() * 2.2 + (nx * -0.7 + ny * -0.7).abs() * 0.55).clamp(0.0, 1.0);
            let disp = 0.24 * refract * graze;
            let dr = lobe(-disp_shift) * disp;
            let dg = lobe(0.0) * disp * 0.65;
            let db = lobe(disp_shift) * disp * 1.15;

            // Soft inner caustic tinted by optional Liquid Glass tint.
            let caustic_a = fresnel * fresnel * (if dark { 0.14 } else { 0.18 }) * refract;
            let tint_mix = 0.55 * ts;

            let mut r = spec + dr + caustic_a * (1.0 - tint_mix + tint_mix * tc.r);
            let mut g = spec + dg + caustic_a * (1.0 - tint_mix + tint_mix * tc.g);
            let mut b = spec + db + caustic_a * (1.0 - tint_mix + tint_mix * tc.b);

            if !dark {
                // On light wallpapers, keep specular bright white and dispersion gentle.
                r *= 0.88;
                g *= 0.90;
                b *= 0.94;
            }
            let a = (spec * 0.72 + dr.max(dg).max(db) * 0.85 + caustic_a).clamp(0.0, 0.88) * aa;
            // Premultiplied BGRA output (each channel <= alpha).
            let q = |v: f32| (v.clamp(0.0, a) * 255.0).round() as u8;
            out.extend_from_slice(&[q(b * aa), q(g * aa), q(r * aa), (a * 255.0).round() as u8]);
        }
    }
    out
}

/// Offscreen Direct2D approximation of the Liquid Glass bevel + chromatic diffraction for `--render` previews.
pub fn paint_preview(p: &Painter, r: Rect, radius: f32, dark: bool, o: LiquidOptics) {
    let refract = o.refract.clamp(0.0, 1.0);
    if refract <= 0.01 || r.h <= SMALL {
        return;
    }
    let shine = o.shine.clamp(0.0, 1.0);
    let inner = r.inset(1.5, 1.5);
    let ir = (radius - 1.5).max(0.0);
    // Top specular glass catchlight band.
    let top_h = (r.h * 0.34).min(24.0);
    p.fill_gradient(rect(inner.x, inner.y, inner.w, top_h), ir, &[(0.0, Color::WHITE.alpha((if dark { 0.16 } else { 0.34 }) * (0.4 + 0.6 * shine) * refract)), (1.0, Color::WHITE.alpha(0.0))], false);
    // Subtle chromatic diffraction inner rims (cyan top-left -> rose-violet bottom-right).
    let cyan = rgb(0x8ae0ff).alpha((if dark { 0.34 } else { 0.24 }) * refract);
    let rose = rgb(0xf5b2ff).alpha((if dark { 0.24 } else { 0.18 }) * refract);
    p.stroke(r.inset(1.5, 1.5), (radius - 1.5).max(0.0), 1.2, cyan);
    p.stroke(r.inset(3.0, 3.0), (radius - 3.0).max(0.0), 1.0, rose);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glass::Shape;
    use windows::Win32::System::WinRT::*;

    #[test]
    fn lens_mask_is_transparent_in_the_middle_and_bright_on_the_bezel() {
        let n = 80;
        let px = lens_mask_pixels(n, 12.0, 20.0);
        let alpha = |x: u32, y: u32| px[((y * n + x) * 4 + 3) as usize];
        assert_eq!(alpha(n / 2, n / 2), 0, "flat interior has no bezel distortion");
        assert!(alpha(n / 2, 2) > 150, "curved rim has strong lens mask");
        assert!(alpha(n / 2, n - 3) > 150, "bottom rim has strong lens mask");
    }

    #[test]
    fn bezel_has_chromatic_diffraction_and_clear_center() {
        let n = 80;
        let o = LiquidOptics { vivid: 1.7, refract: 0.85, shine: 0.8, tint: Some(rgb(0x60a5fa)), tint_strength: 0.3, glow: 1.0 };
        let px = bezel_pixels(n, 14.0, 20.0, 1.0, true, o);
        let at = |x: u32, y: u32| {
            let i = ((y * n + x) * 4) as usize;
            (px[i], px[i + 1], px[i + 2], px[i + 3])
        };
        assert_eq!(at(n / 2, n / 2), (0, 0, 0, 0), "center stays crystal clear");
        let top_edge = at(n / 2, 2);
        assert!(top_edge.3 > 40, "top specular rim is visible: {top_edge:?}");
        // Verify premultiplied BGRA invariant (no channel exceeds alpha).
        for chunk in px.as_chunks::<4>().0 {
            assert!(chunk[0] <= chunk[3] && chunk[1] <= chunk[3] && chunk[2] <= chunk[3]);
        }
    }

    #[test]
    fn liquid_glass_composes_without_error() {
        let _queue = unsafe {
            let _ = RoInitialize(RO_INIT_SINGLETHREADED);
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let gfx = Gfx::new().unwrap();
        let optics = LiquidOptics { vivid: 1.75, refract: 0.85, shine: 0.8, tint: Some(rgb(0x60a5fa)), tint_strength: 0.25, glow: 1.0 };
        let style = GlassStyle::new(&gfx, Backdrop::Live, 1.25, (0.6, 1.0), (0.0, 1.0)).unwrap().with_liquid(&gfx, 1.25, true, optics).unwrap();
        let glass = Glass::new(&gfx, (1920.0, 1080.0)).unwrap();
        let pal = Palette::new(true, rgb(0x60a5fa), 0.30);
        glass.style(&style, &pal).unwrap();
        glass.move_to(Shape { rect: rect(200.0, 980.0, 400.0, 48.0), radius: 24.0 }, None).unwrap();
        glass.pointer(Some((300.0, 1000.0)));
        glass.pointer(None);
        glass.resize_overlay(2560.0, 1440.0).unwrap();
        glass.bare(true, Duration::ZERO).unwrap();
        glass.bare(false, Duration::ZERO).unwrap();
    }
}
