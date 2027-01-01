//! A single paint shared by all the glass on a display. Only the two ribbons
//! move. No shell timer, surface uploads or per-island animation on each frame.
use crate::glass::{span, ui_color, GlassStyle};
use crate::{Bitmap, Gfx, Painter};
use smooth_shapes::color::{Color, Palette};
use smooth_shapes::Rect;
use std::{f32::consts::TAU, rc::Rc, time::Duration};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

#[derive(Default)]
pub enum Finish {
    #[default]
    Plain,
    Gradient {
        stops: Vec<(f32, Color)>,
        crisp_edges: bool,
    },
    Aurora([Color; 2]),
}

impl GlassStyle {
    pub fn with_finish(mut self, gfx: &Rc<Gfx>, p: &Palette, finish: Finish, moving: bool) -> Self {
        self.sky = match &finish {
            // Older compositors can still use the ordinary two-tone tint.
            Finish::Aurora(colors) => sky(gfx, p, *colors, moving).ok(),
            _ => None,
        };
        self.finish = finish;
        self
    }

    /// The common row uses absolute coordinates so the padding for its shadow
    /// does not displace reflections. Panels use the bounds of their own glass.
    pub(crate) fn tint_brush(&self, c: &Compositor, p: &Palette, band: Option<(f32, f32, f32)>) -> Result<CompositionBrush> {
        if let Some(sky) = &self.sky {
            if let Some((top, bottom, height)) = band {
                let b = c.CreateSurfaceBrushWithSurface(&sky.Surface()?)?;
                b.SetStretch(CompositionStretch::Fill)?;
                b.SetVerticalAlignmentRatio(0.0)?;
                // Allow for the rise of the dock and the swell of the islands.
                let bleed = (bottom - top) * 0.24;
                b.SetScale(Vector2 { X: 1.0, Y: (bottom - top + 2.0 * bleed) / height })?;
                b.SetOffset(Vector2 { X: 0.0, Y: top - bleed })?;
                return b.cast();
            }
            return sky.cast();
        }
        let t = c.CreateLinearGradientBrush()?;
        if band.is_some() {
            t.SetMappingMode(CompositionMappingMode::Absolute)?;
        }
        let (start, end, _) = band.unwrap_or((0.0, 1.0, 1.0));
        t.SetStartPoint(Vector2 { X: 0.0, Y: start })?;
        t.SetEndPoint(Vector2 { X: 0.0, Y: end })?;
        let plain = [(0.0, p.tint.0), (1.0, p.tint.1)];
        let list = t.ColorStops()?;
        for &(at, col) in self.finish.stops(&plain) {
            list.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(col))?)?;
        }
        t.cast()
    }
}

const WIDTH: u32 = 512;
const HEIGHT: u32 = 96;
const PERIODS: [f32; 2] = [18.0, 27.0];

/// A periodic profile with a bright lower edge and light falling off upwards.
/// Duplicate the same period byte for byte for a seamless compositor loop.
fn ribbon(w: u32, h: u32, color: Color, second: bool) -> Vec<u8> {
    let mut px = vec![0; (w * h * 4) as usize];
    for x in 0..w {
        let t = TAU * (x as f32 + 0.5) / w as f32 + if second { 2.1 } else { 0.0 };
        let crest = 0.58 + 0.19 * t.sin() + 0.087 * (2.0 * t + 0.6).sin() + 0.042 * (4.0 * t).cos();
        let ray = 0.87 + 0.08 * (t * 49.0).sin() + 0.05 * (t * 93.0).cos();
        let intensity = (0.63 + 0.32 * (t + 0.8).cos()) * ray;
        for y in 0..h {
            let d = crest - (y as f32 + 0.5) / h as f32;
            let fall = if d < 0.0 { 14.0 } else { 3.8 };
            let alpha = intensity * (0.27 * (-d.abs() * fall).exp() + 0.12 * (-d.abs() * 48.0).exp());
            let q = |v: f32| (v * alpha * 255.0).round() as u8;
            let i = ((y * w + x) * 4) as usize;
            px[i..i + 4].copy_from_slice(&[q(color.b), q(color.g), q(color.r), q(1.0)]);
        }
    }
    px
}

