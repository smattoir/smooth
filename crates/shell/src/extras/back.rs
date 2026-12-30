//! The settings, and the panels one gets to from there, come back as they were left. While another window is in use they lie
//! behind it like any other window, see `parked`. Once closed, the page, how far down it was and what was looked for are kept.
use super::{Beat, Extra, News};
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::overlay::parked::{Parked, Told, Window};
use crate::state::{Field, Page, State, What};
use smooth_core::edit::TextBox;
use smooth_extras::sound::hotkeys::Hotkeys;
use smooth_platform::{util, wins};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_NOREPEAT, VK_Z};

/// Who comes much later wants something else.
const LONG: Duration = Duration::from_secs(30 * 60);
/// So long Alt + Z is ours. Other programs have a use for it as well.
const KEY: u64 = 120_000;

/// How a panel was left. A part of the state.
#[derive(Clone)]
pub struct Left {
    what: What,
    down: f32,
    find: String,
    when: Instant,
}
/// The last one, and the last page of the settings.
#[derive(Default)]
pub struct Lefts {
    any: Option<Left>,
    page: Option<Left>,
}
#[derive(Default)]
pub struct Own {
    key: Option<Hotkeys>,
    /// What is still to be written into the field for looking.
    find: Option<String>,
    parked: Option<Parked>,
    /// Goes once something else is in front.
    old: Option<Window>,
}

/// Those that are like a window. A look into a file is not: it goes with the file.
fn stays(w: &What) -> bool {
    matches!(w, What::Settings(_) | What::Extra(Extra::Themes | Extra::Sound | Extra::Walls | Extra::Convert))
}
fn lately(l: &&Left) -> bool {
    l.when.elapsed() < LONG
}
/// How far down a panel begins that is only just opened.
pub fn down(st: &State, w: &What) -> Option<f32> {
    let l = &st.extras.left;
    [&l.any, &l.page].into_iter().flatten().filter(lately).find(|l| l.what == *w).map(|l| l.down).filter(|d| *d > 0.0)
}
/// The page to open for `what`: whoever asks for the settings gets the last one.
fn page(l: &Lefts, what: What) -> What {
    match l.page.as_ref().filter(lately) {
        Some(l) if what == What::Settings(Page::General) => l.what.clone(),
        _ => what,
    }
}

