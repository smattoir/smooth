//! For screens that remember what stands still for years, as those with OLED do: the bar moves by a pixel now and then, and
//! fades while nobody is there. This is a part of `overlay`, which knows what the bar is made of.
use super::*;
use crate::app::{App, Tick};
use crate::extras::Beat;
use smooth_compose::glass::fade;
use smooth_platform::util;

/// So long the bar stays in one place, in milliseconds.
const REST: u64 = 120_000;
/// How often it is looked whether somebody is back.
const BACK: u64 = 300;
const AWAY: Duration = Duration::from_millis(1500);
const HERE: Duration = Duration::from_millis(200);
/// The places it goes to: so many along the bar, in so many rows away from the edge.
const ALONG: usize = 9;
const ROWS: usize = 3;

/// How far it is from its own place after so many steps: along the bar, and away from the edge. Every step is a pixel wide.
fn way(step: usize) -> (i32, i32) {
    let last = ALONG * ROWS - 1;
    // There and back again, from where the bar belongs.
    let n = (step + ALONG / 2) % (2 * last);
    let n = if n <= last { n } else { 2 * last - n };
    let (row, col) = (n / ALONG, n % ALONG);
    let col = if row % 2 == 0 { col } else { ALONG - 1 - col };
    (col as i32 - (ALONG / 2) as i32, row as i32)
}

impl Overlay {
    fn stand(&self, step: usize) {
        let (along, inward) = way(step);
        // One piece from side to side goes past the edges of the screen, but not into the windows next to it.
        let inward = if self.band.is_some() { 0 } else { inward };
        let (a, b) = (self.edge.turn((along as f32, 0.0)), self.edge.inward(inward as f32));
        let at = Vector3 { X: ((a.0 + b.0) * self.scale).round(), Y: ((a.1 + b.1) * self.scale).round(), Z: 0.0 };
        let _ = self.bars.SetOffset(at);
    }
    fn dim(&self, on: bool) {
        let (to, time) = if on { (0.0, AWAY) } else { (1.0, HERE) };
        let _ = fade(&self.bars, None, to, time, Duration::ZERO);
    }
}

#[derive(Default)]
pub struct Own {
    /// How often the bar has moved.
    step: usize,
    /// The screens whose bar has faded. One that has only just come is not among them.
    faded: Vec<isize>,
}

impl App {
    /// After every painting. `lit`: the screens are on.
    pub fn mind_still(&mut self, lit: bool) {
        let x = &self.st.cfg.extras;
        let (drift, fades) = (x.drift, x.fade > 0);
        if drift || self.extras.still.step != 0 {
            if !drift {
                self.extras.still.step = 0;
            }
            // Every time, for a screen that has only just come.
            let step = self.extras.still.step;
            self.screens.iter().for_each(|s| s.stand(step));
        }
        if !self.extras.still.faded.is_empty() && !(fades && self.at_rest()) {
            self.fade_bar(false);
        }
        let first = if self.extras.still.faded.is_empty() { self.until_faded() } else { BACK };
        for (beat, on, ms) in [(Beat::Drift, drift, REST), (Beat::Idle, fades, first)] {
            let t = Tick::Extra(beat);
            match (on && lit, self.waiting(t)) {
                (true, false) => self.after(t, ms),
                (false, true) => self.cancel(t),
                _ => {}
            }
        }
    }
    /// Nothing is open on the bar, and it says nothing that somebody may want to see.
    fn at_rest(&self) -> bool {
        self.shown.panel.is_none() && self.shown.menu.is_none() && self.st.toast.is_none() && self.st.hint.is_none()
    }
    /// How long it takes at least, in milliseconds.
    fn until_faded(&self) -> u64 {
        // Not all the time while there is only something that keeps it from fading.
        (self.st.cfg.extras.fade * 60).saturating_sub(util::idle_seconds()).max(5) as u64 * 1000
    }
    fn fade_bar(&mut self, on: bool) {
        let was = std::mem::take(&mut self.extras.still.faded);
        self.screens.iter().filter(|s| was.contains(&s.input) != on).for_each(|s| s.dim(on));
        if on {
            self.extras.still.faded = self.screens.iter().map(|s| s.input).collect();
        }
    }
    pub fn move_bar(&mut self) {
        self.extras.still.step += 1;
        let step = self.extras.still.step;
        self.screens.iter().for_each(|s| s.stand(step));
        self.after(Tick::Extra(Beat::Drift), REST);
    }
    pub fn look_for_somebody(&mut self) {
        let gone = util::idle_seconds() >= self.st.cfg.extras.fade * 60 && self.at_rest();
        self.fade_bar(gone);
        let ms = if gone { BACK } else { self.until_faded() };
        self.after(Tick::Extra(Beat::Idle), ms);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_gets_its_turn_a_pixel_at_a_time() {
        assert_eq!(way(0), (0, 0));
        let mut seen = std::collections::HashSet::new();
        for i in 0..500 {
            let (a, b) = (way(i), way(i + 1));
            assert_eq!((a.0 - b.0).abs() + (a.1 - b.1).abs(), 1, "{i}: {a:?} {b:?}");
            assert!(a.0.unsigned_abs() as usize <= ALONG / 2 && (0..ROWS as i32).contains(&a.1), "{a:?}");
            seen.insert(a);
        }
        assert_eq!(seen.len(), ALONG * ROWS);
    }
}
