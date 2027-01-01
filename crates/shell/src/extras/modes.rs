//! Session overrides are separate from the user's saved Windows and shell settings.
use super::{workspace, App, Do, Extra};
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
    /// Parsed clipboard settings remain in memory until the user applies or cancels them.
    pub import: Option<(u8, Shared)>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shared {
    calm: bool,
    quiet: bool,
    privacy: bool,
    hide: bool,
    focus_audio: bool,
    games: bool,
}
impl Shared {
    const PREFIX: &'static str = "OPM1-";
    fn from_mode(p: &Mode) -> Self {
        Self { calm: p.calm, quiet: p.quiet, privacy: p.privacy, hide: p.hide, focus_audio: p.focus_audio, games: p.games }
    }
    fn code(self) -> String {
        let bits = u8::from(self.calm) | (u8::from(self.quiet) << 1) | (u8::from(self.privacy) << 2) | (u8::from(self.hide) << 3) | (u8::from(self.focus_audio) << 4) | (u8::from(self.games) << 5);
        format!("{}{:02X}", Self::PREFIX, bits)
    }
    fn parse(s: &str) -> Option<Self> {
        let hex = s.trim().strip_prefix(Self::PREFIX)?;
        if hex.len() != 2 || !hex.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let bits = u8::from_str_radix(hex, 16).ok()?;
        if bits & !0x3f != 0 {
            return None;
        }
        Some(Self { calm: bits & 1 != 0, quiet: bits & 2 != 0, privacy: bits & 4 != 0, hide: bits & 8 != 0, focus_audio: bits & 16 != 0, games: bits & 32 != 0 })
    }
    fn apply(self, p: &mut Mode, n: u8) {
        p.calm = self.calm;
        p.quiet = self.quiet;
        p.privacy = self.privacy;
        p.hide = self.hide;
        p.focus_audio = self.focus_audio;
        p.games = n == 1 && self.games;
    }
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
    RestoreLayout(u8),
    StartFocus,
    ShowObs,
    DetectObs,
    Games,
    Output(u8, Option<(String, u8)>),
    Mic(u8, Option<String>),
    CommunicationOutput(u8, Option<String>),
    CommunicationMic(u8, Option<String>),
    ApplicationVolume(u8, String, Option<u8>),
    Focus(u8),
    App(u8, Option<String>),
    Copy(u8),
    Preview(u8),
    Apply(u8),
    Cancel(u8),
}
fn profile(saved: &Profiles, n: u8) -> Mode {
    saved.get(&n).cloned().unwrap_or_else(|| Mode { calm: n == 1 || n == 2, quiet: true, hide: n == 2, privacy: n == 3, ..Mode::default() })
}
impl Session {
    pub fn privacy_requested(&self, automatic: bool) -> bool {
        self.manual_privacy || self.effects.privacy || (automatic && self.share_detected)
    }
    #[cfg(test)]
    fn resolve(&self, saved: &Profiles, game: bool, open: impl Fn(&str) -> bool) -> (Option<u8>, Mode) {
        self.resolve_with_obs(saved, game, false, open)
    }
    pub fn resolve_with_obs(&self, saved: &Profiles, game: bool, obs: bool, open: impl Fn(&str) -> bool) -> (Option<u8>, Mode) {
        let active = match self.choice {
            Choice::Manual(n) => Some(n),
            Choice::Off => None,
            Choice::Auto => [3, 1, 2, 0].into_iter().find(|n| saved.get(n).is_some_and(|p| (*n == 1 && p.games && game) || (*n == 3 && p.detect_obs && obs) || p.app.as_deref().is_some_and(&open))),
        };
        (active, active.map(|n| profile(saved, n)).unwrap_or_default())
    }
}
pub fn obs_window(st: &State) -> Option<isize> {
    st.wins
        .iter()
        .find(|w| {
            let exe = w.exe.rsplit(['\\', '/']).next().unwrap_or("");
            !st.away.contains(&w.hwnd) && (exe.eq_ignore_ascii_case("obs64.exe") || exe.eq_ignore_ascii_case("obs32.exe"))
        })
        .map(|w| w.hwnd)
}

#[derive(Default, Debug, PartialEq)]
struct Entry {
    focus: bool,
    restore: bool,
    obs: Option<isize>,
}

