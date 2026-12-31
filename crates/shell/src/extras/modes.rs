//! Session overrides are separate from the user's saved Windows and shell settings.
use super::{App, Do, workspace};
use crate::state::{Act, Menu, State, What};
use crate::ui::g;
use smooth_extras::kept::Mode;
use std::collections::{BTreeMap, BTreeSet};

type Profiles = BTreeMap<u8, Mode>;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    #[default]
    Auto,
    Off,
    Manual(u8),
}
#[derive(Default)]
pub struct Session {
    pub manual_privacy: bool,
    pub share_detected: bool,
    pub private: bool,
    /// The first protected frame must replace the old content without a cross-fade.
    pub redact_frame: bool,
    pub affinity_failed: bool,
    pub choice: Choice,
    pub active: Option<u8>,
    pub effects: Mode,
}
#[derive(Clone, Debug)]
pub enum Step {
    Select(Choice),
    ManualPrivacy,
    AutoPrivacy,
    Privacy(u8),
    Calm(u8),
    Quiet(u8),
    Hide(u8),
    Games,
    Output(u8, Option<(String, u8)>),
    Mic(u8, Option<String>),
    Focus(u8),
    App(u8, Option<String>),
}
fn profile(saved: &Profiles, n: u8) -> Mode {
    saved.get(&n).cloned().unwrap_or_else(|| Mode { calm: n == 1 || n == 2, quiet: true, hide: n == 2, ..Mode::default() })
}
impl Session {
    pub fn privacy_requested(&self, automatic: bool) -> bool {
        self.manual_privacy || self.effects.privacy || (automatic && self.share_detected)
    }
    pub fn resolve(&self, saved: &Profiles, game: bool, open: impl Fn(&str) -> bool) -> (Option<u8>, Mode) {
        let active = match self.choice {
            Choice::Manual(n) => Some(n),
            Choice::Off => None,
            Choice::Auto => [3, 1, 2, 0].into_iter().find(|n| saved.get(n).is_some_and(|p| (*n == 1 && p.games && game) || p.app.as_deref().is_some_and(&open))),
        };
        (active, active.map(|n| profile(saved, n)).unwrap_or_default())
    }
}
fn local(en: &'static str, fr: &'static str) -> &'static str {
    if smooth_core::i18n::language_code() == "fr" { fr } else { en }
}
pub fn privacy_title() -> &'static str {
    local("Privacy mode", "Mode confidentiel")
}
pub fn title() -> &'static str {
    local("Smart modes", "Modes intelligents")
}
fn action(s: Step) -> Act {
    Act::Extra(Do::Mode(s))
}
fn menu(m: Menu) -> Act {
    Act::Open(What::Menu(m))
}
pub fn rows(st: &State, m: &Menu) -> Vec<(char, String, Act)> {
    let x = &st.extras;
    let mut v = vec![];
    let tick = |on| if on { g::CHECK } else { '\u{E739}' };
    let back = |m| (g::BACK, local("Back", "Retour").into(), menu(m));
    let note = |s: &str| ('\u{1}', s.to_owned(), Act::None);
    match *m {
        Menu::Privacy => {
            v.push((' ', privacy_title().into(), Act::None));
            v.push(back(Menu::Modes));
            v.push((tick(x.modes.manual_privacy), local("Enable for this session", "Activer pour cette session").into(), action(Step::ManualPrivacy)));
            v.push((tick(x.kept.privacy_on_share), local("When sharing is detected", "Si un partage est détecté").into(), action(Step::AutoPrivacy)));
            if x.modes.effects.privacy {
                v.push(note(local("Enabled by current profile", "Activé par le profil en cours")));
            }
            if x.modes.share_detected && x.kept.privacy_on_share {
                v.push(note(local("Sharing detected", "Partage détecté")));
            }
            v.push(note(if x.modes.private { local("Active · Opaline alerts hidden", "Actif · alertes Opaline masquées") } else { local("Inactive", "Inactif") }));
            if x.modes.affinity_failed {
                v.push((g::INFO, local("Capture setting failed", "Échec du réglage de capture").into(), Act::None));
            }
            v.push(note(local("Windows alerts remain visible", "Alertes Windows toujours visibles")));
            v.push(note(local("Some captures go undetected", "Détection partielle des captures")));
            v.push(note(local("Check the stream preview", "Vérifier l’aperçu du partage")));
        }
        Menu::Modes => {
            v.push((' ', title().into(), Act::None));
            v.push((tick(x.modes.private), privacy_title().into(), menu(Menu::Privacy)));
            v.push((tick(x.modes.choice == Choice::Auto), local("Automatic", "Automatique").into(), action(Step::Select(Choice::Auto))));
            v.push((tick(x.modes.choice == Choice::Off), local("Off for this session", "Désactiver pour cette session").into(), action(Step::Select(Choice::Off))));
            v.push(note(local("Profiles in priority order", "Profils par ordre de priorité")));
            for n in [3, 1, 2, 0] {
                let active = x.modes.active == Some(n);
                let mut label = workspace::name(n);
                if active {
                    label.push_str(local(" · active", " · actif"));
                }
                v.push((if active { g::CHECK } else { g::SETTINGS }, label, menu(Menu::Mode(n))));
            }
        }
        Menu::Mode(n) => {
            let p = profile(&x.kept.modes, n);
            v.push((' ', workspace::name(n), Act::None));
            v.push(back(Menu::Modes));
            v.push((g::PLAY, local("Activate manually", "Activer manuellement").into(), action(Step::Select(Choice::Manual(n)))));
            v.push(note(local("Temporary effects", "Effets temporaires")));
            v.push((tick(p.calm), local("Reduce motion and effects", "Réduire les animations et effets").into(), action(Step::Calm(n))));
            v.push((tick(p.quiet), local("Silence Opaline alerts", "Couper les alertes Opaline").into(), action(Step::Quiet(n))));
            v.push((tick(p.privacy), privacy_title().into(), action(Step::Privacy(n))));
            v.push((tick(p.hide), local("Auto-hide bar", "Masquer automatiquement la barre").into(), action(Step::Hide(n))));
            v.push((g::SETTINGS, local("Audio sessions", "Sessions audio").into(), menu(Menu::ModeAudio(n))));
            v.push(note(local("Automatic triggers", "Déclencheurs automatiques")));
            if n == 1 {
                v.push((tick(p.games), local("Full-screen game", "Jeu en plein écran").into(), action(Step::Games)));
            }
            let label =
                p.app.as_deref().map(|id| format!("{} · {}", local("Open", "Ouvert"), st.app_name(id))).unwrap_or_else(|| local("Choose an open app", "Choisir une application ouverte").into());
            v.push((g::WINDOW, label, menu(Menu::ModeApps(n))));
            v.push((g::SCREEN, local("Workspace", "Espace de travail").into(), menu(Menu::Workspace(n))));
        }
        Menu::ModeAudio(n) => {
            let p = profile(&x.kept.modes, n);
            let sound = &st.sound;
            v.push((' ', format!("Audio · {}", workspace::name(n)), Act::None));
            v.push(back(Menu::Mode(n)));
            v.push(note(local("Multimedia output and volume", "Sortie multimédia et volume")));
            if let Some((id, level)) = &p.output {
                let name = sound.devices.iter().find(|d| d.id == *id).map_or(local("Unavailable", "Indisponible"), |d| d.name.as_str());
                v.push((g::CHECK, format!("{level} % · {name}"), Act::None));
                v.push((g::BACK, local("Forget output", "Oublier la sortie").into(), action(Step::Output(n, None))));
            }
            if let Some(device) = sound.devices.iter().find(|d| d.id == sound.device) {
                let level = (sound.volume * 100.).round() as u8;
                v.push((g::SETTINGS, format!("{} · {level} % · {}", local("Save", "Mémoriser"), device.name), action(Step::Output(n, Some((device.id.clone(), level))))));
            }
            v.push(note(local("Multimedia microphone", "Micro multimédia")));
            if let Some(id) = &p.microphone {
                let label = if sound.microphone.as_ref().is_some_and(|d| d.id == *id) { local("Current mic saved", "Micro actuel mémorisé") } else { local("Another mic saved", "Autre micro mémorisé") };
                v.push((g::CHECK, label.into(), Act::None));
                v.push((g::BACK, local("Forget microphone", "Oublier le micro").into(), action(Step::Mic(n, None))));
            }
            if let Some(d) = &sound.microphone {
                v.push((g::SETTINGS, format!("{} · {}", local("Save", "Mémoriser"), d.name), action(Step::Mic(n, Some(d.id.clone())))));
            }
            v.push(note(local("Teams, Discord, Zoom, Skype", "Teams, Discord, Zoom, Skype")));
            v.push((tick(p.focus_audio), local("Focus Audio · others at 30%", "Focus Audio · autres à 30 %").into(), action(Step::Focus(n))));
        }
        Menu::ModeApps(n) => {
            let p = profile(&x.kept.modes, n);
            v.push((' ', workspace::name(n), Act::None));
            v.push(back(Menu::Mode(n)));
            v.push((tick(p.app.is_none()), local("No application", "Aucune application").into(), action(Step::App(n, None))));
            let apps: BTreeSet<_> = st.owner.values().chain(p.app.iter()).filter(|id| !id.is_empty()).map(|id| (st.app_name(id), id)).collect();
            for (name, id) in apps {
                v.push((tick(p.app.as_ref() == Some(id)), name, action(Step::App(n, Some(id.clone())))));
            }
        }
        _ => {}
    }
    v
}
impl App {
    pub fn mode_action(&mut self, s: Step) {
        let x = &mut self.st.extras;
        let target = match s {
            Step::ManualPrivacy => {
                x.modes.manual_privacy ^= true;
                self.sync_privacy(false);
                Menu::Privacy
            }
            Step::AutoPrivacy => {
                x.kept.privacy_on_share ^= true;
                self.keep_extras();
                self.sync_privacy(true);
                Menu::Privacy
            }
            Step::Select(choice) => {
                x.modes.choice = choice;
                Menu::Modes
            }
            s => {
                let audio = matches!(s, Step::Output(..) | Step::Mic(..) | Step::Focus(_));
                let n = match s {
                    Step::Output(n, _) | Step::Mic(n, _) | Step::Focus(n) => n,
                    Step::Games => 1,
                    Step::Privacy(n) | Step::Calm(n) | Step::Hide(n) | Step::Quiet(n) | Step::App(n, _) => n,
                    _ => unreachable!(),
                };
                let mut p = profile(&x.kept.modes, n);
                match s {
                    Step::Output(_, output) => p.output = output,
                    Step::Mic(_, mic) => p.microphone = mic,
                    Step::Focus(_) => p.focus_audio ^= true,
                    Step::Privacy(_) => p.privacy ^= true,
                    Step::Games => p.games ^= true,
                    Step::App(_, app) => p.app = app,
                    Step::Calm(_) => p.calm ^= true,
                    Step::Hide(_) => p.hide ^= true,
                    Step::Quiet(_) => p.quiet ^= true,
                    _ => unreachable!(),
                }
                x.kept.modes.insert(n, p);
                self.keep_extras();
                if audio { Menu::ModeAudio(n) } else { Menu::Mode(n) }
            }
        };
        self.look_around();
        self.open(What::Menu(target), Some(self.here()), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn privacy_sources_are_independent() {
        let mut s = Session::default();
        assert!(!s.privacy_requested(true));
        s.share_detected = true;
        assert!(!s.privacy_requested(false));
        assert!(s.privacy_requested(true));
        s.manual_privacy = true;
        s.share_detected = false;
        assert!(s.privacy_requested(true));
        s.effects.privacy = true;
        s.manual_privacy = false;
        assert!(s.privacy_requested(false));
        s.effects = Mode::default();
        assert!(!s.privacy_requested(true));
    }
    #[test]
    fn privacy_masks_panels_but_keeps_controls_accessible() {
        use crate::views::sensitive;
        use crate::extras::Extra;
        for w in [
            What::Home, What::Calendar, What::Clips, What::Shot, What::Code, What::Note, What::Player,
            What::Windows("Test".into()), What::Extra(Extra::Convert), What::Menu(Menu::File("test".into())), What::Menu(Menu::SmartDrop(3)),
        ] {
            assert!(sensitive(&w));
        }
        assert!(!sensitive(&What::Menu(Menu::Privacy)));
        assert!(!sensitive(&What::Menu(Menu::Modes)));
    }
    #[test]
    fn triggers_are_opt_in_and_release_in_priority_order() {
        let mut saved = Profiles::new();
        let s = Session::default();
        assert_eq!(s.resolve(&saved, true, |_| true), (None, Mode::default()));
        for (n, id) in [(0, "editor"), (2, "video"), (3, "studio")] {
            saved.insert(n, Mode { app: Some(id.into()), ..profile(&saved, n) });
        }
        saved.insert(1, Mode { games: true, ..profile(&saved, 1) });
        assert_eq!(s.resolve(&saved, true, |_| true).0, Some(3));
        assert_eq!(s.resolve(&saved, true, |id| id != "studio").0, Some(1));
        assert_eq!(s.resolve(&saved, false, |id| id != "studio").0, Some(2));
        assert_eq!(s.resolve(&saved, false, |id| id == "editor").0, Some(0));
        assert_eq!(s.resolve(&saved, false, |_| false), (None, Mode::default()));
    }
    #[test]
    fn audio_is_optional_and_released_with_the_mode() {
        let mut p = profile(&Profiles::new(), 0);
        assert!(p.output.is_none() && p.microphone.is_none() && !p.focus_audio);
        p.output = Some(("speakers".into(), 42));
        p.microphone = Some("usb".into());
        p.focus_audio = true;
        let saved = Profiles::from([(0, p.clone())]);
        let mut session = Session { choice: Choice::Manual(0), ..Default::default() };
        assert_eq!(session.resolve(&saved, false, |_| false).1, p);
        session.choice = Choice::Off;
        assert_eq!(session.resolve(&saved, false, |_| false).1, Mode::default());
        assert_eq!(saved[&0], p);
    }
    #[test]
    fn manual_and_off_override_automatic_triggers() {
        let mut s = Session::default();
        let saved = Profiles::from([(1, Mode { games: true, ..Default::default() })]);
        s.choice = Choice::Manual(2);
        let (active, p) = s.resolve(&saved, true, |_| true);
        assert_eq!(active, Some(2));
        assert!(p.hide && p.calm && p.quiet);
        s.choice = Choice::Off;
        assert_eq!(s.resolve(&saved, true, |_| true), (None, Mode::default()));
        s.choice = Choice::Auto;
        assert_eq!(s.resolve(&saved, true, |_| true).0, Some(1));
    }
    #[test]
    fn temporary_overrides_leave_preferences_intact() {
        use smooth_core::config::Config;
        let mut st = State::new(Config::default(), smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "fr", accent: None });
        let before = (st.moves(), st.saving(), st.hide_on(0));
        st.extras.modes.effects = profile(&Profiles::new(), 2);
        assert!(!st.moves() && st.saving());
        assert_eq!(st.hide_on(0), smooth_core::config::Hide::Always);
        st.extras.modes.effects = Mode::default();
        assert_eq!(before, (st.moves(), st.saving(), st.hide_on(0)));
    }
}
