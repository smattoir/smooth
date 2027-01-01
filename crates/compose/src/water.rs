//! The springs move the islands. A shared alpha field gives them one continuous glass surface.
use crate::effect::Effect;
use crate::gfx::Gfx;
use crate::glass::{go, put, ui_color, Backdrop, Glass, GlassStyle};
use crate::parts::Lens;
use crate::play::Carrier;
use crate::swell::formula;
use smooth_motion::Spring;
use smooth_shapes::color::{rgb, Color, Palette};
use std::cell::Cell;
use std::time::Duration;
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

type P = (f32, f32);

/// The islands on one side of the icons, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Side {
    /// Where the first one begins, seen from the icons, and how far they may grow until it moves.
    pub at: f32,
    pub first: f32,
    /// How far they may grow until the last one is at the edge of the screen, and where that is.
    pub all: f32,
    pub wall: f32,
    /// Whether there are any.
    pub any: bool,
}

/// What the wave does to both sides, worked out once for all islands.
pub(crate) struct Flow {
    props: CompositionPropertySet,
    sides: Cell<[Side; 2]>,
}
impl Flow {
    pub(crate) fn new(c: &Compositor, lens: &CompositionPropertySet) -> Result<Flow> {
        let props = c.CreatePropertySet()?;
        for n in ["pl", "pr", "tl", "tr", "fl", "fr", "nl", "nr", "bl", "br", "hl", "hr", "al", "ar", "sl", "sr"] {
            props.InsertScalar(&HSTRING::from(n), 0.0)?;
        }
        let set = |name: &str, e: &str| -> Result<()> {
            let x = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
            x.SetReferenceParameter(h!("l"), lens)?;
            x.SetReferenceParameter(h!("f"), &props)?;
            props.StartAnimation(&HSTRING::from(name), &x)
        };
        // How far the icons push, where the first island is then, and how much narrower that side has to get.
        set("pl", &format!("0 - {}", formula("(0 - l.x)")))?;
        set("pr", &formula("(l.w - l.x)"))?;
        set("al", "f.tl - Max(0, f.pl - f.fl)")?;
        set("ar", "f.tr + Max(0, f.pr - f.fr)")?;
        set("sl", "f.hl < 0.5 ? 1 : Max(1, f.al - f.bl) / (Max(1, f.al - f.bl) + Max(0, f.pl - f.nl))")?;
        set("sr", "f.hr < 0.5 ? 1 : Max(1, f.br - f.ar) / (Max(1, f.br - f.ar) + Max(0, f.pr - f.nr))")?;
        Ok(Flow { props, sides: Default::default() })
    }
}

/// How the numbers of the compositor come about, for tests and for whoever wants to know: where `x` ends up on the right side
/// when the icons push by `p`. `room`: how far they may grow until the island at `x` moves.
pub fn pushed(s: Side, room: f32, x: f32, p: f32) -> f32 {
    let a = s.at + (p - s.first).max(0.0);
    let left = (s.wall - a).max(1.0);
    let q = left / (left + (p - s.all).max(0.0));
    a + (x + (p - room).max(0.0) - a) * q
}

impl Lens {
    /// How things are left and right of the icons.
    pub fn banks(&self, sides: [Side; 2]) -> Result<()> {
        if self.flow.sides.replace(sides) == sides {
            return Ok(());
        }
        for (s, names) in sides.iter().zip([[h!("tl"), h!("fl"), h!("nl"), h!("bl"), h!("hl")], [h!("tr"), h!("fr"), h!("nr"), h!("br"), h!("hr")]]) {
            for (n, v) in names.iter().zip([s.at, s.first, s.all, s.wall, s.any as u8 as f32]) {
                put(&self.flow.props, n, v)?;
            }
        }
        Ok(())
    }
}

/// Where an island lies and what it does by itself, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moored {
    /// -1 before the icons, 1 after them, 0 when it is them.
    pub way: f32,
    /// How far the icons may grow until it moves.
    pub room: f32,
    pub left: f32,
    pub right: f32,
    pub middle: f32,
}

