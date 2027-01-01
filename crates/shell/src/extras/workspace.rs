//! Local window layouts. Never store document titles, arguments or launch commands.
use super::{App, Beat, Do, Tick};
use crate::state::{Act, Menu, State, What};
use crate::ui::g;
use smooth_core::i18n::{plural, tr};
use smooth_extras::kept::WindowSlot;
use smooth_platform::wins;
use std::collections::HashSet;
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub enum Step {
    Save(u8),
    Remove(u8),
    Restore(u8, bool),
    Stop,
}
pub struct Restore {
    waiting: Vec<WindowSlot>,
    used: HashSet<(isize, u32)>,
    total: usize,
    placed: usize,
    until: Instant,
}
pub(super) fn local(en: &'static str, fr: &'static str) -> &'static str {
    if smooth_core::i18n::language_code() == "fr" {
        fr
    } else {
        en
    }
}
pub fn title() -> &'static str {
    local("Workspaces", "Espaces de travail")
}
pub(super) fn name(n: u8) -> String {
    match n {
        0 => local("Work", "Travail").into(),
        1 => tr("Game").into(),
        2 => local("Cinema", "Cinéma").into(),
        3 => "Streaming".into(),
        _ => format!("{} {}", local("Project", "Projet"), n - 3),
    }
}
fn count(n: usize) -> String {
    plural(n as u64, "window", "windows")
}
fn open(m: Menu) -> Act {
    Act::Open(What::Menu(m))
}
fn act(s: Step) -> Act {
    Act::Extra(Do::Workspace(s))
}

