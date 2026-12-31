//! The islands of the bar behave like drops of water. What the wave of the icons pushes comes closer, runs together with its
//! neighbour, and is squeezed when the edge of the screen is reached; the surface rises under the pointer. Only this fork has it.
//!
//! Where two drops meet lies a small piece of the same glass. It covers the rims there, so both look like one. Its outline is made
//! for a few distances beforehand, and the compositor goes from one to the next as the islands move.
use crate::gfx::Gfx;
use crate::glass::{go, put, ui_color, Glass};
use crate::parts::Lens;
use crate::swell::formula;
use smooth_motion::Spring;
use smooth_shapes::color::{Color, Palette};
use std::cell::Cell;
use std::time::Duration;
use windows::core::*;
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::Win32::Foundation::E_NOTIMPL;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::Graphics::Direct2D::*;
use windows::UI::Composition::*;
use windows_numerics::Vector2;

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

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Outline(ID2D1Geometry);
impl IGeometrySource2D_Impl for Outline_Impl {}
impl IGeometrySource2DInterop_Impl for Outline_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }
    fn TryGetGeometryUsingFactory(&self, _: Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        Err(E_NOTIMPL.into())
    }
}

/// A start, and curves from there on.
type Figure = (P, Vec<[P; 3]>);
/// A straight line, as a curve.
fn straight(a: P, b: P) -> [P; 3] {
    let at = |k: f32| (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
    [at(1.0 / 3.0), at(2.0 / 3.0), b]
}
fn path(gfx: &Gfx, figures: &[Figure], filled: bool) -> Result<CompositionPath> {
    let p = |p: P| Vector2 { X: p.0, Y: p.1 };
    unsafe {
        let g = gfx.factory.CreatePathGeometry()?;
        let s = g.Open()?;
        for (start, curves) in figures {
            s.BeginFigure(p(*start), if filled { D2D1_FIGURE_BEGIN_FILLED } else { D2D1_FIGURE_BEGIN_HOLLOW });
            for c in curves {
                s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: p(c[0]), point2: p(c[1]), point3: p(c[2]) });
            }
            s.EndFigure(if filled { D2D1_FIGURE_END_CLOSED } else { D2D1_FIGURE_END_OPEN });
        }
        s.Close()?;
        CompositionPath::Create(&IGeometrySource2D::from(Outline(g.cast()?)))
    }
}

/// How far the water of one island reaches into the other when they are this close: 0 apart, 1 as one.
pub const MERGED: f32 = 1.5;
/// How much of each end is covered where they meet.
const COVER: f32 = 3.0;

/// The water between two round ends of the radii `a` and `b`, `t` of the way from apart to one: all of it, and what is seen as
/// its edge. The middle of the gap is at 0, 0. `rest`: the gap at which they let go of each other.
fn neck(t: f32, a: f32, b: f32, rest: f32, k: f32) -> (Figure, [Figure; 2]) {
    let gap = rest + (MERGED * k - rest) * t;
    let turn = t * 70f32.to_radians();
    let (sin, cos) = turn.sin_cos();
    // On the end of the left one and of the right one. `w`: -1 or 1.
    let on = |r: f32, w: f32, r2: f32| -> P { (w * (gap / 2.0 + r - r2 * cos), -r2 * sin) };
    let flip = |p: P| (p.0, -p.1);
    let (p, q) = (on(a, -1.0, a), on(b, 1.0, b));
    // A thin one does not reach past its own middle.
    let hold = ((q.0 - p.0).hypot(q.1 - p.1) * 0.42).min(0.8 * a.min(b) * sin / cos);
    let top = [(p.0 + sin * hold, p.1 + cos * hold), (q.0 - sin * hold, q.1 + cos * hold), q];
    let under = [flip(top[1]), flip(top[0]), flip(p)];
    // Back along the inside of an end.
    let inside = |r: f32, w: f32| {
        let r2 = (r - COVER * k).max(1.0);
        let (u, h) = (on(r, w, r2), 4.0 / 3.0 * (turn / 2.0).tan() * r2);
        let c = (u.0 - w * sin * h, u.1 + cos * h);
        (u, c)
    };
    let ((ua, ca), (ub, cb)) = (inside(a, -1.0), inside(b, 1.0));
    let fill = vec![top, straight(q, ub), [cb, flip(cb), flip(ub)], straight(flip(ub), flip(q)), under, straight(flip(p), flip(ua)), [flip(ca), ca, ua], straight(ua, p)];
    ((p, fill), [(p, vec![top]), (flip(q), vec![under])])
}