fn sky(gfx: &Rc<Gfx>, p: &Palette, colors: [Color; 2], moving: bool) -> Result<CompositionSurfaceBrush> {
    let c = &gfx.compositor;
    let (w, h) = (WIDTH as f32, HEIGHT as f32);
    let background = gfx.layer()?;
    background.paint(w, h, 1.0, |d| d.fill_gradient(d.area(), 0.0, &[(0.0, p.tint.0), (1.0, p.tint.1)], false))?;
    let layers = background.visual.Children()?;
    for (i, color) in colors.into_iter().enumerate() {
        let pixels = ribbon(WIDTH, HEIGHT, color, i == 1);
        let light = gfx.layer()?;
        light.paint(w, h, 1.0, |d| d.raw(WIDTH, HEIGHT, &pixels))?;
        let row = c.CreateContainerVisual()?;
        row.SetSize(Vector2 { X: w * 2.0, Y: h })?;
        for x in [0.0, w] {
            let v = c.CreateSpriteVisual()?;
            v.SetSize(Vector2 { X: w, Y: h })?;
            v.SetOffset(Vector3 { X: x, Y: 0.0, Z: 0.0 })?;
            v.SetBrush(light.brush())?;
            row.Children()?.InsertAtTop(&v)?;
        }
        if moving {
            let anim = c.CreateVector3KeyFrameAnimation()?;
            for t in [0.0, 1.0] {
                let x = if i == 0 { -w * t } else { -w * (1.0 - t) };
                anim.InsertKeyFrameWithEasingFunction(t, Vector3 { X: x, Y: 0.0, Z: 0.0 }, &c.CreateLinearEasingFunction()?)?;
            }
            anim.SetDuration(span(Duration::from_secs_f32(PERIODS[i])))?;
            anim.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            row.StartAnimation(h!("Offset"), &anim)?;
        }
        layers.InsertAtTop(&row)?;
    }
    let surface = c.CreateVisualSurface()?;
    surface.SetSourceVisual(&background.visual)?;
    surface.SetSourceSize(Vector2 { X: w, Y: h })?;
    let brush = c.CreateSurfaceBrushWithSurface(&surface)?;
    brush.SetStretch(CompositionStretch::Fill)?;
    Ok(brush)
}

impl Finish {
    fn stops<'a>(&'a self, plain: &'a [(f32, Color)]) -> &'a [(f32, Color)] {
        match self {
            Self::Gradient { stops, .. } if !stops.is_empty() => stops,
            _ => plain,
        }
    }

    pub fn preview(&self, d: &Painter, r: Rect, radius: f32, p: &Palette, seconds: f32) {
        let plain = [(0.0, p.tint.0), (1.0, p.tint.1)];
        d.fill_gradient(r, radius, self.stops(&plain), false);
        if let Self::Aurora(colors) = self {
            let (w, h) = if r.w < 180.0 { (128, 48) } else { (WIDTH, HEIGHT) };
            for (i, color) in colors.iter().enumerate() {
                let mut px = ribbon(w, h, *color, i == 1);
                let by = (seconds / PERIODS[i] * w as f32).round() as i32;
                let offset = (if i == 0 { by } else { -by }).rem_euclid(w as i32) as usize;
                for line in px.chunks_exact_mut(w as usize * 4) {
                    line.rotate_left(offset * 4);
                }
                d.texture(&Bitmap::new(w, h, px), r, radius);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_shapes::color::rgb;

    #[test]
    fn aurora_panels_and_joins_share_one_source_and_the_preview_loops() -> Result<()> {
        use crate::Backdrop;
        use windows::Win32::System::WinRT::*;
        let _queue = unsafe {
            let _ = RoInitialize(RO_INIT_SINGLETHREADED);
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?
        };
        let gfx = Gfx::new()?;
        let p = Palette::new(true, rgb(0x62f2ce), 0.84);
        let finish = Finish::Aurora([p.accent, rgb(0xb594ff)]);
        let style = GlassStyle::new(&gfx, Backdrop::Solid, 1.0, (0.0, 1.0), (0.0, 1.0))?.with_finish(&gfx, &p, finish, true);
        let panel: CompositionSurfaceBrush = style.tint_brush(&gfx.compositor, &p, None)?.cast()?;
        let row: CompositionSurfaceBrush = style.tint_brush(&gfx.compositor, &p, Some((30.0, 70.0, 100.0)))?.cast()?;
        assert_eq!(panel.Surface()?, row.Surface()?);
        assert!(row.Offset()?.Y < 30.0 && row.Scale()?.Y > 0.4);
        let frame = |seconds| gfx.offscreen(256, 64, 1.0, |d| style.finish.preview(d, d.area(), 12.0, &p, seconds));
        let start = frame(0.0)?;
        assert!(start != frame(6.0)?);
        assert!(start == frame(54.0)?);
        Ok(())
    }
}
