//! Live per-application WASAPI peak VU-meters (`IAudioMeterInformation`), polled only while a mixer panel is visible.
use smooth_platform::util::process_path;
use std::collections::HashMap;
use windows::core::Interface;
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};

/// Snapshot of peak levels (0.0..=1.0) per lowercased executable path across all active render endpoints.
pub fn snapshot() -> HashMap<String, f32> {
    let mut peaks: HashMap<String, f32> = HashMap::new();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = (|| -> windows::core::Result<()> {
            let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let list = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for i in 0..list.GetCount()? {
                let Ok(dev) = list.Item(i) else { continue };
                let Ok(mgr) = dev.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else { continue };
                let Ok(en) = mgr.GetSessionEnumerator() else { continue };
                for s in 0..en.GetCount().unwrap_or(0) {
                    let Ok(ctrl) = en.GetSession(s) else { continue };
                    let Ok(c2) = ctrl.cast::<IAudioSessionControl2>() else { continue };
                    if c2.GetState().ok() != Some(AudioSessionStateActive) {
                        continue;
                    }
                    let key = if c2.IsSystemSoundsSession().0 == 0 {
                        String::new()
                    } else {
                        match c2.GetProcessId().ok().and_then(process_path) {
                            Some(p) => p.to_ascii_lowercase(),
                            None => continue,
                        }
                    };
                    if let Ok(meter) = c2.cast::<IAudioMeterInformation>() {
                        if let Ok(v) = meter.GetPeakValue() {
                            let v = v.clamp(0.0, 1.0);
                            peaks.entry(key).and_modify(|cur| *cur = cur.max(v)).or_insert(v);
                        }
                    }
                }
            }
            Ok(())
        })();
        CoUninitialize();
    }
    peaks
}
