//! How loud it is, on a small card in the middle above the bar. It lies above all windows, and is only there for a moment.
use crate::app::App;
use crate::overlay::Panel;
use crate::state::{IconRef, Quick, State, What};
use crate::ui::{Ctx, Ui};
use crate::views::{bar, topic};
use smooth_core::layout::Seat;
use smooth_core::{rect, Rect};
use std::time::{Duration, Instant};

pub const SIZE: (f32, f32) = (268.0, 44.0);
/// Clear of magnified icons.
const GAP: f32 = 24.0;
const LASTS: Duration = Duration::from_millis(1500);

/// Where it says so.
#[derive(Debug, PartialEq)]
enum At {
    Card,
    Pill,
    /// Whoever turns it is looking at a slider for it already.
    Nowhere,
}
/// `app`: only this one gets louder. `open`: the panel on that screen.
fn at(card: bool, app: Option<&str>, open: Option<&What>) -> At {
    match open {
        Some(What::Windows(id)) if app == Some(id) => At::Nowhere,
        Some(What::Quick(Quick::Main | Quick::Sound)) if card && app.is_none() => At::Nowhere,
        None if card => At::Card,
        _ => At::Pill,
    }
}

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
    pub fn level_shown(&mut self, louder: Option<(String, f32)>) {
        self.st.hush();
        let (on, until) = (self.here(), Instant::now() + LASTS);
        let open = self.shown.panel.as_ref().filter(|p| p.monitor == on).map(|p| &p.what);
        match at(self.st.cfg.extras.level_card, louder.as_ref().map(|l| l.0.as_str()), open) {
            At::Card => self.st.extras.level = Some((on, until)),
            At::Pill => self.st.volume_until = Some(until),
            At::Nowhere => {}
        }
        self.st.louder = louder;
        self.dirty |= topic::SOUND | topic::PILL;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_said_once() {
        let own = What::Windows("music".into());
        assert_eq!(at(true, Some("music"), None), At::Card);
        assert_eq!(at(true, Some("music"), Some(&own)), At::Nowhere, "its preview has a slider");
        assert_eq!(at(true, None, Some(&own)), At::Pill, "that is not about all of it");
        assert_eq!(at(true, None, Some(&What::Quick(Quick::Main))), At::Nowhere);
        assert_eq!(at(true, None, Some(&What::Start)), At::Pill);
        assert_eq!(at(false, None, None), At::Pill);
    }
}
