//! Session-only shelf. Windows keeps the normal placement and the maximized state.
//! Never hide a window or take it out of Alt+Tab, even while Opaline is exiting.
use super::{quick, workspace::local, App, Do, Tick};
use crate::state::{Act, Menu, State, What};
use crate::ui::g;
use smooth_core::i18n::tr;
use smooth_platform::{
    util::hwnd,
    wins::{self, Win},
};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

pub type Row = (char, String, Act);
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Target(isize, u32);
impl Target {
    pub fn of(w: &Win) -> Self {
        Self(w.hwnd, w.pid)
    }
    pub fn handle(self) -> isize {
        self.0
    }
    pub fn available(self, minimized: bool) -> bool {
        self.1 != 0 && wins::pid(hwnd(self.0)) == self.1 && !wins::elsewhere(self.0) && wins::minimized(self.0) == minimized
    }
}
#[derive(Clone, Debug)]
pub enum Step {
    Put(Target),
    Recall(Target),
    All,
}
#[derive(Default)]
pub struct Shelf {
    // The timestamp covers the short delay before ShowWindowAsync takes effect.
    entries: HashMap<Target, Option<Instant>>,
}
impl Shelf {
    pub fn refresh(&mut self, windows: &[Win]) -> bool {
        let n = self.entries.len();
        self.entries.retain(|key, pending| match windows.iter().find(|w| Target::of(w) == *key) {
            Some(w) if w.minimized => {
                *pending = None;
                true
            }
            Some(_) => pending.is_some_and(|t| t.elapsed() < Duration::from_secs(1)),
            None => wins::elsewhere(key.0) && wins::pid(hwnd(key.0)) == key.1,
        });
        self.entries.len() != n
    }
    pub fn remember(&mut self, w: &Win) {
        self.entries.insert(Target::of(w), Some(Instant::now()));
    }
    fn has(&self, w: &Win) -> bool {
        self.entries.contains_key(&Target::of(w))
    }
}
pub fn title() -> &'static str {
    local("Window Shelf", "Fenêtres de côté")
}
fn put() -> &'static str {
    local("Set aside", "Mettre de côté")
}
pub fn open(m: Menu) -> Act {
    Act::Open(What::Menu(m))
}
fn action(s: Step) -> Act {
    Act::Extra(Do::Shelf(s))
}