/// Holds an island, so that the water can carry it.
pub struct Berth {
    pub visual: ContainerVisual,
    pub(crate) props: CompositionPropertySet,
    now: Cell<Moored>,
    swims: Cell<(f32, f32)>,
}
impl Berth {
    pub fn new(gfx: &Gfx, lens: &Lens) -> Result<Berth> {
        let c = &gfx.compositor;
        let (visual, props) = (c.CreateContainerVisual()?, c.CreatePropertySet()?);
        for n in ["v", "s", "L", "R", "y", "e", "z", "q", "o", "m", "a", "b"] {
            props.InsertScalar(&HSTRING::from(n), 0.0)?;
        }
        let expr = |e: &str| -> Result<ExpressionAnimation> {
            let x = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
            x.SetReferenceParameter(h!("f"), &lens.flow.props)?;
            x.SetReferenceParameter(h!("b"), &props)?;
            Ok(x)
        };
        let set = |name: &str, e: &str| -> Result<()> { props.StartAnimation(&HSTRING::from(name), &expr(e)?) };
        set("q", "b.v > 0.5 ? f.sr : (b.v < -0.5 ? f.sl : 1)")?;
        set("o", "b.v > 0.5 ? f.ar * (1 - f.sr) + Max(0, f.pr - b.s) * f.sr : (b.v < -0.5 ? f.al * (1 - f.sl) - Max(0, f.pl - b.s) * f.sl : 0)")?;
        set("m", "b.o + b.q * (b.L + b.R) / 2")?;
        // Its edges as they are seen.
        set("a", "Abs(b.v) < 0.5 ? b.L - f.pl + b.e : (b.o + b.q * b.L - b.m) * (1 + b.z) + b.m + b.e")?;
        set("b", "Abs(b.v) < 0.5 ? b.R + f.pr + b.e : (b.o + b.q * b.R - b.m) * (1 + b.z) + b.m + b.e")?;
        visual.StartAnimation(h!("Scale"), &expr("Vector3(b.q * (1 + b.z), 1 + b.z, 1)")?)?;
        visual.StartAnimation(h!("Offset"), &expr("Vector3((b.o - b.m) * (1 + b.z) + b.m + b.e, 0 - b.y * b.z, 0)")?)?;
        Ok(Berth { visual, props, now: Default::default(), swims: Default::default() })
    }
    pub fn moor(&self, m: Moored) -> Result<()> {
        if self.now.replace(m) == m {
            return Ok(());
        }
        [(h!("v"), m.way), (h!("s"), m.room), (h!("L"), m.left), (h!("R"), m.right), (h!("y"), m.middle)].iter().try_for_each(|(n, v)| put(&self.props, n, *v))
    }
    /// Lean aside by so many pixels, and swell by that part of its size.
    pub fn swim(&self, aside: f32, swell: f32, on: Option<Spring>) -> Result<()> {
        let was = self.swims.replace((aside, swell));
        if was.0 != aside {
            go(&self.props, h!("e"), None, aside, on, Duration::ZERO)?;
        }
        if was.1 != swell {
            go(&self.props, h!("z"), None, swell, on, Duration::ZERO)?;
        }
        Ok(())
    }
}

/// The gap left between the contents when their glass has run together.
pub const MERGED: f32 = 1.5;

// Blur the union once. At the normal eight-pixel gap the valley is below HALF.
// As the ends approach, the same contour first pinches, then opens into a neck.
// One physical pixel of antialiasing even on a scaled desktop.
const SIGMA: f32 = 4.6;
const HALF: f32 = 0.48;

/// Render only the strip the bar occupies, even on a 4K monitor.
fn sample(c: &Compositor, visual: &Visual, size: Vector2, y: f32) -> Result<CompositionSurfaceBrush> {
    let surface = c.CreateVisualSurface()?;
    surface.SetSourceVisual(visual)?;
    surface.SetSourceOffset(Vector2 { X: 0.0, Y: y })?;
    surface.SetSourceSize(size)?;
    c.CreateSurfaceBrushWithSurface(&surface)
}

fn sprite(c: &Compositor, size: Vector2, brush: &CompositionBrush) -> Result<SpriteVisual> {
    let v = c.CreateSpriteVisual()?;
    v.SetSize(size)?;
    v.SetBrush(brush)?;
    Ok(v)
}

// Mirror the real transforms, including presses and the entrance/exit of the bar.
// Text, icons and their hit targets stay in the original visual tree.
fn mirror(c: &Compositor, from: &ContainerVisual, parent: &ContainerVisual) -> Result<ContainerVisual> {
    let v = c.CreateContainerVisual()?;
    for name in ["Offset", "Scale", "CenterPoint", "Opacity", "IsVisible"] {
        let x = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("v.{name}")))?;
        x.SetReferenceParameter(h!("v"), from)?;
        v.StartAnimation(&HSTRING::from(name), &x)?;
    }
    parent.Children()?.InsertAtTop(&v)?;
    Ok(v)
}

