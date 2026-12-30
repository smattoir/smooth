//! How loud it is, on a small card in the middle above the bar. It lies above all windows, and is only there for a moment.
use crate::app::App;
use crate::overlay::Panel;
use crate::state::{IconRef, State, What};
use crate::ui::{Ctx, Ui};
use crate::views::{bar, topic};
use smooth_core::config::Edge;
use smooth_core::layout::Seat;
use smooth_core::{rect, Rect};
use std::time::{Duration, Instant};

pub const SIZE: (f32, f32) = (268.0, 44.0);
/// Clear of magnified icons.
const GAP: f32 = 24.0;
const LASTS: Duration = Duration::from_millis(1500);

/// The card for a screen, if it has one now.
pub fn card(st: &State, monitor: isize) -> Option<Panel> {
    let there = st.extras.level.is_some_and(|l| l.0 == monitor && l.1 > Instant::now());
    there.then(|| Panel { what: What::Extra(super::Extra::Level), monitor, from: Rect::default() })
}
pub fn place(st: &State, ctx: Ctx, size: (f32, f32)) -> Rect {
    let (edge, screen) = (st.cfg.bar.edge, (ctx.w, ctx.h));
    let middle = Seat { at: edge.turn(screen).0 / 2.0, ..Default::default() };
    crate::layout::above(st, ctx, edge.place(screen, middle), size, GAP)
}
/// Out of the way of a panel that is open: on the pictures of windows nothing can be seen of it.
pub fn beside(edge: Edge, r: Rect, open: Option<Rect>) -> Rect {
    match open.filter(|o| o.x < r.right() && r.x < o.right() && o.y < r.bottom() && r.y < o.bottom()) {
        Some(o) if edge == Edge::Top => rect(r.x, o.bottom() + 10.0, r.w, r.h),
        Some(o) => rect(r.x, (o.y - r.h - 10.0).max(8.0), r.w, r.h),
        None => r,
    }
}
pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(16.0, 0.0);
    let icon = a.cut_left(20.0);
    let v = match &st.louder {
        Some((id, v)) => {
            ui.picture(&IconRef::App(id.clone()), icon.center(20.0, 20.0));
            *v
        }
        None => {
            ui.p.icon(bar::volume_glyph(st), icon, 16.0, c.text);
            if st.sound.muted {
                0.0
            } else {
                st.sound.volume
            }
        }
    };
    a.cut_left(12.0);
    ui.right(&bar::percent(v), a.cut_right(44.0), 13.0, 600, c.text);
    a.cut_right(8.0);
    let b = rect(a.x, a.cy() - 3.0, a.w, 6.0);
    ui.p.fill(b, 3.0, c.track);
    if v > 0.0 {
        ui.p.fill(rect(b.x, b.y, (b.w * v).max(6.0), b.h), 3.0, c.accent);
    }
}

impl App {
    /// It is louder or quieter now: show how much. `louder`: of one app only.
    pub fn level_shown(&mut self, mut louder: Option<(String, f32)>) {
        // What Windows says of a browser a moment later is not what is heard of its tabs.
        if let (Some(l), Some(t)) = (&mut louder, &self.st.extras.tabs_level) {
            if l.0 == t.0 && t.2.elapsed() < Duration::from_millis(700) {
                l.1 = t.1;
            }
        }
        self.st.hush();
        let (on, until) = (self.here(), Instant::now() + LASTS);
        if self.st.cfg.extras.level_card {
            self.st.extras.level = Some((on, until));
        } else {
            self.st.volume_until = Some(until);
        }
        self.st.louder = louder;
        self.dirty |= topic::SOUND | topic::PILL;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_open_preview_does_not_cover_it() {
        let r = rect(800.0, 960.0, 268.0, 44.0);
        assert_eq!(beside(Edge::Bottom, r, None), r);
        assert_eq!(beside(Edge::Bottom, r, Some(rect(100.0, 800.0, 260.0, 220.0))), r, "that one is elsewhere");
        let up = beside(Edge::Bottom, r, Some(rect(900.0, 800.0, 260.0, 220.0)));
        assert_eq!((up.x, up.bottom()), (r.x, 790.0));
        let top = rect(800.0, 70.0, 268.0, 44.0);
        assert_eq!(beside(Edge::Top, top, Some(rect(900.0, 60.0, 260.0, 220.0))).y, 290.0);
    }
}
