//! The icons grow under the pointer, and what is next to them makes room, as in a dock. Only this fork has this file.
//!
//! A place `u` pixels from the pointer goes aside by the integral of how much everything between the two grows. So nothing moves
//! right under the pointer: what is seen there is also what is clicked, although the places themselves stay as they are laid out.
use crate::glass::{go, put, Glass};
use crate::parts::Lens;
use smooth_motion::Spring;
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;

/// How things are around the icons, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bed {
    /// Where the icons begin on the screen, and how long their island is.
    pub at: f32,
    pub len: f32,
    /// How far from the pointer they still grow.
    pub reach: f32,
    /// By how much they grow, and how much of that makes others move.
    pub grow: f32,
    pub spread: f32,
}

/// What the wave does to a piece of glass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// It holds the icons and gets longer with them.
    Row,
    /// It hangs on an icon.
    Rider,
}

#[derive(Default)]
pub(crate) struct Feel {
    bed: Cell<Bed>,
    /// Where the pointer was last.
    at: Cell<f32>,
    /// Over the icons, or since when not.
    over: Cell<bool>,
    left: Cell<Option<Instant>>,
}

/// How far a place goes aside, by the numbers. The compositor has the same as a formula.
pub fn aside(u: f32, reach: f32, spread: f32) -> f32 {
    let n = (1.0 - u.abs() / reach.max(1.0)).max(0.0);
    u.signum() * spread * reach * (0.5 - n * n * n + n * n * n * n / 2.0)
}
pub(crate) fn formula(u: &str) -> String {
    let n = format!("Max(0, 1 - Abs({u}) / l.r)");
    format!("(({u}) < 0 ? -1 : 1) * l.k * l.d * l.r * (0.5 - {n} * {n} * {n} + {n} * {n} * {n} * {n} / 2)")
}
/// How much of the way an icon has grown.
pub(crate) fn grown(u: &str) -> String {
    let n = format!("Max(0, 1 - Abs({u}) / l.r)");
    format!("(1 + l.k * l.g * {n} * {n} * (3 - 2 * {n}))")
}

pub(crate) fn prepare(props: &CompositionPropertySet) -> Result<()> {
    [(h!("r"), 1.0), (h!("g"), 0.0), (h!("d"), 0.0), (h!("w"), 0.0), (h!("o"), 0.0), (h!("p"), 0.0), (h!("j"), 0.0)].iter().try_for_each(|(name, v)| props.InsertScalar(name, *v))?;
    // Where the wave is: at the pointer, but for the way it still has to catch up after a short absence.
    let e = props.Compositor()?.CreateExpressionAnimationWithExpression(h!("l.p + l.j"))?;
    e.SetReferenceParameter(h!("l"), props)?;
    props.StartAnimation(h!("x"), &e)
}