/// Stretch only the two facing ends, never the content. The gap comes from
/// the same animated positions that drive the icon wave and edge compression.
fn outline(c: &Compositor, row: &[DropGlass<'_>], i: usize, k: f32) -> Result<CompositionGeometricClip> {
    let g = row[i].glass;
    let props = |j: usize| row.get(j)?.carrier.berth.as_ref().map(|b| &b.props);
    let this = props(i).ok_or(windows::Win32::Foundation::E_INVALIDARG)?;
    let (left, right) = (i.checked_sub(1).and_then(props), props(i + 1));
    let stretch = |gap: &str| {
        let t = format!("Clamp(({} - ({gap})) / {}, 0, 1)", 6.5 * k, 5.0 * k);
        format!("({} * {t} * {t} / Max(0.5, b.q * (1 + b.z)))", 5.0 * k)
    };
    let (l, r) = (stretch("b.a - prev.b"), stretch("next.a - b.b"));
    let expr = |e: String| -> Result<ExpressionAnimation> {
        let x = g.expr(&HSTRING::from(e))?;
        x.SetReferenceParameter(h!("b"), this)?;
        x.SetReferenceParameter(h!("prev"), left.unwrap_or(this))?;
        x.SetReferenceParameter(h!("next"), right.unwrap_or(this))?;
        Ok(x)
    };
    let (l, r) = (if left.is_some() { l.as_str() } else { "0" }, if right.is_some() { r.as_str() } else { "0" });
    let geo = c.CreateRoundedRectangleGeometry()?;
    geo.StartAnimation(h!("Offset"), &expr(format!("Vector2(g.px - g.w * g.ax - {l}, g.py - g.h * g.ay)"))?)?;
    geo.StartAnimation(h!("Size"), &expr(format!("Vector2(g.w + {l} + {r}, g.h)"))?)?;
    geo.StartAnimation(h!("CornerRadius"), &g.expr(h!("Vector2(Min(g.r, Min(g.w, g.h) / 2), Min(g.r, Min(g.w, g.h) / 2))"))?)?;
    c.CreateGeometricClipWithGeometry(&geo)
}

/// A small rise in the same alpha field under the pointer. The ellipse overlaps
/// the island on the inside, so it can never leave a second horizontal rim.
fn rise(c: &Compositor, lens: &Lens, parent: &ContainerVisual, y: f32, up: f32, k: f32) -> Result<()> {
    let hill = c.CreateShapeVisual()?;
    let (w, h) = (100.0 * k, 6.0 * k);
    hill.SetSize(Vector2 { X: 2.0 * w, Y: 2.0 * h })?;
    let geo = c.CreateEllipseGeometry()?;
    geo.SetCenter(Vector2 { X: w, Y: h })?;
    geo.SetRadius(Vector2 { X: w, Y: h })?;
    let shape = c.CreateSpriteShapeWithGeometry(&geo)?;
    shape.SetFillBrush(&c.CreateColorBrushWithColor(ui_color(Color::WHITE))?)?;
    hill.Shapes()?.Append(&shape)?;
    let way = format!("Clamp(l.k * Min(1, l.d * 2) * Clamp((Min(l.x, l.w - l.x) - {}) / {}, 0, 1), 0, 1)", 112.0 * k, 60.0 * k);
    let offset = format!("Vector3(l.o + l.x - {w}, {} + ({up}) * {h} * {way}, 0)", y - h - up * h);
    let x = c.CreateExpressionAnimationWithExpression(&HSTRING::from(offset))?;
    x.SetReferenceParameter(h!("l"), &lens.props)?;
    hill.StartAnimation(h!("Offset"), &x)?;
    let active = c.CreateExpressionAnimationWithExpression(&HSTRING::from(format!("{way} > 0")))?;
    active.SetReferenceParameter(h!("l"), &lens.props)?;
    hill.StartAnimation(h!("IsVisible"), &active)?;
    parent.Children()?.InsertAtTop(&hill)
}

pub struct DropGlass<'a> {
    pub glass: &'a Glass,
    pub carrier: &'a Carrier,
    pub apps: bool,
}

