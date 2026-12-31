use super::*;
use std::collections::HashMap;

fn communication(exe: &str) -> bool {
    matches!(exe.rsplit(['\\', '/']).next().unwrap_or("").to_ascii_lowercase().as_str(), "teams.exe" | "ms-teams.exe" | "discord.exe" | "zoom.exe" | "skype.exe")
}
pub fn call_active(recorders: &[String]) -> bool {
    recorders.iter().any(|exe| communication(exe))
}

pub(super) fn microphone(e: &IMMDeviceEnumerator) -> Result<Device> {
    unsafe {
        let d = e.GetDefaultAudioEndpoint(eCapture, eMultimedia)?;
        let key = PROPERTYKEY { fmtid: DEVPKEY_Device_FriendlyName.fmtid, pid: DEVPKEY_Device_FriendlyName.pid };
        Ok(Device { id: take(d.GetId()?), name: d.OpenPropertyStore(STGM_READ)?.GetValue(&key)?.to_string(), headphones: false })
    }
}

fn current(e: &IMMDeviceEnumerator, flow: EDataFlow) -> Result<String> {
    unsafe { Ok(take(e.GetDefaultAudioEndpoint(flow, eMultimedia)?.GetId()?)) }
}
fn select(id: &str) -> Result<()> {
    unsafe {
        let policy: IPolicyConfig = CoCreateInstance(&POLICY, None, CLSCTX_ALL)?;
        let id = HSTRING::from(id);
        policy.SetDefaultEndpoint(PCWSTR(id.as_ptr()), eMultimedia).ok()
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
fn lower<T>(saved: &mut HashMap<String, (T, Change<f32>)>, id: String, session: T, read: impl Fn(&T) -> Option<f32>, write: impl Fn(&T, f32) -> bool) {
    if saved.contains_key(&id) {
        return;
    }
    let Some(before) = read(&session) else { return };
    let target = before * 0.3;
    if write(&session, target) {
        let written = read(&session).unwrap_or(target);
        saved.insert(id, (session, Change { before, written }));
    }
}

#[derive(Default)]
struct Route(Option<Change<String>>);
impl Route {
    fn switch(&mut self, e: &IMMDeviceEnumerator, flow: EDataFlow, want: Option<&str>) {
        let Ok(now) = current(e, flow) else { return };
        let base = self.0.take().and_then(|c| c.undo(&now).cloned()).unwrap_or_else(|| now.clone());
        let target = want.unwrap_or(&base);
        if now == target || select(target).is_ok() {
            if target != base {
                self.0 = Some(Change { before: base.clone(), written: target.to_owned() });
            }
        } else if now != base {
            let _ = select(&base);
        }
    }
}

#[derive(Default)]
pub(super) struct Overrides {
    output: Route,
    input: Route,
    level: Option<(IAudioEndpointVolume, Change<f32>)>,
    saved: Option<(String, u8)>,
    mic: Option<String>,
    pub focus: bool,
    lowered: HashMap<String, (ISimpleAudioVolume, Change<f32>)>,
}
impl Overrides {
    pub fn apply(&mut self, e: &IMMDeviceEnumerator, output: Option<&(String, u8)>, mic: Option<&str>) {
        if self.mic.as_deref() != mic {
            let available = mic.filter(|id| microphones(e).is_ok_and(|list| list.iter().any(|d| d.0 == *id)));
            self.input.switch(e, eCapture, available);
            self.mic = mic.map(str::to_owned);
        }
        if self.saved.as_ref() == output {
            return;
        }
        self.saved = output.cloned();
        unsafe {
            if let Some((v, c)) = self.level.take() {
                if let Some(old) = v.GetMasterVolumeLevelScalar().ok().and_then(|x| c.undo(&x)) {
                    let _ = v.SetMasterVolumeLevelScalar(*old, std::ptr::null());
                }
            }
            let target = output.filter(|(id, _)| devices(e).is_ok_and(|list| list.iter().any(|d| d.id == *id)));
            self.output.switch(e, eRender, target.map(|p| p.0.as_str()));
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
    pub fn mix(&mut self, e: &IMMDeviceEnumerator) {
        unsafe {
            if !self.focus {
                for (_, (v, c)) in self.lowered.drain() {
                    if let Some(old) = v.GetMasterVolume().ok().and_then(|x| c.undo(&x)) {
                        let _ = v.SetMasterVolume(*old, std::ptr::null());
                    }
                }
                return;
            }
            let Ok(list) = devices_of(e) else { return };
            for d in list {
                let Ok(sessions) = controls(&d) else { continue };
                for (ctrl, v, exe) in sessions {
                    if exe.is_empty() || communication(&exe) {
                        continue;
                    }
                    let Ok(id) = ctrl.GetSessionInstanceIdentifier().map(take) else { continue };
                    if ctrl.GetState() == Ok(AudioSessionStateActive) {
                        lower(&mut self.lowered, id, v, |v| v.GetMasterVolume().ok(), |v, x| v.SetMasterVolume(x, std::ptr::null()).is_ok());
                    }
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
                lower(
                    &mut saved,
                    id.into(),
                    value,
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
    fn respect_manual_volume_and_device_changes() {
        let level = Change { before: 0.8, written: 0.24 };
        assert_eq!(level.undo(&0.24), Some(&0.8));
        assert_eq!(level.undo(&0.5), None);
        let route = Change { before: "speakers", written: "headphones" };
        assert_eq!(route.undo(&"headphones"), Some(&"speakers"));
        assert_eq!(route.undo(&"usb"), None);
    }
}
