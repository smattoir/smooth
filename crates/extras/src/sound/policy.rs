//! Per-application audio output routing via Windows 10/11 `Windows.Media.Internal.AudioPolicyConfig`.
//! Same native mechanism as Windows 11 Sound Mixer and Monolithe (`policy.rs`), without any driver or injection.
use smooth_platform::util::process_path;
use std::collections::HashMap;
use std::ffi::c_void;
use windows::core::{IInspectable, Interface, GUID, HRESULT, HSTRING};
use windows::Win32::Foundation::{CloseHandle, ERROR_NOT_FOUND};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows::Win32::System::WinRT::RoGetActivationFactory;

// Windows 10 21H2+ / Windows 11 IAudioPolicyConfigFactory
const IID_21H2: GUID = GUID::from_u128(0xab3d4648_e242_459f_b02f_541c70306324);
// Windows 10 1809..21H1 fallback
const IID_1809: GUID = GUID::from_u128(0x2a59116d_6c4f_45e0_a74f_707e3fef9258);
const DEVINTERFACE_AUDIO_RENDER: &str = "{e6327cad-dcec-4949-ae8a-991e976a79d2}";

#[repr(C)]
struct Vtbl21H2 {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    _inspectable: [usize; 3],
    _pad: [usize; 19],
    set_persisted_default_audio_endpoint: unsafe extern "system" fn(*mut c_void, u32, u32, u32, *mut c_void) -> HRESULT,
    get_persisted_default_audio_endpoint: unsafe extern "system" fn(*mut c_void, u32, u32, u32, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
struct Vtbl1809 {
    query_interface: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    _inspectable: [usize; 3],
    _pad: [usize; 18],
    set_persisted_default_audio_endpoint: unsafe extern "system" fn(*mut c_void, u32, u32, u32, *mut c_void) -> HRESULT,
}

pub fn format_winrt_render_id(device_id: &str) -> String {
    if device_id.is_empty() || device_id.starts_with(r"\\?\SWD#MMDEVAPI#") {
        return device_id.to_string();
    }
    format!(r"\\?\SWD#MMDEVAPI#{device_id}#{DEVINTERFACE_AUDIO_RENDER}")
}

pub fn extract_mmdevapi_id(winrt_id: &str) -> Option<String> {
    if winrt_id.is_empty() {
        return None;
    }
    if winrt_id.starts_with('{') {
        return Some(winrt_id.to_string());
    }
    winrt_id.split("MMDEVAPI#").nth(1)?.split('#').next().filter(|s| !s.is_empty()).map(str::to_string)
}

fn factory() -> windows::core::Result<IInspectable> {
    let class = HSTRING::from("Windows.Media.Internal.AudioPolicyConfig");
    unsafe { RoGetActivationFactory(&class) }
}

/// Read the persisted playback device ID for a process, if explicitly routed.
pub fn get_pid_output(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let insp = factory().ok()?;
        let raw = insp.as_raw();
        let unk = *(raw as *const *const Vtbl21H2);
        let mut ptr: *mut c_void = std::ptr::null_mut();
        if ((*unk).query_interface)(raw, &IID_21H2, &mut ptr).is_err() || ptr.is_null() {
            return None;
        }
        let vtbl = *(ptr as *const *const Vtbl21H2);
        let mut out_hstr: *mut c_void = std::ptr::null_mut();
        let hr = ((*vtbl).get_persisted_default_audio_endpoint)(ptr, pid, 0, 0, &mut out_hstr);
        ((*vtbl).release)(ptr);
        if hr == ERROR_NOT_FOUND.to_hresult() || hr.is_err() || out_hstr.is_null() {
            return None;
        }
        let hs: HSTRING = std::mem::transmute(out_hstr);
        let s = hs.to_string_lossy();
        drop(hs);
        extract_mmdevapi_id(&s)
    }
}

/// Route a single process to `device_id` (empty string resets to Windows default).
pub fn set_pid_output(pid: u32, device_id: &str) -> bool {
    if pid == 0 {
        return false;
    }
    unsafe {
        let Ok(insp) = factory() else { return false };
        let h_dev = HSTRING::from(format_winrt_render_id(device_id));
        let raw_hstr: *mut c_void = std::mem::transmute_copy(&h_dev);
        let raw = insp.as_raw();
        let unk = *(raw as *const *const Vtbl21H2);
        let mut ptr: *mut c_void = std::ptr::null_mut();
        if ((*unk).query_interface)(raw, &IID_21H2, &mut ptr).is_ok() && !ptr.is_null() {
            let vtbl = *(ptr as *const *const Vtbl21H2);
            let mut ok = false;
            for role in 0u32..3 {
                if ((*vtbl).set_persisted_default_audio_endpoint)(ptr, pid, 0, role, raw_hstr).is_ok() {
                    ok = true;
                }
            }
            ((*vtbl).release)(ptr);
            drop(h_dev);
            return ok;
        }
        let mut ptr18: *mut c_void = std::ptr::null_mut();
        if ((*unk).query_interface)(raw, &IID_1809, &mut ptr18).is_ok() && !ptr18.is_null() {
            let vtbl = *(ptr18 as *const *const Vtbl1809);
            let mut ok = false;
            for role in 0u32..3 {
                if ((*vtbl).set_persisted_default_audio_endpoint)(ptr18, pid, 0, role, raw_hstr).is_ok() {
                    ok = true;
                }
            }
            ((*vtbl).release)(ptr18);
            drop(h_dev);
            return ok;
        }
        drop(h_dev);
        false
    }
}

/// Active PIDs belonging to each executable path (case-folded).
fn pids_by_exe() -> HashMap<String, Vec<u32>> {
    let mut map: HashMap<String, Vec<u32>> = HashMap::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return map };
        let mut pe = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        if Process32FirstW(snap, &mut pe).is_ok() {
            loop {
                let pid = pe.th32ProcessID;
                if pid != 0 {
                    if let Some(p) = process_path(pid) {
                        map.entry(p.to_ascii_lowercase()).or_default().push(pid);
                    }
                }
                if Process32NextW(snap, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    map
}

/// Route all running processes of `exe` to `device_id` (`""` resets to Windows default).
pub fn route_exe(exe: &str, device_id: &str) -> bool {
    if exe.is_empty() {
        return false;
    }
    let key = exe.to_ascii_lowercase();
    let pids = pids_by_exe().remove(&key).unwrap_or_default();
    let mut ok = false;
    for pid in pids {
        ok |= set_pid_output(pid, device_id);
    }
    ok
}

/// Read persisted output device IDs for a set of executable paths.
pub fn routes_for(exes: &[String]) -> HashMap<String, String> {
    let mut out = HashMap::new();
    if exes.is_empty() {
        return out;
    }
    let by_exe = pids_by_exe();
    for exe in exes {
        if exe.is_empty() {
            continue;
        }
        let key = exe.to_ascii_lowercase();
        if let Some(pids) = by_exe.get(&key) {
            if let Some(dev) = pids.iter().find_map(|p| get_pid_output(*p)) {
                out.insert(key, dev);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winrt_render_id_round_trips() {
        let id = "{0.0.0.00000000}.{12345678-1234-1234-1234-123456789abc}";
        let winrt = format_winrt_render_id(id);
        assert!(winrt.starts_with(r"\\?\SWD#MMDEVAPI#"));
        assert_eq!(extract_mmdevapi_id(&winrt).as_deref(), Some(id));
        assert_eq!(format_winrt_render_id(""), "");
        assert_eq!(extract_mmdevapi_id(""), None);
    }
}