/// A single sheet of glass behind the row. Its shape, rim, bevel, reflections
/// and shadow all come from the same field, including during separation.
pub struct Pool {
    root: ContainerVisual,
    skins: Vec<Visual>,
    attached: bool,
    lights: Vec<(SpriteVisual, CompositionRadialGradientBrush)>,
    y: f32,
}

impl Pool {
    pub fn new(gfx: &Gfx, row: &[DropGlass<'_>], lens: &Lens, style: &GlassStyle, p: &Palette, up: f32, k: f32) -> Result<Self> {
        let c = &gfx.compositor;
        let g = row.first().ok_or(windows::Win32::Foundation::E_INVALIDARG)?.glass;
        let screen = g.rim.Size()?;
        let mut top = f32::MAX;
        let mut bottom = f32::MIN;
        let field = c.CreateContainerVisual()?;
        field.SetSize(screen)?;
        let white = c.CreateColorBrushWithColor(ui_color(Color::WHITE))?;
        for (i, d) in row.iter().enumerate() {
            let r = d.glass.target().rect;
            top = top.min(r.y);
            bottom = bottom.max(r.bottom());
            let mut plane = mirror(c, &d.carrier.visual, &field)?;
            if let Some(b) = &d.carrier.berth {
                plane = mirror(c, &b.visual, &plane)?;
            }
            let plane = mirror(c, &d.glass.root, &plane)?;
            let v = sprite(c, screen, &white.cast()?)?;
            v.SetClip(&outline(c, row, i, k)?)?;
            plane.Children()?.InsertAtTop(&v)?;
            if d.apps && lens.waves() {
                rise(c, lens, &plane, if up < 0.0 { r.y } else { r.bottom() }, up, k)?;
            }
        }
        let y = (top - 30.0 * k).floor();
        let size = Vector2 { X: screen.X, Y: (bottom + 30.0 * k).ceil() - y };
        let root = c.CreateContainerVisual()?;
        root.SetOffset(Vector3 { X: 0.0, Y: y, Z: 0.0 })?;
        root.SetSize(size)?;
        let raw = sample(c, &field.cast()?, size, y)?;
        let source = CompositionEffectSourceParameter::Create(h!("drops"))?;
        // Square tiles still stretch into contact, with only a narrow antialiasing fringe.
        let sigma = if matches!(style.finish, crate::finish::Finish::Gradient { crisp_edges: true, .. }) { 0.8 } else { SIGMA } * k;
        let blur = Effect::blur(source.cast()?, sigma);
        let blurred = c.CreateEffectFactory(&blur)?.CreateBrush()?;
        blurred.SetSourceParameter(h!("drops"), &raw)?;
        let field = sample(c, &sprite(c, size, &blurred.cast()?)?.cast()?, size, 0.0)?;
        let pixel = 0.399 / sigma;
        let mask = |input: &CompositionSurfaceBrush, fx: windows::Graphics::Effects::IGraphicsEffect| -> Result<CompositionSurfaceBrush> {
            let brush = c.CreateEffectFactory(&fx)?.CreateBrush()?;
            brush.SetSourceParameter(h!("drops"), input)?;
            sample(c, &sprite(c, size, &brush.cast()?)?.cast()?, size, 0.0)
        };
        let body = mask(&field, Effect::threshold(source.cast()?, HALF, pixel))?;
        // At first contact the field is nearly flat. Measure the rim from the
        // resulting silhouette so it cannot spread across the joining surfaces.
        let band = |sigma: f32, level: f32, width: f32| -> Result<CompositionSurfaceBrush> {
            let soft = Effect::blur(source.cast()?, sigma);
            let inside = Effect::threshold(soft.cast()?, level, width);
            mask(&body, Effect::outside(source.cast()?, inside.cast()?))
        };
        let rim = band(1.3, 0.80, 0.24)?;
        let paint = |mask: &CompositionSurfaceBrush, brush: &CompositionBrush| -> Result<SpriteVisual> {
            let masked = c.CreateMaskBrush()?;
            masked.SetSource(brush)?;
            masked.SetMask(mask)?;
            let v = sprite(c, size, &masked.cast()?)?;
            root.Children()?.InsertAtTop(&v)?;
            Ok(v)
        };
        let gradient = |a: Color, b: Color| -> Result<CompositionBrush> {
            let t = c.CreateLinearGradientBrush()?;
            t.SetMappingMode(CompositionMappingMode::Absolute)?;
            t.SetStartPoint(Vector2 { X: 0.0, Y: top - y })?;
            t.SetEndPoint(Vector2 { X: 0.0, Y: bottom - y })?;
            for (at, col) in [(0.0, a), (1.0, b)] {
                t.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(col))?)?;
            }
            t.cast()
        };
        let mut backdrop = g.backdrop.Brush()?;
        if matches!(style.backdrop, Backdrop::Wallpaper(_)) {
            backdrop = sample(c, &sprite(c, screen, &backdrop)?.cast()?, size, y)?.cast()?;
        }
        let glass = paint(&body, &backdrop)?;
        if style.shadow_strength > 0.0 {
            let shadow = c.CreateDropShadow()?;
            shadow.SetMask(&body)?;
            shadow.SetBlurRadius(16.0 * k)?;
            shadow.SetOpacity((0.68 * style.shadow_strength).clamp(0.0, 1.0))?;
            shadow.SetOffset(Vector3 { X: style.shadow_drop.0, Y: style.shadow_drop.1, Z: 0.0 })?;
            glass.SetShadow(&shadow)?;
        }
        let liquid = style.liquid.active() && p.edge.is_none();
        let o = style.liquid.optics;
        let mut lights = vec![];
        let bevel = if liquid { Some(band(4.0 * k, 0.76, 0.44)?) } else { None };
        if let (Some(b), Some(src)) = (&bevel, g.refraction()) {
            paint(b, &src)?.SetOpacity(0.75 * o.refract.clamp(0.0, 1.0))?;
        }
        paint(&body, &style.tint_brush(c, p, Some((top - y, bottom - y, size.Y)))?)?;
        if let Some(b) = &bevel {
            let light = o.shine.clamp(0.0, 1.0);
            let strength = o.refract.clamp(0.0, 1.0);
            paint(b, &gradient(Color::WHITE.alpha((0.11 + 0.29 * light) * strength), rgb(0x99ccff).alpha(0.08 * strength))?)?;
        }
        paint(&rim, &gradient(p.rim.0, p.rim.1)?)?;
        if liquid {
            let shine = o.refract.clamp(0.0, 1.0) * (0.25 + 0.45 * o.shine.clamp(0.0, 1.0));
            paint(&rim, &gradient(Color::WHITE.alpha(shine), rgb(0x9edaff).alpha(0.54 * shine))?)?;
        }
        if liquid && o.glow > 0.01 {
            for (m, r, a) in [(&body, 115.0, 0.2), (&rim, 135.0, 0.85)] {
                let t = c.CreateRadialGradientBrush()?;
                t.SetMappingMode(CompositionMappingMode::Absolute)?;
                t.SetEllipseRadius(Vector2 { X: r * k, Y: r * k })?;
                let hue = o.tint.unwrap_or(p.accent);
                for (at, col, f) in [(0.0, Color::WHITE, 1.0), (0.45, hue, 0.31), (1.0, hue, 0.0)] {
                    t.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(col.alpha((a * o.glow * f).min(1.0))))?)?;
                }
                let v = paint(m, &t.cast()?)?;
                v.SetOpacity(0.0)?;
                lights.push((v, t));
            }
        }
        let mut skins = vec![];
        for d in row {
            skins.push(d.glass.skin.cast()?);
            skins.push(d.glass.edges.cast()?);
            if d.glass.shadow.IsVisible()? {
                skins.push(d.glass.shadow.cast()?);
            }
        }
        Ok(Self { root, skins, lights, y, attached: false })
    }
    pub fn attach(&mut self, parent: &ContainerVisual) -> Result<()> {
        parent.Children()?.InsertAtBottom(&self.root)?;
        self.attached = true;
        self.skins.iter().try_for_each(|s| s.SetIsVisible(false))
    }
    pub fn pointer(&self, at: Option<P>) -> Result<()> {
        for (v, t) in &self.lights {
            if let Some((x, y)) = at {
                t.SetEllipseCenter(Vector2 { X: x, Y: y - self.y })?;
            }
            v.SetOpacity(if at.is_some() { 1.0 } else { 0.0 })?;
        }
        Ok(())
    }
}
impl Drop for Pool {
    fn drop(&mut self) {
        if let Ok(kids) = self.root.Parent().and_then(|p| p.Children()) {
            let _ = kids.Remove(&self.root);
        }
        if self.attached {
            for s in &self.skins {
                let _ = s.SetIsVisible(true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_side_is_squeezed_and_nothing_leaves_the_screen() {
        // Two islands, 1000 to 1200 and 1208 to 1400, the screen ends at 1408. Six pixels of each gap may close.
        let s = Side { at: 1000.0, first: 6.0, all: 12.0, wall: 1400.0, any: true };
        assert_eq!([pushed(s, 6.0, 1000.0, 0.0), pushed(s, 12.0, 1400.0, 0.0)], [1000.0, 1400.0]);
        for p in [5.0, 12.0, 40.0, 63.0] {
            let v = [pushed(s, 6.0, 1000.0, p), pushed(s, 6.0, 1200.0, p), pushed(s, 12.0, 1208.0, p), pushed(s, 12.0, 1400.0, p)];
            assert!(v[3] <= 1400.01, "{p}: {v:?}");
            assert!(v[0] - (992.0 + p) >= 1.9 && v[2] > v[1], "{p}: {v:?}");
        }
        // With room to spare they only move.
        let free = Side { all: 112.0, wall: 1500.0, ..s };
        assert_eq!(pushed(free, 12.0, 1400.0, 63.0) - pushed(free, 12.0, 1208.0, 63.0), 192.0);
    }

    #[test]
    fn both_joins_share_one_skin_and_restore_their_own_afterwards() -> Result<()> {
        use crate::{liquid::LiquidOptics, Shape};
        use smooth_shapes::rect;
        use windows::Win32::System::WinRT::*;
        let _queue = unsafe {
            let _ = RoInitialize(RO_INIT_SINGLETHREADED);
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?
        };
        let gfx = Gfx::new()?;
        let lens = Lens::new(&gfx)?;
        lens.bed(crate::swell::Bed { at: 185.0, len: 380.0, reach: 157.5, grow: 1.0, spread: 0.4 }, None)?;
        let bars = gfx.compositor.CreateContainerVisual()?;
        let pal = Palette::new(true, rgb(0x82aaff), 0.32);
        let style = GlassStyle::new(&gfx, Backdrop::Live, 1.25, (0.6, 1.0), (0.0, 1.0))?.with_liquid(&gfx, 1.25, true, LiquidOptics { refract: 0.9, glow: 1.0, ..Default::default() })?;
        let mut pieces = vec![];
        for (x, w, h, way) in [(25.0, 150.0, 57.5, -1.0), (185.0, 380.0, 50.0, 0.0), (575.0, 50.0, 50.0, 1.0)] {
            let g = Glass::new(&gfx, (720.0, 200.0))?;
            if way == 0.0 {
                g.ride(&lens, crate::swell::Part::Row)?;
            }
            g.style(&style, &pal)?;
            g.move_to(Shape { rect: rect(x, 120.0 - h / 2.0, w, h), radius: h / 2.0 }, None)?;
            g.show()?;
            let carrier = Carrier::new(&gfx, &g)?.moored(&gfx, &g, &lens)?;
            carrier.berth.as_ref().unwrap().moor(Moored { way, room: 8.125, left: x, right: x + w, middle: 120.0 })?;
            bars.Children()?.InsertAtTop(&carrier.visual)?;
            pieces.push((g, carrier));
        }
        let row: Vec<_> = pieces.iter().enumerate().map(|(i, (glass, carrier))| DropGlass { glass, carrier, apps: i == 1 }).collect();
        for up in [-1.0, 1.0] {
            let mut pool = Pool::new(&gfx, &row, &lens, &style, &pal, up, 1.25)?;
            pool.attach(&bars)?;
            pool.pointer(Some((365.0, 105.0)))?;
            assert_eq!(bars.Children()?.Count()?, 4);
            for (d, dx) in row.iter().zip([8.125, 0.0, -8.125]) {
                d.carrier.berth.as_ref().unwrap().swim(dx, 0.0, None)?;
                assert!(d.glass.content.IsVisible()? && d.glass.above.IsVisible()?);
                assert!(!d.glass.skin.IsVisible()? && !d.glass.edges.IsVisible()? && !d.glass.shadow.IsVisible()?);
            }
            lens.enter(Some(190.0), None)?;
            lens.enter(None, None)?;
            drop(pool);
            assert_eq!(bars.Children()?.Count()?, 3);
            for d in &row {
                assert!(d.glass.skin.IsVisible()? && d.glass.edges.IsVisible()? && d.glass.shadow.IsVisible()?);
            }
        }
        Ok(())
    }
}