pub fn shortcut(st: &State, w: &Win) -> Option<Row> {
    if st.extras.modes.private || st.away.contains(&w.hwnd) {
        return None;
    }
    let k = Target::of(w);
    if st.extras.shelf.has(w) {
        Some((g::WINDOW, local("Bring back", "Rappeler la fenêtre").into(), action(Step::Recall(k))))
    } else if !w.minimized {
        Some((g::HIDE, put().into(), action(Step::Put(k))))
    } else {
        None
    }
}
fn listed(st: &State, pick: bool) -> impl Iterator<Item = &Win> {
    st.wins.iter().filter(move |w| if pick { !w.minimized && !st.extras.shelf.has(w) } else { st.extras.shelf.has(w) }).filter(|w| !st.away.contains(&w.hwnd) && !wins::elsewhere(w.hwnd))
}
pub fn bar(st: &State) -> Vec<Row> {
    let mut rows = vec![];
    if !st.extras.modes.private {
        let n = listed(st, false).count();
        let label = if n == 0 { title().into() } else { format!("{} ({n})", title()) };
        rows.push((g::WINDOW, label, open(Menu::Shelf)));
    }
    rows.extend(quick::bar(st));
    rows
}
pub fn rows(st: &State, m: &Menu) -> Vec<Row> {
    if st.extras.modes.private {
        return vec![];
    }
    let pick = *m == Menu::ShelfPick;
    let mut rows = vec![(' ', if pick { put() } else { title() }.into(), Act::None)];
    let windows: Vec<_> = listed(st, pick).collect();
    if pick {
        rows.push((g::BACK, tr("Back").into(), open(Menu::Shelf)));
    } else {
        rows.push((g::ADD, local("Choose a window", "Choisir une fenêtre").into(), open(Menu::ShelfPick)));
        if windows.len() > 1 {
            rows.push((g::APPS, local("Bring all back", "Tout rappeler").into(), action(Step::All)));
        }
    }
    if windows.is_empty() {
        let label = if pick { tr("No windows") } else { local("Nothing set aside on this desktop", "Aucune fenêtre de côté sur ce bureau") };
        rows.push(('\u{1}', label.into(), Act::None));
    }
    for w in windows {
        let k = Target::of(w);
        let step = if pick { Step::Put(k) } else { Step::Recall(k) };
        rows.push((if pick { g::HIDE } else { g::WINDOW }, w.title.clone(), action(step)));
    }
    rows
}
impl App {
    pub(super) fn set_aside(&mut self, k: Target) {
        let Some(w) = self.st.wins.iter().find(|w| Target::of(w) == k) else { return };
        if !self.st.extras.shelf.has(w) && k.available(false) {
            self.st.extras.shelf.remember(w);
            wins::minimize(k.0);
            self.after(Tick::Windows, 100);
            self.later(Tick::Extra(super::Beat::Shelf), 1100);
        }
    }
    pub fn shelf_action(&mut self, step: Step) {
        self.leave_menu();
        self.close(true);
        if self.st.extras.modes.private {
            return;
        }
        if let Step::Put(k) = step {
            self.set_aside(k);
            return;
        }
        let targets: Vec<_> = listed(&self.st, false).map(Target::of).filter(|k| matches!(step, Step::All) || matches!(step,Step::Recall(t) if t==*k)).collect();
        let mut focus = None;
        for k in targets.into_iter().rev() {
            if k.available(true) {
                wins::restore_minimized(k.0);
                focus = Some(k);
            }
        }
        if let Some(k) = focus {
            if wins::pid(hwnd(k.0)) == k.1 {
                wins::front(k.0);
            }
        }
        self.after(Tick::Windows, 100);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn win(h: isize, minimized: bool) -> Win {
        Win { hwnd: h, title: "draft".into(), pid: 55, aumid: "Notes".into(), exe: String::new(), monitor: 1, minimized }
    }
    #[test]
    fn shelf_tracks_one_window_and_forgets_external_restore() {
        let mut shelf = Shelf::default();
        let other = win(0, false);
        let mut w = win(-123, false);
        shelf.remember(&w);
        shelf.refresh(&[w.clone(), other.clone()]);
        assert!(shelf.has(&w) && !shelf.has(&other));
        w.minimized = true;
        shelf.refresh(&[w.clone()]);
        w.title = "edited".into();
        assert!(shelf.has(&w));
        w.minimized = false;
        shelf.refresh(&[w.clone()]);
        assert!(!shelf.has(&w));
    }
    #[test]
    fn shelf_discards_refused_minimization_closed_or_reused_window() {
        let mut shelf = Shelf::default();
        let w = win(0, false);
        shelf.entries.insert(Target::of(&w), Some(Instant::now() - Duration::from_secs(2)));
        shelf.refresh(std::slice::from_ref(&w));
        assert!(!shelf.has(&w));
        shelf.remember(&w);
        shelf.refresh(&[Win { pid: 77, ..w.clone() }]);
        assert!(shelf.entries.is_empty());
        shelf.remember(&w);
        shelf.refresh(&[]);
        assert!(shelf.entries.is_empty());
    }
    #[test]
    fn shelf_privacy_blocks_list_and_shortcuts() {
        let mut st = crate::ui::tests::state();
        let w = win(0, true);
        st.extras.shelf.remember(&w);
        st.wins.push(w.clone());
        assert!(matches!(shortcut(&st, &w), Some((_, _, Act::Extra(Do::Shelf(Step::Recall(_)))))));
        st.extras.modes.private = true;
        assert!(bar(&st).is_empty() && shortcut(&st, &w).is_none());
        for menu in [Menu::Shelf, Menu::ShelfPick, Menu::QuickAction(None), Menu::QuickMode(None), Menu::QuickLayout(None)] {
            assert!(crate::views::sensitive(&What::Menu(menu.clone())));
            assert!(rows(&st, &menu).is_empty() && quick::rows(&st, &menu).is_empty());
        }
    }
    #[test]
    fn shelf_native_window_retains_placement() {
        use windows::{
            core::w,
            Win32::{Foundation::RECT, UI::WindowsAndMessaging::*},
        };
        unsafe {
            let w =
                CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED, w!("STATIC"), None, WS_POPUP | WS_MINIMIZEBOX | WS_MAXIMIZEBOX, -9000, -9000, 320, 220, None, None, None, None)
                    .unwrap();
            let h = w.0 as isize;
            let key = Target(h, wins::pid(w));
            let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
            let mut before = RECT::default();
            GetWindowRect(w, &mut before).unwrap();
            let available = key.available(false);
            let wrong = Target(h, key.1.wrapping_add(1)).available(false);
            wins::minimize(h);
            // ShowWindowAsync can still be pending after the first empty PeekMessage.
            let pump_until = |ready: &dyn Fn() -> bool| {
                let deadline = Instant::now() + Duration::from_secs(1);
                let mut msg = MSG::default();
                while !ready() && Instant::now() < deadline {
                    if PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&msg);
                    } else if !ready() {
                        let _ = MsgWaitForMultipleObjectsEx(None, 20, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
                    }
                }
                ready()
            };
            let minimized = pump_until(&|| key.available(true));
            wins::restore_minimized(h);
            let restored = pump_until(&|| key.available(false));
            let mut after = RECT::default();
            GetWindowRect(w, &mut after).unwrap();
            let _ = ShowWindow(w, SW_MAXIMIZE);
            let maximized = pump_until(&|| IsZoomed(w).as_bool());
            wins::minimize(h);
            let minimized_from_max = pump_until(&|| key.available(true));
            wins::restore_minimized(h);
            let zoomed = pump_until(&|| key.available(false) && IsZoomed(w).as_bool());
            DestroyWindow(w).unwrap();
            assert!(maximized && minimized_from_max && zoomed, "maximized={maximized} minimized from max={minimized_from_max} zoomed={zoomed}");
            assert!(available && !wrong && minimized && restored && !key.available(false), "available={available} wrong={wrong} minimized={minimized} restored={restored}");
            assert_eq!(before, after);
        }
    }
}
