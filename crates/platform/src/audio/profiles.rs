use super::*;
use std::collections::HashMap;

fn communication(exe: &str) -> bool {
    matches!(exe.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase().as_str(), "teams.exe" | "ms-teams.exe" | "discord.exe" | "zoom.exe" | "skype.exe")
}
pub fn call_active(recorders: &[String]) -> bool {
    recorders.iter().any(|exe| communication(exe))
}

pub(super) fn endpoint(e: &IMMDeviceEnumerator, flow: EDataFlow, role: ERole) -> Result<Device> {
    unsafe {
        let d = e.GetDefaultAudioEndpoint(flow, role)?;
        let key = PROPERTYKEY { fmtid: DEVPKEY_Device_FriendlyName.fmtid, pid: DEVPKEY_Device_FriendlyName.pid };
        Ok(Device { id: take(d.GetId()?), name: d.OpenPropertyStore(STGM_READ)?.GetValue(&key)?.to_string(), headphones: false })
    }
}

fn current(e: &IMMDeviceEnumerator, flow: EDataFlow, role: ERole) -> Result<String> {
    unsafe { Ok(take(e.GetDefaultAudioEndpoint(flow, role)?.GetId()?)) }
}
fn select(id: &str, role: ERole) -> Result<()> {
    unsafe {
        let policy: IPolicyConfig = CoCreateInstance(&POLICY, None, CLSCTX_ALL)?;
        let id = HSTRING::from(id);
        policy.SetDefaultEndpoint(PCWSTR(id.as_ptr()), role).ok()
    }
}

// Only undo a setting that still has the value written by this mode.
struct Change<T> {
    before: T,
    written: T,
}
impl<T: PartialEq> Change<T> {
    fn undo(&self, now: &T) -> Option<&T> {
        (now == &self.written).then_some(&self.before)
    }
}
fn set_once<T>(saved: &mut HashMap<String, (T, Change<f32>)>, id: String, session: T, level: Option<u8>, read: impl Fn(&T) -> Option<f32>, write: impl Fn(&T, f32) -> bool) {
    if saved.contains_key(&id) {
        return;
    }
    let Some(before) = read(&session) else { return };
    let target = level.map_or(before * 0.3, |pct| f32::from(pct.min(100)) / 100.);
    if write(&session, target) {
        let written = read(&session).unwrap_or(target);
        saved.insert(id, (session, Change { before, written }));
    }
}

#[derive(Default)]
struct Route(Option<Change<String>>);
impl Route {
    fn switch(&mut self, e: &IMMDeviceEnumerator, flow: EDataFlow, role: ERole, want: Option<&str>) {
        let Ok(now) = current(e, flow, role) else { return };
        let base = self.0.take().and_then(|c| c.undo(&now).cloned()).unwrap_or_else(|| now.clone());
        let target = want.unwrap_or(&base);
        if now == target || select(target, role).is_ok() {
            if target != base {
                self.0 = Some(Change { before: base.clone(), written: target.to_owned() });
            }
        } else if now != base {
            let _ = select(&base, role);
        }
    }
}