pub fn rows(st: &State, menu: &Menu) -> Vec<(char, String, Act)> {
    if st.extras.modes.private {
        return vec![];
    }
    let saved = &st.extras.kept.workspaces;
    let head = |label| (' ', label, Act::None);
    let note = |label| ('\u{1}', label, Act::None);
    let back = |m| (g::BACK, tr("Back").into(), open(m));
    let mut v = vec![];
    match *menu {
        Menu::Workspaces => {
            v.push(head(title().into()));
            if let Some(r) = &st.extras.restoring {
                v.push((g::CLOSE, format!("{} · {}/{}", tr("Cancel"), r.placed, r.total), act(Step::Stop)));
            }
            for n in 0..8 {
                let (glyph, label) = match saved.get(&n) {
                    Some(list) => (g::WINDOW, format!("{} · {}", name(n), count(list.len()))),
                    None => (g::ADD, name(n)),
                };
                v.push((glyph, label, open(Menu::Workspace(n))));
            }
        }
        Menu::Workspace(n) => {
            v.push(head(name(n)));
            if let Some(list) = saved.get(&n) {
                v.push(note(count(list.len())));
                v.push((g::SCREEN, local("Restore layout", "Restaurer la disposition").into(), act(Step::Restore(n, false))));
                v.push((g::PLAY, local("Reopen apps and restore", "Rouvrir les applications et restaurer").into(), act(Step::Restore(n, true))));
                v.push(('\u{E74E}', local("Replace layout", "Remplacer la disposition").into(), open(Menu::WorkspaceConfirm(n, false))));
                v.push((g::DELETE, tr("Delete").into(), open(Menu::WorkspaceConfirm(n, true))));
                v.push(back(Menu::Workspaces));
                let mut seen = HashSet::new();
                for s in list {
                    if seen.insert(&s.app) {
                        let label = st.app_name(&s.app);
                        let suffix = if launchable(st, &s.app) { "" } else { local(" · layout only", " · disposition seule") };
                        v.push(note(format!("{label}{suffix}")));
                    }
                }
            } else {
                v.push(note(local("Visible windows on this desktop", "Fenêtres visibles sur ce bureau").into()));
                v.push(('\u{E74E}', local("Save layout", "Enregistrer la disposition").into(), act(Step::Save(n))));
                v.push(back(Menu::Workspaces));
            }
        }
        Menu::WorkspaceConfirm(n, delete) => {
            v.push(head(name(n)));
            v.push(note(if delete { local("Delete this layout?", "Supprimer cette disposition ?") } else { local("Replace with visible windows?", "Remplacer par les fenêtres visibles ?") }.into()));
            v.push((g::BACK, tr("Cancel").into(), open(Menu::Workspace(n))));
            v.push((g::CHECK, tr("Continue").into(), act(if delete { Step::Remove(n) } else { Step::Save(n) })));
        }
        _ => {}
    }
    v
}
fn launchable(st: &State, id: &str) -> bool {
    st.app(id).is_some_and(|a| !a.uninstalls && !a.id.is_empty()) && st.profile(id).is_none()
}
fn capture(st: &State) -> Vec<WindowSlot> {
    st.wins
        .iter()
        .filter_map(|w| {
            let app = st.owner.get(&w.hwnd)?.clone();
            let (m, bounds, maximized) = wins::workspace_bounds(w.hwnd)?;
            let screen = st.displays.iter().find(|d| d.monitor == m)?.key.clone();
            Some(WindowSlot { app, screen, bounds, maximized, live: Some((w.hwnd, w.pid)) })
        })
        .collect()
}
type Candidate = (isize, u32, String);
fn candidates(st: &State) -> Vec<Candidate> {
    st.wins.iter().filter(|w| !wins::elsewhere(w.hwnd)).filter_map(|w| Some((w.hwnd, w.pid, st.owner.get(&w.hwnd)?.clone()))).collect()
}
fn missing(slots: &[WindowSlot], windows: &[Candidate]) -> Vec<String> {
    let mut seen = HashSet::new();
    slots.iter().filter(|s| !windows.iter().any(|w| w.2 == s.app) && seen.insert(&s.app)).map(|s| s.app.clone()).collect()
}
fn assign(slots: &[WindowSlot], windows: &[Candidate], used: &mut HashSet<(isize, u32)>) -> Vec<Option<(isize, u32)>> {
    let mut result = vec![None; slots.len()];
    // Reserve surviving windows before matching a newly opened instance of the same app.
    for exact in [true, false] {
        for (s, r) in slots.iter().zip(&mut result) {
            if r.is_some() {
                continue;
            }
            if let Some((h, p, _)) = windows.iter().find(|(h, p, id)| *id == s.app && !used.contains(&(*h, *p)) && (!exact || s.live == Some((*h, *p)))) {
                used.insert((*h, *p));
                *r = Some((*h, *p));
            }
        }
    }
    result
}
fn screen(displays: &[crate::state::Display], key: &str) -> Option<isize> {
    displays.iter().find(|d| d.key == key).or_else(|| displays.first()).map(|d| d.monitor)
}