/// The surface where it rises by `h`, `w` to both sides. `up`: -1 when that is upwards.
fn swelling(h: f32, w: f32, deep: f32, up: f32) -> (Figure, [Figure; 1]) {
    let hill = |h: f32| [[(-0.42 * w, 0.0), (-0.5 * w, h), (0.0, h)], [(0.5 * w, h), (0.42 * w, 0.0), (w, 0.0)]];
    let (top, low) = (hill(h * up), hill(-deep * up));
    let back = [[low[1][1], low[1][0], low[0][2]], [low[0][1], low[0][0], (-w, 0.0)]];
    let start = (-w, 0.0);
    ((start, vec![top[0], top[1], back[0], back[1]]), [(start, top.to_vec())])
}

/// A piece of the same glass as an island, in a shape that changes.
struct Patch {
    root: ContainerVisual,
    body: ContainerVisual,
    backdrop: SpriteVisual,
    tint: SpriteVisual,
    rim: ShapeVisual,
    /// The usual rim, the light of liquid glass, and what shines near the pointer.
    lines: [CompositionSpriteShape; 3],
    worn: std::cell::RefCell<Option<CompositionBrush>>,
}
const STEPS: usize = 12;
impl Patch {
    fn new(gfx: &Gfx, size: P, outline: impl Fn(f32) -> (Figure, Vec<Figure>), place: &ExpressionAnimation, way: &ExpressionAnimation, seen: &ExpressionAnimation) -> Result<Patch> {
        let c = &gfx.compositor;
        let (even, over) = (c.CreateLinearEasingFunction()?, Vector2 { X: size.0, Y: size.1 });
        let moving = |line: bool| -> Result<CompositionPathGeometry> {
            let a = c.CreatePathKeyFrameAnimation()?;
            let mut first = None;
            for i in 0..=STEPS {
                let t = i as f32 / STEPS as f32;
                let (fill, lines) = outline(t);
                let p = if line { path(gfx, &lines, false)? } else { path(gfx, &[fill], true)? };
                a.InsertKeyFrameWithEasingFunction(t, &p, &even)?;
                first.get_or_insert(p);
            }
            a.SetDuration(crate::glass::span(Duration::from_secs(1)))?;
            let g = c.CreatePathGeometryWithPath(first.as_ref())?;
            g.StartAnimation(h!("Path"), &a)?;
            let run = g.TryGetAnimationController(h!("Path"))?;
            run.Pause()?;
            run.StartAnimation(h!("Progress"), way)?;
            Ok(g)
        };
        let (root, body) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        body.SetSize(over)?;
        let clip = c.CreateGeometricClipWithGeometry(&moving(false)?)?;
        clip.StartAnimation(h!("Offset"), place)?;
        body.SetClip(&clip)?;
        let (backdrop, tint) = (c.CreateSpriteVisual()?, c.CreateSpriteVisual()?);
        for v in [&backdrop, &tint] {
            v.SetSize(over)?;
            body.Children()?.InsertAtTop(v)?;
        }
        let rim = c.CreateShapeVisual()?;
        rim.SetSize(over)?;
        let line = moving(true)?;
        let shape = || -> Result<CompositionSpriteShape> {
            let s = c.CreateSpriteShapeWithGeometry(&line)?;
            s.StartAnimation(h!("Offset"), place)?;
            rim.Shapes()?.Append(&s)?;
            Ok(s)
        };
        let lines = [shape()?, shape()?, shape()?];
        root.Children()?.InsertAtTop(&body)?;
        root.Children()?.InsertAtTop(&rim)?;
        root.StartAnimation(h!("Opacity"), seen)?;
        Ok(Patch { root, body, backdrop, tint, rim, lines, worn: Default::default() })
    }
    /// Look like that island, which is `top` to `bottom` on the screen.
    fn wear(&self, g: &Glass, p: &Palette, (top, bottom): (f32, f32), k: f32) -> Result<()> {
        let b = g.backdrop.Brush()?;
        if self.worn.borrow().as_ref() == Some(&b) {
            return Ok(());
        }
        let c = &g.gfx.compositor;
        self.backdrop.SetBrush(&b)?;
        let tint = c.CreateLinearGradientBrush()?;
        tint.SetMappingMode(CompositionMappingMode::Absolute)?;
        tint.SetStartPoint(Vector2 { X: 0.0, Y: top })?;
        tint.SetEndPoint(Vector2 { X: 0.0, Y: bottom })?;
        for (at, col) in [(0.0, p.tint.0), (1.0, p.tint.1)] {
            tint.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, ui_color(col))?)?;
        }
        self.tint.SetBrush(&tint)?;
        let line = g.rim.Shapes()?.GetAt(0)?.cast::<CompositionSpriteShape>()?;
        self.lines[0].SetStrokeBrush(&line.StrokeBrush()?)?;
        self.lines[0].SetStrokeThickness(line.StrokeThickness()?)?;
        let (light, flare) = g.shines();
        self.lines[1].SetStrokeBrush(&c.CreateColorBrushWithColor(ui_color(Color::WHITE.alpha(light)))?)?;
        self.lines[1].SetStrokeThickness(1.4 * k)?;
        self.lines[2].SetStrokeBrush(flare.as_ref())?;
        self.lines[2].SetStrokeThickness(1.8 * k)?;
        self.worn.replace(Some(b));
        Ok(())
    }
    fn resize(&self, size: P) -> Result<()> {
        let over = Vector2 { X: size.0, Y: size.1 };
        [&self.backdrop, &self.tint].iter().try_for_each(|v| v.SetSize(over))?;
        self.body.SetSize(over)?;
        self.rim.SetSize(over)
    }
}