#[derive(Default)]
pub(super) struct Overrides {
    output: Route,
    input: Route,
    communication_output: Route,
    communication_input: Route,
    level: Option<(IAudioEndpointVolume, Change<f32>)>,
    saved: Profile,
    pub focus: bool,
    lowered: HashMap<String, (ISimpleAudioVolume, Change<f32>)>,
    applications: HashMap<String, (ISimpleAudioVolume, Change<f32>)>,
}
impl Overrides {
    pub fn needs_refresh(&self) -> bool {
        self.focus || !self.saved.application_volumes.is_empty()
    }
    pub fn apply(&mut self, e: &IMMDeviceEnumerator, want: &Profile) {
        if self.saved == *want {
            return;
        }
        if self.saved.application_volumes != want.application_volumes {
            self.restore_focus();
            self.restore_applications();
        }
        if self.saved.microphone != want.microphone {
            let available = want.microphone.as_deref().filter(|id| microphones(e).is_ok_and(|list| list.iter().any(|d| d.0 == *id)));
            self.input.switch(e, eCapture, eMultimedia, available);
        }
        if self.saved.communication_microphone != want.communication_microphone {
            let available = want.communication_microphone.as_deref().filter(|id| microphones(e).is_ok_and(|list| list.iter().any(|d| d.0 == *id)));
            self.communication_input.switch(e, eCapture, eCommunications, available);
        }
        if self.saved.communication_output != want.communication_output {
            let available = want.communication_output.as_deref().filter(|id| devices(e).is_ok_and(|list| list.iter().any(|d| d.id == *id)));
            self.communication_output.switch(e, eRender, eCommunications, available);
        }
        let output_changed = self.saved.output != want.output;
        self.saved = want.clone();
        if !output_changed {
            return;
        }
        unsafe {
            if let Some((v, c)) = self.level.take() {
                if let Some(old) = v.GetMasterVolumeLevelScalar().ok().and_then(|x| c.undo(&x)) {
                    let _ = v.SetMasterVolumeLevelScalar(*old, std::ptr::null());
                }
            }
            let target = want.output.as_ref().filter(|(id, _)| devices(e).is_ok_and(|list| list.iter().any(|d| d.id == *id)));
            self.output.switch(e, eRender, eMultimedia, target.map(|p| p.0.as_str()));
            let Some((id, pct)) = target else { return };
            let Ok(d) = e.GetDefaultAudioEndpoint(eRender, eMultimedia) else { return };
            if d.GetId().map(take).as_ref().ok() != Some(id) {
                return;
            }
            let Ok(v) = d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) else { return };
            let Ok(before) = v.GetMasterVolumeLevelScalar() else { return };
            if v.SetMasterVolumeLevelScalar(f32::from((*pct).min(100)) / 100., std::ptr::null()).is_ok() {
                if let Ok(written) = v.GetMasterVolumeLevelScalar() {
                    self.level = Some((v, Change { before, written }));
                }
            }
        }
    }
    fn restore_focus(&mut self) {
        unsafe {
            for (_, (v, c)) in self.lowered.drain() {
                if let Some(old) = v.GetMasterVolume().ok().and_then(|x| c.undo(&x)) {
                    let _ = v.SetMasterVolume(*old, std::ptr::null());
                }
            }
        }
    }
    fn restore_applications(&mut self) {
        unsafe {
            for (_, (v, c)) in self.applications.drain() {
                if let Some(old) = v.GetMasterVolume().ok().and_then(|x| c.undo(&x)) {
                    let _ = v.SetMasterVolume(*old, std::ptr::null());
                }
            }
        }
    }
    pub fn mix(&mut self, sessions: &[Control]) {
        unsafe {
            if !self.focus {
                self.restore_focus();
            }
            if self.saved.application_volumes.is_empty() && !self.focus {
                return;
            }
            for (ctrl, v, exe) in sessions {
                if exe.is_empty() || ctrl.GetState() != Ok(AudioSessionStateActive) {
                    continue;
                }
                let level = self.saved.application_volumes.iter().find(|(path, _)| path.eq_ignore_ascii_case(exe));
                let lower = self.focus && !communication(exe);
                if level.is_none() && !lower {
                    continue;
                }
                let Ok(id) = ctrl.GetSessionInstanceIdentifier().map(take) else { continue };
                if let Some((_, level)) = level {
                    set_once(&mut self.applications, id.clone(), v.clone(), Some(*level), |v| v.GetMasterVolume().ok(), |v, x| v.SetMasterVolume(x, std::ptr::null()).is_ok());
                }
                if lower {
                    set_once(&mut self.lowered, id, v.clone(), None, |v| v.GetMasterVolume().ok(), |v, x| v.SetMasterVolume(x, std::ptr::null()).is_ok());
                }
            }
            // Keep handles until the call ends, even when enumeration fails transiently.
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn focus_requires_a_known_recorder() {
        assert!(!call_active(&[]));
        assert!(!call_active(&["recorder.exe".into(), "notdiscord.exe".into()]));
        assert!(call_active(&[r"C:\Apps\MS-Teams.EXE".into(), "recorder.exe".into()]));
    }
    #[test]
    fn repeated_refresh_and_manual_changes_during_a_call() {
        use std::cell::Cell;
        let music = Cell::new(0.8_f32);
        let game = Cell::new(0.6_f32);
        let mut saved = HashMap::new();
        for _ in 0..3 {
            for (id, value) in [("music", &music), ("game", &game)] {
                set_once(
                    &mut saved,
                    id.into(),
                    value,
                    None,
                    |v| Some(v.get()),
                    |v, x| {
                        v.set(x);
                        true
                    },
                );
            }
        }
        assert!((music.get() - 0.24).abs() < 0.0001);
        game.set(0.5);
        for (_, (v, c)) in saved {
            if let Some(old) = c.undo(&v.get()) {
                v.set(*old);
            }
        }
        assert_eq!((music.get(), game.get()), (0.8, 0.5));
    }
    #[test]
    fn profile_then_focus_restore_in_reverse_and_respect_manual_changes() {
        use std::cell::Cell;
        for manual in [None, Some(0.61)] {
            let volume = Cell::new(0.82);
            let read = |s: &&Cell<f32>| Some(s.get());
            let write = |s: &&Cell<f32>, x| {
                s.set(x);
                true
            };
            let mut profile = HashMap::new();
            let mut call = HashMap::new();
            for _ in 0..3 {
                set_once(&mut profile, "a".into(), &volume, Some(40), read, write);
                set_once(&mut call, "a".into(), &volume, None, read, write);
            }
            assert!((volume.get() - 0.12).abs() < 0.0001);
            if let Some(level) = manual {
                volume.set(level);
                set_once(&mut profile, "a".into(), &volume, Some(40), read, write);
            }
            for (_, change) in [call.remove("a").unwrap(), profile.remove("a").unwrap()] {
                if let Some(old) = change.undo(&volume.get()) {
                    volume.set(*old);
                }
            }
            assert_eq!(volume.get(), manual.unwrap_or(0.82));
        }
    }
    #[test]
    fn respect_manual_volume_and_device_changes() {
        let level = Change { before: 0.8, written: 0.24 };
        assert_eq!(level.undo(&0.24), Some(&0.8));
        assert_eq!(level.undo(&0.5), None);
        let route = Change { before: "speakers", written: "headphones" };
        assert_eq!(route.undo(&"headphones"), Some(&"speakers"));
        assert_eq!(route.undo(&"usb"), None);
    }
}

#[cfg(all(test, windows))]
#[path = "profiles_windows_live_tests.rs"]
mod windows_live_tests;