impl App {
    pub fn workspace(&mut self, step: Step) {
        if self.st.extras.modes.private {
            self.st.extras.restoring = None;
            return;
        }
        self.close(false);
        self.cancel(Tick::Extra(Beat::Workspace));
        self.st.extras.restoring = None;
        match step {
            Step::Stop => return,
            Step::Remove(n) => {
                self.st.extras.kept.workspaces.remove(&n);
                for slot in self.st.extras.kept.library.values_mut().filter(|s| s.workspace == Some(n)) {
                    slot.workspace = None;
                }
                self.say(title(), &format!("{} · {}", name(n), local("Deleted", "Supprimé")));
            }
            Step::Save(n) => {
                self.windows();
                let slots = capture(&self.st);
                if slots.is_empty() {
                    return self.say(title(), tr("No windows"));
                }
                self.say(&name(n), &count(slots.len()));
                self.st.extras.kept.workspaces.insert(n, slots);
            }
            Step::Restore(n, launch) => {
                let Some(waiting) = self.st.extras.kept.workspaces.get(&n).cloned() else { return };
                self.windows();
                let mut started = false;
                if launch {
                    for id in missing(&waiting, &candidates(&self.st)) {
                        if launchable(&self.st, &id) {
                            self.launch(id, false);
                            started = true;
                        }
                    }
                }
                self.st.extras.restoring = Some(Restore { total: waiting.len(), waiting, used: HashSet::new(), placed: 0, until: Instant::now() + Duration::from_secs(if started { 15 } else { 0 }) });
                return self.place_workspace();
            }
        }
        self.keep_extras();
    }
    pub fn place_workspace(&mut self) {
        if self.st.extras.modes.private {
            self.st.extras.restoring = None;
            return;
        }
        let Some(mut r) = self.st.extras.restoring.take() else { return };
        let matches = assign(&r.waiting, &candidates(&self.st), &mut r.used);
        let mut pending = vec![];
        for (s, target) in r.waiting.into_iter().zip(matches) {
            let Some((h, p)) = target else {
                pending.push(s);
                continue;
            };
            if let Some(m) = screen(&self.st.displays, &s.screen) {
                if wins::restore_workspace(h, p, m, s.bounds, s.maximized) {
                    r.placed += 1;
                    continue;
                }
            }
            r.used.remove(&(h, p));
            pending.push(s);
        }
        if pending.is_empty() || Instant::now() >= r.until {
            self.say(title(), &format!("{} · {}/{}", tr("Layout"), r.placed, r.total));
        } else {
            r.waiting = pending;
            self.st.extras.restoring = Some(r);
            self.later(Tick::Extra(Beat::Workspace), 500);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn slot(h: isize) -> WindowSlot {
        WindowSlot { app: "editor".into(), screen: "left".into(), bounds: [0., 0., 0.5, 1.], maximized: false, live: Some((h, 42)) }
    }

    #[test]
    fn surviving_instance_keeps_its_slot_across_retries() {
        let mut used = HashSet::new();
        let mut windows = vec![(2, 42, "editor".into())];
        assert_eq!(assign(&[slot(1), slot(2)], &windows, &mut used), [None, Some((2, 42))]);
        windows.push((3, 43, "editor".into()));
        assert_eq!(assign(&[slot(1)], &windows, &mut used), [Some((3, 43))]);
    }

    #[test]
    fn closed_window_handle_can_be_reused_by_new_process() {
        let mut used = HashSet::from([(2, 42)]);
        let reopened = [(2, 43, "editor".into())];
        assert_eq!(assign(&[slot(1)], &reopened, &mut used), [Some((2, 43))]);
        assert_eq!(used, HashSet::from([(2, 42), (2, 43)]));
    }

    #[test]
    fn launch_once_only_when_absent() {
        let slots = [slot(1), slot(2)];
        assert_eq!(missing(&slots, &[]), ["editor"]);
        assert!(missing(&slots, &[(9, 8, "editor".into())]).is_empty());
    }

    #[test]
    fn unplugged_screen_falls_back_to_primary() {
        let display = |monitor, key: &str| crate::state::Display { monitor, key: key.into(), name: key.into() };
        let screens = [display(4, "main"), display(2, "left")];
        assert_eq!(screen(&screens, "left"), Some(2));
        assert_eq!(screen(&screens[..1], "left"), Some(4));
        assert_eq!(screen(&[], "left"), None);
    }

    #[test]
    fn live_identifiers_are_session_only() {
        let json = serde_json::to_string(&slot(99)).unwrap();
        assert!(!json.contains("live"));
        let saved: WindowSlot = serde_json::from_str(&json).unwrap();
        assert_eq!(saved.live, None);
        assert_eq!(saved.bounds, slot(99).bounds);
    }

    #[test]
    fn private_mode_hides_saved_app_names() {
        let mut st = crate::ui::tests::state();
        st.extras.kept.workspaces.insert(0, vec![WindowSlot { app: "fictional-secret-app".into(), ..slot(1) }]);
        assert!(rows(&st, &Menu::Workspace(0)).iter().any(|(_, label, _)| label.contains("fictional-secret-app")));
        st.extras.modes.private = true;
        for menu in [Menu::Workspaces, Menu::Workspace(0), Menu::WorkspaceConfirm(0, false)] {
            assert!(rows(&st, &menu).is_empty());
        }
    }
}