/// The water between two islands next to each other.
pub struct Neck {
    patch: Patch,
    _props: CompositionPropertySet,
}
impl Neck {
    /// `heights`: of the left one and the right one. `rest`: the gap between them while nothing happens.
    pub fn new(gfx: &Gfx, size: P, (a, b): (&Berth, &Berth), heights: P, y: f32, rest: f32, k: f32) -> Result<Neck> {
        let c = &gfx.compositor;
        let props = c.CreatePropertySet()?;
        props.InsertScalar(h!("t"), 0.0)?;
        let expr = |e: &str| -> Result<ExpressionAnimation> {
            let x = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
            x.SetReferenceParameter(h!("a"), &a.props)?;
            x.SetReferenceParameter(h!("b"), &b.props)?;
            x.SetReferenceParameter(h!("n"), &props)?;
            Ok(x)
        };
        // Squeezed islands are a little closer to each other, which is not yet a reason to touch.
        let rest = rest * 0.86;
        props.StartAnimation(h!("t"), &expr(&format!("Clamp(({rest} - (b.a - a.b)) / {}, 0, 1)", rest - MERGED * k))?)?;
        let patch = Patch::new(
            gfx,
            size,
            |t| {
                let (fill, lines) = neck(t, heights.0 / 2.0, heights.1 / 2.0, rest, k);
                (fill, lines.to_vec())
            },
            &expr(&format!("Vector2((a.b + b.a) / 2, {y})"))?,
            &expr("n.t")?,
            &expr("Min(1, n.t * 12)")?,
        )?;
        Ok(Neck { patch, _props: props })
    }
    pub fn visual(&self) -> &ContainerVisual {
        &self.patch.root
    }
    pub fn wear(&self, g: &Glass, p: &Palette, ends: P, k: f32) -> Result<()> {
        self.patch.wear(g, p, ends, k)
    }
}

/// The surface of the island with the icons, where the pointer is.
pub struct Rise {
    patch: Patch,
}
impl Rise {
    /// `y`: where the surface is on the screen. `up`: -1 when it rises upwards.
    pub fn new(gfx: &Gfx, size: P, lens: &Lens, glass: &Glass, y: f32, up: f32, k: f32) -> Result<Rise> {
        let c = &gfx.compositor;
        let expr = |e: &str| -> Result<ExpressionAnimation> {
            let x = c.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
            x.SetReferenceParameter(h!("l"), &lens.props)?;
            Ok(x)
        };
        // It is lower towards the round ends, where there is no room for it.
        let way = format!("Clamp(l.k * Min(1, l.d * 2) * Clamp((Min(l.x, l.w - l.x) - {}) / {}, 0, 1), 0, 1)", 92.0 * k, 80.0 * k);
        let patch = Patch::new(
            gfx,
            size,
            |t| {
                let (fill, lines) = swelling(6.0 * k * t, 124.0 * k, COVER * k * t, up);
                (fill, lines.to_vec())
            },
            &expr(&format!("Vector2(l.o + l.x, {y})"))?,
            &expr(&way)?,
            &expr(&format!("Min(1, 12 * {way})"))?,
        )?;
        glass.root.Children()?.InsertBelow(&patch.root, &glass.above)?;
        Ok(Rise { patch })
    }
    pub fn wear(&self, g: &Glass, p: &Palette, ends: P, k: f32) -> Result<()> {
        self.patch.wear(g, p, ends, k)
    }
    pub fn visual(&self) -> &ContainerVisual {
        &self.patch.root
    }
    pub fn resize(&self, size: P) -> Result<()> {
        self.patch.resize(size)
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
    fn water_is_thin_when_it_tears_and_thick_when_two_are_one() {
        let thick = |t: f32| {
            let c = neck(t, 20.0, 23.0, 7.0, 1.0).0;
            let (p, [a, b, q]) = (c.0, c.1[0]);
            -(p.1 + 3.0 * a.1 + 3.0 * b.1 + q.1) / 4.0
        };
        assert!(thick(0.0).abs() < 0.01);
        assert!((1..=10).all(|i| thick(i as f32 / 10.0) > thick((i - 1) as f32 / 10.0)));
        assert!(thick(1.0) > 24.0 && thick(1.0) < 40.0, "{}", thick(1.0));
        // Closed: it ends where it begins.
        let (start, curves) = neck(0.6, 20.0, 23.0, 7.0, 1.0).0;
        assert_eq!(curves.last().unwrap()[2], start);
    }
}