impl Lens {
    pub fn bed(&self, b: Bed, spring: Option<Spring>) -> Result<()> {
        let was = self.feel.bed.replace(b);
        if was == b {
            return Ok(());
        }
        for (name, v, old) in [(h!("r"), b.reach, was.reach), (h!("w"), b.len, was.len), (h!("o"), b.at, was.at)] {
            if v != old {
                put(&self.props, name, v)?;
            }
        }
        // These can change while the pointer is there: a panel opens, or a widget comes.
        for (name, v, old) in [(h!("g"), b.grow, was.grow), (h!("d"), b.spread, was.spread)] {
            if v != old {
                go(&self.props, name, None, v, spring.filter(|_| was.reach > 0.0), Duration::ZERO)?;
            }
        }
        Ok(())
    }
    pub fn waves(&self) -> bool {
        self.feel.bed.get().spread > 0.0
    }
    /// The pointer is over the icons.
    pub fn over(&self) -> bool {
        self.feel.over.get()
    }
    /// The pointer has come, at `x` along the icons, or it has gone.
    pub fn enter(&self, x: Option<f32>, spring: Option<Spring>) -> Result<()> {
        self.feel.over.set(x.is_some());
        match x {
            Some(x) => {
                // Flat for a while now, so the wave rises where the pointer is instead of rolling there.
                let rest = self.feel.left.take().is_none_or(|t| t.elapsed() > Duration::from_millis(350));
                let behind = self.feel.at.get() - x;
                self.roll(x)?;
                go(&self.props, h!("j"), Some(if rest { 0.0 } else { behind }), 0.0, spring.filter(|_| !rest), Duration::ZERO)?;
            }
            None => self.feel.left.set(Some(Instant::now())),
        }
        let on = spring.map(|s| Spring::new(s.omega * if x.is_some() { 0.8 } else { 0.7 }, 1.0));
        go(&self.props, h!("k"), None, x.is_some() as u8 as f32, on, Duration::ZERO)
    }
    /// It stays with the pointer. A spring here would set out anew with every step of the mouse, and that is what stutters.
    pub fn roll(&self, x: f32) -> Result<()> {
        self.feel.at.set(x);
        put(&self.props, h!("p"), x)
    }
    fn expression(&self, v: &impl Interface, e: &str) -> Result<ExpressionAnimation> {
        let v: CompositionObject = v.cast()?;
        let e = v.Compositor()?.CreateExpressionAnimationWithExpression(&HSTRING::from(e))?;
        e.SetReferenceParameter(h!("l"), &self.props)?;
        Ok(e)
    }
    /// Let what is in `holder` grow and go aside with it. `down`: the icons stand below each other.
    pub fn carry(&self, v: &ContainerVisual, holder: &ContainerVisual, down: bool) -> Result<()> {
        let d = if down { 'Y' } else { 'X' };
        let u = format!("(h.Offset.{d} + h.Size.{d} / 2 - l.x)");
        let s = grown(&u);
        let e = self.expression(v, &format!("Vector3({s}, {s}, 1)"))?;
        e.SetReferenceParameter(h!("h"), holder)?;
        v.StartAnimation(h!("Scale"), &e)?;
        if down {
            return Ok(());
        }
        let e = self.expression(v, &format!("Vector3({}, 0, 0)", formula(&u)))?;
        e.SetReferenceParameter(h!("h"), holder)?;
        v.StartAnimation(h!("Offset"), &e)
    }
    /// The same for something small that only goes along, with its middle at `x`.
    pub fn along(&self, v: &impl Interface, x: f32) -> Result<()> {
        let e = self.expression(v, &format!("Vector3({}, 0, 0)", formula("(c - l.x)")))?;
        e.SetScalarParameter(h!("c"), x)?;
        v.cast::<CompositionObject>()?.StartAnimation(h!("Offset"), &e)
    }
}

const NAMES: [&HSTRING; 7] = [h!("px"), h!("py"), h!("w"), h!("h"), h!("r"), h!("ax"), h!("ay")];

/// Where the numbers of a piece of glass come from: straight from what moves it, or from there by way of the wave.
pub(crate) struct Source(RefCell<Option<CompositionPropertySet>>);
impl Source {
    pub(crate) fn new() -> Source {
        Source(RefCell::new(None))
    }
}

