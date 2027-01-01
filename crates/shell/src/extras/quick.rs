//! Explicit bar shortcuts. Only local mode and workspace numbers and window actions,
//! never executable commands, document titles or automatic launches.
use super::{
    modes,
    shelf::{open, Row, Target},
    workspace::{self, local},
    App, At, Do,
};
use crate::{
    state::{Act, Menu, State, What},
    ui::g,
};
use smooth_core::i18n::tr;
use smooth_extras::kept::{Kept, QuickAction};
use smooth_platform::wins;

#[derive(Clone, Debug)]
pub enum Step {
    Save(Option<String>, Option<QuickAction>),
    Run(Option<Target>, QuickAction),
    DockAuto,
    DockSave(String),
    DockRemove(String),
    DockToggle(String, String),
    DockShift(String, String, isize),
}
fn action(s: Step) -> Act {
    Act::Extra(Do::Quick(s))
}
fn title() -> &'static str {
    local("Quick actions", "Actions rapides")
}
fn active(st: &State) -> Option<Target> {
    st.wins.iter().find(|w| w.hwnd == st.active && !w.minimized && !st.away.contains(&w.hwnd)).map(Target::of)
}
fn app(st: &State) -> Option<String> {
    crate::overlay::dock::active_app(st).map(str::to_string)
}
fn get<'a>(kept: &'a Kept, id: &Option<String>) -> &'a QuickAction {
    id.as_ref().and_then(|id| kept.quick_apps.get(id)).unwrap_or(&kept.quick_default)
}
fn save(kept: &mut Kept, id: &Option<String>, q: Option<QuickAction>) {
    if let Some(id) = id {
        if let Some(q) = q {
            kept.quick_apps.insert(id.clone(), q);
        } else {
            kept.quick_apps.remove(id);
        }
    } else {
        kept.quick_default = q.unwrap_or_default();
    }
}
fn valid(kept: &Kept, q: &QuickAction, has_window: bool) -> bool {
    *q != QuickAction::default()
        && q.mode.is_none_or(|n| n < 4)
        && q.layout.is_none_or(|n| n < 8 && kept.workspaces.contains_key(&n) && !q.isolate && !q.maximize)
        && (has_window || (!q.isolate && !q.maximize))
}
fn isolate() -> &'static str {
    local("Set other windows aside", "Mettre les autres fenêtres de côté")
}
fn maximize() -> &'static str {
    local("Maximize active window", "Agrandir la fenêtre active")
}
fn run(st: &State, q: &QuickAction) -> Option<Row> {
    let target = active(st);
    if !valid(&st.extras.kept, q, target.is_some()) {
        return None;
    }
    let mut parts = vec![];
    if let Some(n) = q.mode {
        parts.push(format!("Mode {}", workspace::name(n)))
    }
    if let Some(n) = q.layout {
        parts.push(format!("{} {}", local("Layout", "Disposition"), workspace::name(n)))
    }
    if q.isolate {
        parts.push(local("Isolate", "Isoler").into())
    }
    if q.maximize {
        parts.push(local("Maximize", "Agrandir").into())
    }
    Some((g::PLAY, parts.join(" + "), action(Step::Run(target, q.clone()))))
}
pub fn bar(st: &State) -> Vec<Row> {
    let id = app(st);
    let mut v = vec![];
    if !st.extras.modes.private {
        v.extend(run(st, get(&st.extras.kept, &id)));
        v.push(('\u{E945}', title().into(), open(Menu::QuickAction(id))));
    }
    v
}
pub fn rows(st: &State, m: &Menu) -> Vec<Row> {
    if st.extras.modes.private {
        return vec![];
    }
    let (Menu::QuickAction(id) | Menu::QuickMode(id) | Menu::QuickLayout(id)) = m else { return vec![] };
    let kept = &st.extras.kept;
    let q = get(kept, id);
    let edit = || open(Menu::QuickAction(id.clone()));
    let set = |q| action(Step::Save(id.clone(), Some(q)));
    let mark = |on| if on { g::CHECK } else { '\0' };
    let mut rows = vec![];
    let same = local("Unchanged", "Sans changement");
    let back = (g::BACK, tr("Back").into(), edit());
    match m {
        Menu::QuickMode(_) => {
            rows.push((' ', modes::title().into(), Act::None));
            rows.push(back);
            for mode in std::iter::once(None).chain((0..4).map(Some)) {
                rows.push((mark(q.mode == mode), mode.map(workspace::name).unwrap_or_else(|| same.into()), set(QuickAction { mode, ..q.clone() })));
            }
        }
        Menu::QuickLayout(_) => {
            rows.push((' ', workspace::title().into(), Act::None));
            rows.push(back);
            rows.push((mark(q.layout.is_none()), same.into(), set(QuickAction { layout: None, ..q.clone() })));
            if kept.workspaces.is_empty() {
                rows.push((g::ADD, local("Save a layout first", "Enregistrer une disposition").into(), open(Menu::Workspaces)));
            }
            for &n in kept.workspaces.keys().filter(|n| **n < 8) {
                rows.push((mark(q.layout == Some(n)), workspace::name(n), set(QuickAction { layout: Some(n), isolate: false, maximize: false, ..q.clone() })));
            }
        }
        _ => {
            let default = local("Default shortcut", "Raccourci par défaut");
            let label = id.as_ref().map(|id| st.app_name(id)).unwrap_or_else(|| default.into());
            rows.push((' ', label, Act::None));
            if let Some(id) = id {
                if !kept.quick_apps.contains_key(id) {
                    rows.push(('\u{1}', local("Changes apply only to this app", "Réglages propres à cette appli").into(), Act::None));
                }
                rows.push((g::SETTINGS, default.into(), open(Menu::QuickAction(None))));
            } else if let Some(id) = app(st) {
                rows.push((g::BACK, st.app_name(&id), open(Menu::QuickAction(Some(id)))));
            }
            let name = |n: Option<u8>| n.filter(|n| *n < 8).map(workspace::name).unwrap_or_else(|| same.into());
            rows.push((g::SETTINGS, format!("Mode · {}", name(q.mode)), open(Menu::QuickMode(id.clone()))));
            rows.push((g::SCREEN, format!("{} · {}", local("Layout", "Disposition"), name(q.layout)), open(Menu::QuickLayout(id.clone()))));
            rows.push((g::ISLANDS, local("Smart Dock · pinned icons", "Smart Dock · icônes épinglées").into(), open(Menu::SmartDock(app(st)))));
            if let Some(n) = q.layout {
                let note =
                    if kept.workspaces.contains_key(&n) { local("Open windows only", "Fenêtres déjà ouvertes uniquement") } else { local("Layout no longer available", "Disposition indisponible") };
                rows.push(('\u{1}', note.into(), Act::None));
            } else {
                rows.push((mark(q.isolate), isolate().into(), set(QuickAction { isolate: !q.isolate, ..q.clone() })));
                rows.push((mark(q.maximize), maximize().into(), set(QuickAction { maximize: !q.maximize, ..q.clone() })));
            }
            if id.is_none() || *id == app(st) {
                rows.extend(run(st, q));
            }
            if id.as_ref().map_or(*q != QuickAction::default(), |id| kept.quick_apps.contains_key(id)) {
                let reset = if id.is_some() { local("Use default shortcut", "Revenir au raccourci par défaut") } else { tr("Reset") };
                rows.push((g::RESTART, reset.into(), action(Step::Save(id.clone(), None))));
            }
        }
    }
    rows
}
impl App {
    pub fn quick_action(&mut self, step: Step, at: At) {
        if self.st.extras.modes.private {
            self.leave_menu();
            return;
        }
        match step {
            Step::Save(id, q) => {
                save(&mut self.st.extras.kept, &id, q);
                self.keep_extras();
                self.open_menu(What::Menu(Menu::QuickAction(id)), at.monitor, at.x, at.y);
            }
            Step::Run(target, q) => {
                self.leave_menu();
                self.close(true);
                if !valid(&self.st.extras.kept, &q, target.is_some()) || target != active(&self.st) || target.is_some_and(|k| !k.available(false)) {
                    return self.say(title(), tr("Not available"));
                }
                if let Some(n) = q.mode {
                    self.st.extras.modes.choice = modes::Choice::Manual(n);
                    self.look_around();
                }
                if let Some(n) = q.layout {
                    return self.workspace(workspace::Step::Restore(n, false));
                }
                if let Some(k) = target {
                    if q.isolate {
                        let others: Vec<_> = self.st.wins.iter().filter(|w| !w.minimized && w.hwnd != k.handle()).map(Target::of).collect();
                        for other in others {
                            self.set_aside(other)
                        }
                    }
                    if q.maximize && k.available(false) {
                        wins::resize(k.handle(), true)
                    }
                }
            }
            step => {
                let id = app(&self.st);
                let base = self.st.pins().to_vec();
                let kept = &mut self.st.extras.kept;
                match step {
                    Step::DockAuto => kept.dock_auto = !kept.dock_auto,
                    Step::DockSave(ref key) if id.as_ref() == Some(key) => {
                        kept.dock_apps.insert(key.clone(), base);
                    }
                    Step::DockRemove(ref key) if id.as_ref() == Some(key) => {
                        kept.dock_apps.remove(key);
                    }
                    Step::DockToggle(ref key, ref pin) if id.as_ref() == Some(key) && base.contains(pin) => {
                        if let Some(row) = kept.dock_apps.get_mut(key) {
                            *row = crate::overlay::dock::visible_pins(&base, row);
                            if let Some(i) = row.iter().position(|p| p == pin) {
                                row.remove(i);
                            } else {
                                row.push(pin.clone());
                            }
                        }
                    }
                    Step::DockShift(ref key, ref pin, by) if id.as_ref() == Some(key) => {
                        if let Some(row) = kept.dock_apps.get_mut(key) {
                            *row = crate::overlay::dock::visible_pins(&base, row);
                            if let Some(i) = row.iter().position(|p| p == pin) {
                                let to = i as isize + by;
                                if to >= 0 && (to as usize) < row.len() {
                                    row.swap(i, to as usize);
                                }
                            }
                        }
                    }
                    _ => return,
                }
                self.keep_extras();
                self.dirty |= crate::views::topic::APPS;
                self.open_menu(What::Menu(Menu::SmartDock(id)), at.monitor, at.x, at.y);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quick_default_can_be_overridden_disabled_and_reinstated() {
        let mut k = Kept::default();
        let app = Some("Tasks".into());
        let default = QuickAction { mode: Some(2), ..Default::default() };
        let focus = QuickAction { mode: Some(0), maximize: true, isolate: true, ..Default::default() };
        save(&mut k, &None, Some(default.clone()));
        assert_eq!(get(&k, &app), &default);
        save(&mut k, &app, Some(focus.clone()));
        assert_eq!(get(&k, &app), &focus);
        assert_eq!(get(&k, &Some("Paint".into())), &default);
        save(&mut k, &app, Some(QuickAction::default()));
        assert!(!valid(&k, get(&k, &app), true));
        save(&mut k, &app, None);
        assert_eq!(get(&k, &app), &default);
    }
    #[test]
    fn quick_rejects_missing_layout_and_conflicting_actions_before_applying_a_mode() {
        let mut k = Kept::default();
        let mut q = QuickAction { mode: Some(0), layout: Some(2), ..Default::default() };
        assert!(!valid(&k, &q, true));
        k.workspaces.insert(2, vec![Default::default()]);
        assert!(valid(&k, &q, false));
        q.maximize = true;
        assert!(!valid(&k, &q, true));
        q.layout = None;
        assert!(!valid(&k, &q, false));
        assert!(valid(&k, &q, true));
        q.mode = Some(4);
        assert!(!valid(&k, &q, true));
    }
    #[test]
    fn quick_bar_follows_active_app_and_never_acts_on_a_minimized_window() {
        let mut st = crate::ui::tests::state();
        for (hwnd, id) in [(12, "Notes"), (15, "Paint")] {
            st.owner.insert(hwnd, id.into());
            st.wins.push(wins::Win { hwnd, title: "private".into(), aumid: id.into(), exe: String::new(), pid: 42, minimized: false, monitor: 1 });
        }
        let q = QuickAction { mode: Some(1), isolate: true, ..Default::default() };
        save(&mut st.extras.kept, &Some("Paint".into()), Some(q.clone()));
        st.active = 12;
        assert_eq!(bar(&st).len(), 1);
        st.active = 15;
        assert!(matches!(&bar(&st)[0].2,Act::Extra(Do::Quick(Step::Run(Some(k),value))) if k.handle()==15 && *value==q));
        st.wins[1].minimized = true;
        assert_eq!(bar(&st).len(), 1);
    }
}