fn entry(st: &State, n: u8) -> Entry {
    let m = &st.extras.modes;
    if m.active != Some(n) || m.private || n >= 4 {
        return Entry::default();
    }
    Entry {
        focus: n == 0 && m.effects.start_focus && st.timer.is_none(),
        restore: m.effects.restore_layout && st.extras.kept.workspaces.contains_key(&n) && st.extras.restoring.is_none(),
        obs: if n == 3 && m.effects.show_obs { obs_window(st) } else { None },
    }
}
fn local(en: &'static str, fr: &'static str) -> &'static str {
    if smooth_core::i18n::language_code() == "fr" {
        fr
    } else {
        en
    }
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
            // Keep the privacy switch accessible without exposing the profile's apps or devices.
            if x.modes.private {
                return v;
            }
            v.push((g::SETTINGS, local("Audio sessions", "Sessions audio").into(), menu(Menu::ModeAudio(n))));
            v.push(note(local("Automatic triggers", "Déclencheurs automatiques")));
            if n == 1 {
                v.push((tick(p.games), local("Full-screen game", "Jeu en plein écran").into(), action(Step::Games)));
            }
            if n == 3 {
                v.push((tick(p.detect_obs), local("OBS Studio open on this desktop", "OBS Studio ouvert sur ce bureau").into(), action(Step::DetectObs)));
            }
            let label =
                p.app.as_deref().map(|id| format!("{} · {}", local("Open", "Ouvert"), st.app_name(id))).unwrap_or_else(|| local("Choose an open app", "Choisir une application ouverte").into());
            v.push((g::WINDOW, label, menu(Menu::ModeApps(n))));
            v.push((g::SCREEN, local("Workspace", "Espace de travail").into(), menu(Menu::Workspace(n))));
            v.push(note(local("On entry outside privacy mode", "À l’entrée hors mode confidentiel")));
            if x.kept.workspaces.contains_key(&n) || p.restore_layout {
                v.push((tick(p.restore_layout), local("Reposition open windows", "Replacer les fenêtres ouvertes").into(), action(Step::RestoreLayout(n))));
            } else {
                v.push(note(local("Save a workspace to restore its layout", "Enregistrez un espace pour le restaurer")));
            }
            if n == 0 {
                v.push((tick(p.start_focus), local("Start focus if no timer is running", "Concentration si le minuteur est libre").into(), action(Step::StartFocus)));
            }
            if n == 3 {
                v.push((tick(p.show_obs), local("Bring open OBS Studio to front", "Mettre OBS Studio au premier plan").into(), action(Step::ShowObs)));
            }
            v.push(note(local("Actions on request", "Actions sur demande")));
            match n {
                0 => {
                    v.push((g::FOCUS, local("Start focus timer", "Démarrer le minuteur de concentration").into(), Act::Focus));
                    if x.kept.workspaces.contains_key(&n) {
                        v.push((g::WINDOW, local("Restore open windows", "Restaurer les fenêtres ouvertes").into(), Act::Extra(Do::Workspace(workspace::Step::Restore(n, false)))));
                    }
                    v.push((g::SETTINGS, local("Quick shortcuts", "Raccourcis rapides").into(), menu(Menu::QuickAction(None))));
                }
                1 => {
                    v.push((g::MIC, local("Open soundboard", "Ouvrir la soundboard").into(), Act::Open(What::Extra(Extra::Sound))));
                }
                2 => {
                    v.push((g::MIC, local("Choose audio output", "Choisir la sortie audio").into(), Act::Open(What::Quick(crate::state::Quick::Sound))));
                }
                3 => {
                    if let Some(hwnd) = obs_window(st) {
                        v.push((g::WINDOW, local("Show OBS Studio", "Afficher OBS Studio").into(), Act::Window(hwnd)));
                    }
                    v.push((g::MIC, local("Microphone and soundboard", "Micro et soundboard").into(), Act::Open(What::Extra(Extra::Sound))));
                    v.push((g::SETTINGS, local("Quick shortcuts", "Raccourcis rapides").into(), menu(Menu::QuickAction(None))));
                    v.push((g::SCREEN, local("System widgets", "Widgets système").into(), menu(Menu::DesktopWidgets)));
                }
                _ => {}
            }
            v.push(note(local("Share settings without apps or devices", "Partager les réglages sans applications ni périphériques")));
            v.push((g::COPY, local("Copy profile code", "Copier le code du profil").into(), action(Step::Copy(n))));
            v.push((g::PASTE, local("Preview code from clipboard", "Aperçu du code du presse-papiers").into(), action(Step::Preview(n))));
            if let Some((target, shared)) = x.modes.import.filter(|(target, _)| *target == n) {
                v.clear();
                v.push((' ', workspace::name(n), Act::None));
                let state = |on| if on { local("on", "oui") } else { local("off", "non") };
                v.push(note(local("Preview — no changes yet", "Aperçu — aucune modification effectuée")));
                for (en, fr, on) in [
                    ("Reduce effects", "Réduire les effets", shared.calm),
                    ("Silence Opaline alerts", "Couper les alertes Opaline", shared.quiet),
                    ("Privacy mode", "Mode confidentiel", shared.privacy),
                    ("Auto-hide bar", "Masquer la barre", shared.hide),
                    ("Focus Audio", "Focus Audio", shared.focus_audio),
                ] {
                    v.push(note(&format!("{} · {}", local(en, fr), state(on))));
                }
                if target == 1 {
                    v.push(note(&format!("{} · {}", local("Game trigger", "Déclencheur jeu"), state(shared.games))));
                }
                v.push(note(local("Local apps, audio devices and workspaces stay as saved", "Applications, périphériques audio et espaces locaux conservés")));
                v.push((g::CHECK, local("Apply these settings", "Appliquer ces réglages").into(), action(Step::Apply(n))));
                v.push((g::BACK, local("Cancel preview", "Annuler l’aperçu").into(), action(Step::Cancel(n))));
            }
        }
        Menu::ModeVolume(n, ref exe) if !x.modes.private => {
            let p = profile(&x.kept.modes, n);
            let saved = p.application_volumes.get(exe);
            let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
            let set = |level| action(Step::ApplicationVolume(n, exe.clone(), level));
            v.push((' ', format!("{} · {name}", workspace::name(n)), Act::None));
            v.push(back(Menu::ModeAudio(n)));
            if let Some(session) = st.sound.sessions.iter().find(|s| s.exe.eq_ignore_ascii_case(exe)) {
                let level = (session.volume * 100.).round().clamp(0., 100.) as u8;
                v.push((g::SETTINGS, format!("{} · {level} %", local("Save current level", "Mémoriser le volume actuel")), set(Some(level))));
            }
            if saved.is_some() {
                v.push((g::BACK, local("Forget volume", "Oublier le volume").into(), set(None)));
            }
            v.push(note(local("Mode volume · mute unchanged", "Volume du mode · sourdine inchangée")));
            for level in (0..=100).rev().step_by(5) {
                v.push((tick(saved == Some(&level)), format!("{level} %"), set(Some(level))));
            }
        }
        Menu::ModeAudio(n) if !x.modes.private => {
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
                let label =
                    if sound.microphone.as_ref().is_some_and(|d| d.id == *id) { local("Current mic saved", "Micro actuel mémorisé") } else { local("Another mic saved", "Autre micro mémorisé") };
                v.push((g::CHECK, label.into(), Act::None));
                v.push((g::BACK, local("Forget microphone", "Oublier le micro").into(), action(Step::Mic(n, None))));
            }
            if let Some(d) = &sound.microphone {
                v.push((g::SETTINGS, format!("{} · {}", local("Save", "Mémoriser"), d.name), action(Step::Mic(n, Some(d.id.clone())))));
            }
            v.push(note(local("Communication output", "Sortie de communication")));
            if let Some(id) = &p.communication_output {
                let name = sound.devices.iter().find(|d| d.id == *id).map_or(local("Unavailable", "Indisponible"), |d| d.name.as_str());
                v.push((g::CHECK, name.into(), Act::None));
                v.push((g::BACK, local("Forget communication output", "Oublier la sortie de communication").into(), action(Step::CommunicationOutput(n, None))));
            }
            if let Some(d) = &sound.communication_output {
                v.push((g::SETTINGS, format!("{} · {}", local("Save", "Mémoriser"), d.name), action(Step::CommunicationOutput(n, Some(d.id.clone())))));
            }
            v.push(note(local("Communication microphone", "Micro de communication")));
            if let Some(id) = &p.communication_microphone {
                let name = if sound.communication_microphone.as_ref().is_some_and(|d| d.id == *id) {
                    local("Current mic saved", "Micro actuel mémorisé")
                } else {
                    local("Another mic saved", "Autre micro mémorisé")
                };
                v.push((g::CHECK, name.into(), Act::None));
                v.push((g::BACK, local("Forget communication microphone", "Oublier le micro de communication").into(), action(Step::CommunicationMic(n, None))));
            }
            if let Some(d) = &sound.communication_microphone {
                v.push((g::SETTINGS, format!("{} · {}", local("Save", "Mémoriser"), d.name), action(Step::CommunicationMic(n, Some(d.id.clone())))));
            }
            v.push(note(local("Application volumes", "Volumes par application")));
            for (exe, level) in &p.application_volumes {
                let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
                v.push((g::CHECK, format!("{name} · {level} %"), menu(Menu::ModeVolume(n, exe.clone()))));
            }
            for session in sound.sessions.iter().filter(|s| !s.exe.is_empty() && !p.application_volumes.keys().any(|e| e.eq_ignore_ascii_case(&s.exe))) {
                let name = session.exe.rsplit(['\\', '/']).next().unwrap_or(&session.exe);
                let level = (session.volume * 100.).round().clamp(0., 100.) as u8;
                v.push((g::SETTINGS, format!("{name} · {level} %"), menu(Menu::ModeVolume(n, session.exe.clone()))));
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
    pub(super) fn enter_mode(&mut self, n: u8) {
        if self.run.trial || self.run.hands_off {
            return;
        }
        let actions = entry(&self.st, n);
        if actions.focus {
            self.st.timer = Some(crate::state::Timer::new(self.st.cfg.home.focus_minutes * 60, true));
            self.timer_changed();
        }
        if actions.restore {
            self.workspace(workspace::Step::Restore(n, false));
        }
        if let Some(h) = actions.obs.filter(|h| obs_window(&self.st) == Some(*h)) {
            self.close(false);
            smooth_platform::wins::activate(h);
        }
    }
    pub fn mode_action(&mut self, s: Step) {
        let pasted = if matches!(&s, Step::Preview(_)) { self.pasted() } else { None };
        let x = &mut self.st.extras;
        let target = match s {
            Step::Copy(n) => {
                let code = Shared::from_mode(&profile(&x.kept.modes, n)).code();
                if self.copy(&code) {
                    self.say(title(), local("Profile code copied", "Code du profil copié"));
                }
                Menu::Mode(n)
            }
            Step::Preview(n) => {
                x.modes.import = pasted.as_deref().and_then(Shared::parse).map(|p| (n, p));
                if x.modes.import.is_none() {
                    self.say(title(), local("Invalid profile code", "Code de profil invalide"));
                }
                Menu::Mode(n)
            }
            Step::Apply(n) => {
                if let Some((target, shared)) = x.modes.import.take().filter(|(target, _)| *target == n) {
                    let mut p = profile(&x.kept.modes, target);
                    shared.apply(&mut p, target);
                    x.kept.modes.insert(target, p);
                    self.keep_extras();
                }
                Menu::Mode(n)
            }
            Step::Cancel(n) => {
                x.modes.import = None;
                Menu::Mode(n)
            }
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
                let audio = matches!(s, Step::Output(..) | Step::Mic(..) | Step::CommunicationOutput(..) | Step::CommunicationMic(..) | Step::ApplicationVolume(..) | Step::Focus(_));
                let n = match s {
                    Step::Output(n, _) | Step::Mic(n, _) | Step::CommunicationOutput(n, _) | Step::CommunicationMic(n, _) | Step::ApplicationVolume(n, _, _) | Step::Focus(n) => n,
                    Step::Games => 1,
                    Step::RestoreLayout(n) => n,
                    Step::StartFocus => 0,
                    Step::ShowObs | Step::DetectObs => 3,
                    Step::Privacy(n) | Step::Calm(n) | Step::Hide(n) | Step::Quiet(n) | Step::App(n, _) => n,
                    _ => unreachable!(),
                };
                let mut p = profile(&x.kept.modes, n);
                match s {
                    Step::Output(_, output) => p.output = output,
                    Step::Mic(_, mic) => p.microphone = mic,
                    Step::CommunicationOutput(_, output) => p.communication_output = output,
                    Step::CommunicationMic(_, mic) => p.communication_microphone = mic,
                    Step::ApplicationVolume(_, exe, level) => {
                        if let Some(level) = level {
                            p.application_volumes.insert(exe, level.min(100));
                        } else {
                            p.application_volumes.remove(&exe);
                        }
                    }
                    Step::Focus(_) => p.focus_audio ^= true,
                    Step::Privacy(_) => p.privacy ^= true,
                    Step::Games => p.games ^= true,
                    Step::RestoreLayout(_) => p.restore_layout ^= true,
                    Step::StartFocus => p.start_focus ^= true,
                    Step::ShowObs => p.show_obs ^= true,
                    Step::DetectObs => p.detect_obs ^= true,
                    Step::App(_, app) => p.app = app,
                    Step::Calm(_) => p.calm ^= true,
                    Step::Hide(_) => p.hide ^= true,
                    Step::Quiet(_) => p.quiet ^= true,
                    _ => unreachable!(),
                }
                x.kept.modes.insert(n, p);
                self.keep_extras();
                if audio {
                    Menu::ModeAudio(n)
                } else {
                    Menu::Mode(n)
                }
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
    fn obs_trigger_is_local_opt_in_and_respects_overrides() {
        let mut st = crate::ui::tests::state();
        let mut session = Session::default();
        let mut saved = Profiles::new();
        let mut stream = profile(&saved, 3);
        assert!(!stream.detect_obs && !stream.show_obs && !stream.restore_layout);
        stream.detect_obs = true;
        stream.show_obs = true;
        saved.insert(3, stream.clone());
        assert_eq!(session.resolve_with_obs(&saved, false, false, |_| false).0, None);
        assert_eq!(session.resolve_with_obs(&saved, false, true, |_| false).0, Some(3));
        session.choice = Choice::Manual(0);
        assert_eq!(session.resolve_with_obs(&saved, false, true, |_| false).0, Some(0));
        session.choice = Choice::Off;
        assert_eq!(session.resolve_with_obs(&saved, false, true, |_| false).0, None);
        let mut other = Mode::default();
        Shared::from_mode(&stream).apply(&mut other, 3);
        assert!(!other.detect_obs && !other.show_obs);
        st.wins = vec![smooth_platform::wins::Win { hwnd: 9, title: "OBS".into(), aumid: String::new(), exe: "fake-obs64.exe".into(), pid: 3, minimized: false, monitor: 1 }];
        assert_eq!(obs_window(&st), None);
        st.wins[0].exe = r"C:\Apps\OBS64.EXE".into();
        st.extras.modes.active = Some(3);
        st.extras.modes.effects = stream;
        assert_eq!(entry(&st, 3).obs, Some(9));
        st.away.push(9);
        assert_eq!(entry(&st, 3).obs, None);
    }
    #[test]
    fn entry_keeps_existing_timers_and_rejects_stale_and_private_events() {
        let mut st = crate::ui::tests::state();
        st.extras.modes.active = Some(0);
        st.extras.modes.effects = Mode { restore_layout: true, start_focus: true, ..Default::default() };
        assert_eq!(entry(&st, 0), Entry { focus: true, ..Default::default() });
        st.extras.kept.workspaces.insert(0, vec![Default::default()]);
        st.timer = Some(crate::state::Timer::new(60, false));
        assert_eq!(entry(&st, 0), Entry { restore: true, ..Default::default() });
        assert_eq!(entry(&st, 2), Entry::default());
        st.extras.modes.private = true;
        assert_eq!(entry(&st, 0), Entry::default());
    }
    #[test]
    fn shared_code_contains_only_switches_and_requires_explicit_application() {
        let mut p = profile(&Profiles::new(), 1);
        p.app = Some("C:\\private\\document.exe".into());
        p.output = Some(("private-device-id".into(), 71));
        p.microphone = Some("private-microphone-id".into());
        p.games = true;
        p.focus_audio = true;
        let before = p.clone();
        let code = Shared::from_mode(&p).code();
        assert_eq!(code.len(), 7);
        assert!(!code.contains("private"));
        let parsed = Shared::parse(&code).unwrap();
        assert_eq!(p, before);
        let mut target = Mode { app: Some("local-app".into()), output: Some(("local-output".into(), 32)), microphone: Some("local-mic".into()), ..Mode::default() };
        parsed.apply(&mut target, 1);
        assert_eq!(target.app.as_deref(), Some("local-app"));
        assert_eq!(target.output, Some(("local-output".into(), 32)));
        assert_eq!(target.microphone.as_deref(), Some("local-mic"));
        assert!(target.games && target.focus_audio && target.calm);
    }
    #[test]
    fn shared_code_rejects_extra_data_and_ignores_game_trigger_outside_game() {
        for bad in ["OPM1-FF", "OPM1-01 C:\\secret", "OPM1-0", "OPM2-01", "OPM1-🗝"] {
            assert!(Shared::parse(bad).is_none());
        }
        let mut work = Mode::default();
        Shared::parse("OPM1-20").unwrap().apply(&mut work, 0);
        assert!(!work.games);
        assert!(profile(&Profiles::new(), 3).privacy);
    }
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
        use crate::extras::Extra;
        use crate::views::sensitive;
        for w in [
            What::Home,
            What::Calendar,
            What::Clips,
            What::Shot,
            What::Code,
            What::Note,
            What::Player,
            What::Windows("Test".into()),
            What::Extra(Extra::Convert),
            What::Extra(Extra::Scenes),
            What::Extra(Extra::Downloads),
            What::Menu(Menu::File("test".into())),
            What::Menu(Menu::SmartDrop(3)),
            What::Menu(Menu::Workspaces),
            What::Menu(Menu::Workspace(0)),
            What::Menu(Menu::WorkspaceConfirm(0, true)),
            What::Menu(Menu::ModeApps(0)),
            What::Menu(Menu::ModeAudio(0)),
            What::Menu(Menu::SmartDock(Some("private".into()))),
            What::Menu(Menu::ModeVolume(0, "private.exe".into())),
        ] {
            assert!(sensitive(&w));
        }
        assert!(!sensitive(&What::Menu(Menu::Privacy)));
        assert!(!sensitive(&What::Menu(Menu::Modes)));
        let mut st = crate::ui::tests::state();
        st.extras.modes.private = true;
        let controls = rows(&st, &Menu::Mode(0));
        assert!(controls.iter().any(|(_, _, a)| matches!(a, Act::Extra(Do::Mode(Step::Privacy(0))))));
        assert!(!controls.iter().any(|(_, _, a)| matches!(a, Act::Open(What::Menu(Menu::ModeApps(_) | Menu::ModeAudio(_) | Menu::Workspace(_))))));
    }
    #[test]
    fn audio_session_volume_picker_does_not_change_live_sound_or_share_paths() {
        let mut st = crate::ui::tests::state();
        let exe = r"C:\private\player.exe".to_owned();
        st.sound.sessions.push(smooth_platform::audio::Session { exe: exe.clone(), volume: 0.37, muted: true, playing: true });
        let mut saved = profile(&st.extras.kept.modes, 0);
        let original = Shared::from_mode(&saved).code();
        saved.application_volumes.insert(exe.clone(), 42);
        saved.communication_output = Some("private-output".into());
        saved.communication_microphone = Some("private-mic".into());
        assert_eq!(Shared::from_mode(&saved).code(), original);
        st.extras.kept.modes.insert(0, saved);
        let menu = Menu::ModeVolume(0, exe.clone());
        let options = rows(&st, &menu);
        for choice in [None, Some(0), Some(37), Some(55), Some(100)] {
            assert!(options.iter().any(|(_, _, a)| matches!(a, Act::Extra(Do::Mode(Step::ApplicationVolume(0, id, v))) if id == &exe && *v == choice)));
        }
        assert!(options.iter().all(|(_, label, _)| !label.contains("private")));
        assert!(st.sound.sessions.last().unwrap().muted);
        st.extras.modes.private = true;
        assert!(rows(&st, &menu).is_empty() && rows(&st, &Menu::ModeAudio(0)).is_empty());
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