impl Glass {
    /// What is moved. The wave comes in between that and what is seen.
    pub(crate) fn raw(&self) -> CompositionPropertySet {
        self.source.0.borrow().clone().unwrap_or_else(|| self.props.clone())
    }
    /// From now on the wave has a say in where this is. Before anything else is done with it.
    pub fn ride(&self, lens: &Lens, part: Part) -> Result<()> {
        let raw = self.gfx.compositor.CreatePropertySet()?;
        for n in NAMES {
            raw.InsertScalar(n, 0.0)?;
        }
        let left = formula("(0 - l.x)");
        let right = formula("(q.w - l.x)");
        for n in NAMES {
            let e = match (part, n.to_string().as_str()) {
                (Part::Row, "w") => format!("q.w + {right} - {left}"),
                (Part::Row, "px") => format!("q.px + {left} + ({right} - {left}) * q.ax"),
                (Part::Rider, "px") => format!("q.px + {}", formula("(q.px - l.o - l.x)")),
                (_, n) => format!("q.{n}"),
            };
            let e = lens.expression(&self.props, &e)?;
            e.SetReferenceParameter(h!("q"), &raw)?;
            self.props.StartAnimation(n, &e)?;
        }
        *self.source.0.borrow_mut() = Some(raw);
        self.rider.set(part == Part::Rider);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::Gfx;
    use crate::glass::Shape;
    use crate::water::*;
    use smooth_shapes::rect;
    use windows::Win32::System::WinRT::*;

    #[test]
    fn nothing_moves_under_the_pointer_and_icons_never_overlap() {
        assert_eq!(aside(0.0, 126.0, 1.0), 0.0);
        let mut last = (f32::MIN, 0.0);
        for i in -300..=300 {
            let u = i as f32;
            let x = u + aside(u, 126.0, 1.4);
            // What lies next to each other moves apart at least as much as both have grown.
            assert!(x > last.0, "{u}");
            last = (x, u);
        }
        // Far away everything has moved by the same.
        assert_eq!(aside(200.0, 126.0, 1.0), 63.0);
        assert_eq!(aside(-500.0, 126.0, 1.0), -63.0);
        // Two icons of 26 in places of 42 keep a gap even at the top of the wave.
        let (n, grow) = (|u: f32| (1.0 - u.abs() / 126.0f32).max(0.0), 1.4);
        let size = |u: f32| 26.0 * (1.0 + grow * n(u) * n(u) * (3.0 - 2.0 * n(u)));
        for i in 0..42 {
            let (a, b) = (-(i as f32), 42.0 - i as f32);
            let apart = b + aside(b, 126.0, grow) - a - aside(a, 126.0, grow);
            assert!(apart > (size(a) + size(b)) / 2.0, "{i}: {apart} between {} and {}", size(a), size(b));
        }
    }

    #[test]
    fn the_compositor_understands_the_formulas() {
        let _queue = unsafe {
            let _ = RoInitialize(RO_INIT_SINGLETHREADED);
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA }).unwrap()
        };
        let gfx = std::rc::Rc::new(Gfx::new().unwrap());
        let lens = Lens::new(&gfx).unwrap();
        lens.bed(Bed { at: 500.0, len: 400.0, reach: 126.0, grow: 1.0, spread: 1.0 }, None).unwrap();
        for part in [Part::Row, Part::Rider] {
            let g = Glass::new(&gfx, (1920.0, 1080.0)).unwrap();
            g.ride(&lens, part).unwrap();
            g.set_anchor(0.5, 1.0).unwrap();
            let s = Shape { rect: rect(500.0, 1000.0, 400.0, 40.0), radius: 20.0 };
            g.move_to(s, None).unwrap();
            assert_eq!(g.target().rect, s.rect);
            let v = gfx.compositor.CreateContainerVisual().unwrap();
            g.pin(&v, 400.0, 40.0).unwrap();
        }
        let berth = |way: f32, left: f32| {
            let b = Berth::new(&gfx, &lens).unwrap();
            b.moor(Moored { way, room: 6.0, left, right: left + 100.0, middle: 1020.0 }).unwrap();
            b
        };
        lens.banks([Side { at: 492.0, first: 6.0, all: 12.0, wall: 8.0, any: true }, Side::default()]).unwrap();
        let (a, b) = (berth(-1.0, 392.0), berth(0.0, 500.0));
        a.swim(2.0, 0.05, None).unwrap();
        let g = Glass::new(&gfx, (1920.0, 1080.0)).unwrap();
        let style = crate::glass::GlassStyle::new(&gfx, crate::glass::Backdrop::Live, 1.0, (1.0, 1.0), (0.0, 1.0)).unwrap();
        let pal = smooth_shapes::color::Palette::new(true, smooth_shapes::color::rgb(0x7aa2f7), 0.5);
        g.style(&style, &pal).unwrap();
        Neck::new(&gfx, (1920.0, 1080.0), (&a, &b), (46.0, 40.0), 1020.0, 8.0, 1.0).unwrap().wear(&g, &pal, (1000.0, 1040.0), 1.0).unwrap();
        Rise::new(&gfx, (1920.0, 1080.0), &lens, &g, 1000.0, -1.0, 1.0).unwrap().wear(&g, &pal, (1000.0, 1040.0), 1.0).unwrap();
        let (v, holder) = (gfx.compositor.CreateContainerVisual().unwrap(), gfx.compositor.CreateContainerVisual().unwrap());
        lens.carry(&v, &holder, false).unwrap();
        lens.carry(&v, &holder, true).unwrap();
        lens.along(&v, 30.0).unwrap();
        let s = Some(Spring::new(22.0, 0.82));
        lens.enter(Some(80.0), s).unwrap();
        lens.roll(90.0).unwrap();
        assert!(lens.over() && lens.waves());
        lens.enter(None, s).unwrap();
        assert!(!lens.over());
    }
}