impl App {
    /// Something else is about to be there. Says what is to be opened.
    pub fn back(&mut self, what: What) -> What {
        if self.panel().is_some_and(stays) {
            if !matches!((self.panel(), &what), (Some(What::Settings(_)), What::Settings(_))) {
                self.note_left();
            }
            if !stays(&what) {
                self.lend_key();
                self.park();
            }
            return what;
        }
        let what = page(&self.st.extras.left, what);
        if !stays(&what) {
            return what;
        }
        self.extras.back.key = None;
        let l = &self.st.extras.left;
        self.extras.back.find = [&l.any, &l.page].into_iter().flatten().filter(lately).find(|l| l.what == what).map(|l| l.find.clone()).filter(|t| !t.is_empty());
        if let Some(p) = self.extras.back.parked.take() {
            let same = p.what == what;
            let screen = self.screens.iter_mut().find(|s| s.m.id == p.monitor);
            self.extras.back.old = Some(match screen.filter(|_| same) {
                Some(s) => s.unpark(&self.st, self.motion, p).0,
                None => p.window,
            });
        }
        what
    }
    /// After the fields were made empty.
    pub fn find_again(&mut self) {
        if let Some(t) = self.extras.back.find.take() {
            self.st.drafts.insert(Field::Find, TextBox::new(&t));
        }
    }
    /// What is open is about to go. `closed`: because somebody has said so, and not because something else is in use now.
    pub fn leaving(&mut self, closed: bool) {
        if self.panel().is_some_and(stays) {
            self.note_left();
            self.lend_key();
            if !closed {
                self.park();
            }
        }
    }
    fn note_left(&mut self) {
        let Some(p) = self.shown.panel.clone().filter(|p| stays(&p.what)) else { return };
        let settings = matches!(p.what, What::Settings(_));
        let down = self.screen(p.monitor).and_then(|s| s.surface(crate::overlay::Slot::Sheet)).map_or(0.0, |s| s.scrolled());
        let find = self.st.drafts.get(&Field::Find).filter(|_| settings).map_or(String::new(), |t| t.text.clone());
        let l = Left { what: p.what, down, find, when: Instant::now() };
        if settings {
            self.st.extras.left.page = Some(l.clone());
        }
        self.st.extras.left.any = Some(l);
    }
    fn lend_key(&mut self) {
        if !self.st.cfg.extras.back_key || self.run.trial || self.run.hands_off {
            return;
        }
        // Asked for a second time while it is still ours, it would be refused.
        if self.extras.back.key.is_none() {
            let post = self.link.post(|_| Msg::Extra(News::Back(None)));
            self.extras.back.key = Hotkeys::of(vec![(MOD_ALT | MOD_NOREPEAT, VK_Z)], post);
        }
        self.later(Tick::Extra(Beat::Back), KEY);
    }
    fn park(&mut self) {
        let Some(p) = self.shown.panel.clone().filter(|_| !self.run.hands_off) else { return };
        let title = crate::views::title(&self.st, &p.what);
        let post = self.link.post(|t| Msg::Extra(News::Back(Some(t))));
        let front = wins::foreground();
        let parked = self.screens.iter_mut().find(|s| s.m.id == p.monitor).and_then(|s| s.park(&title, front, post));
        self.extras.back.parked = parked;
    }
    /// The keyboard has gone elsewhere. Where to is only known in a moment.
    pub fn may_park(&mut self) {
        if self.panel().is_some_and(stays) {
            self.later(Tick::Extra(Beat::Park), 60);
        }
    }
    pub fn park_now(&mut self) {
        if self.soft || !self.panel().is_some_and(stays) {
            return;
        }
        let front = wins::foreground();
        if front == 0 {
            // On its way from one window to the next, or Windows is asking for permission.
            return self.later(Tick::Extra(Beat::Park), 250);
        }
        // One of ours is a part of what is being done, as when a file is chosen.
        if wins::pid(util::hwnd(front)) != std::process::id() {
            self.close(false);
        }
    }
    /// `None`: the keys were pressed. Otherwise something happened to the window it lies in.
    pub fn come_back(&mut self, told: Option<Told>) {
        match told {
            Some(Told::Closed) => self.extras.back.parked = None,
            Some(Told::Wanted) => {
                if let Some((what, monitor)) = self.extras.back.parked.as_ref().map(|p| (p.what.clone(), p.monitor)) {
                    self.open(what, Some(monitor), None);
                }
            }
            None => {
                let what = self.st.extras.left.any.as_ref().map_or(What::Settings(Page::General), |l| l.what.clone());
                self.open(what, None, None);
            }
        }
    }
    pub fn back_key_over(&mut self) {
        self.extras.back.key = None;
    }
    /// After every painting.
    pub fn mind_back(&mut self) {
        self.extras.back.old = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_open_where_they_were_left() {
        let left = |what, down| Some(Left { what, down, find: String::new(), when: Instant::now() });
        let themes = What::Extra(Extra::Themes);
        let l = Lefts { any: left(themes.clone(), 20.0), page: left(What::Settings(Page::Extras), 300.0) };
        assert_eq!(page(&l, What::Settings(Page::General)), What::Settings(Page::Extras));
        // Whoever asks for a page gets that one.
        assert_eq!(page(&l, What::Settings(Page::Look)), What::Settings(Page::Look));
        assert_eq!(page(&l, What::Home), What::Home);
        assert_eq!(page(&Lefts::default(), What::Settings(Page::General)), What::Settings(Page::General));
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        st.extras.left = l;
        assert_eq!((down(&st, &What::Settings(Page::Extras)), down(&st, &themes)), (Some(300.0), Some(20.0)));
        assert_eq!(down(&st, &What::Settings(Page::Look)), None);
        assert!(stays(&themes) && !stays(&What::Extra(Extra::Look)) && !stays(&What::Switcher));
    }
}
