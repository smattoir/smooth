//! The sound of programs on every output, not only on the one Windows uses by default: many people send their browser or
//! their music somewhere else.
use crate::audio::{controls, devices_of, Control};
use crate::util::{ancestry, process_path, take};
use std::cell::RefCell;
use std::collections::HashMap;
use windows::Win32::Media::Audio::*;

/// Everything that plays or could play. What is on the default output `first` comes first.
pub fn everywhere(e: &IMMDeviceEnumerator, first: &IMMDevice) -> Vec<Control> {
    let id = |d: &IMMDevice| unsafe { d.GetId() }.map(take).unwrap_or_default();
    let own = id(first);
    let mut all = controls(first).unwrap_or_default();
    for d in devices_of(e).unwrap_or_default().iter().filter(|d| id(d) != own) {
        // The sounds of Windows itself have an entry on each of them, but are heard on the default one.
        all.extend(controls(d).unwrap_or_default().into_iter().filter(|c| !c.2.is_empty()));
    }
    all
}

/// The folder of an app from the store. All its programs are in it.
fn package(exe: &str) -> Option<String> {
    let exe = exe.to_ascii_lowercase();
    let rest = &exe[exe.find("\\windowsapps\\")? + 13..];
    rest.split_once('\\').map(|p| p.0.to_string())
}
/// Whether two programs are parts of one app from the store, as with Apple Music, whose sound comes from another than its window.
pub fn same_app(a: &str, b: &str) -> bool {
    package(a).is_some_and(|p| package(b) == Some(p))
}
/// Web pages in the windows of other programs are shown, and heard, by this one.
fn is_web(exe: &str) -> bool {
    exe.rsplit('\\').next().is_some_and(|n| n.eq_ignore_ascii_case("msedgewebview2.exe"))
}
/// The programs a session of that plays for.
pub fn hosts(c: &Control) -> Vec<String> {
    thread_local!(static KNOWN: RefCell<HashMap<u32, Vec<String>>> = Default::default());
    let pid = unsafe { c.0.GetProcessId() }.unwrap_or(0);
    if !is_web(&c.2) || pid == 0 {
        return vec![];
    }
    KNOWN.with_borrow_mut(|k| {
        // Numbers of processes are used again some day.
        if k.len() > 64 {
            k.clear();
        }
        k.entry(pid).or_insert_with(|| ancestry(pid).into_iter().filter_map(process_path).filter(|p| !is_web(p)).collect()).clone()
    })
}
fn plays_for(c: &Control, exe: &str) -> bool {
    same_app(&c.2, exe) || hosts(c).iter().any(|h| h.eq_ignore_ascii_case(exe))
}

/// Which sessions belong to a window of the process `pid`. Browsers have all their windows and all their sound in processes of
/// their own, so if none is only for this one it is all of them.
fn meant(sessions: &[Vec<u32>], pid: Option<u32>) -> Vec<usize> {
    let own: Vec<usize> = pid.map_or(vec![], |pid| (0..sessions.len()).filter(|i| sessions[*i].contains(&pid)).collect());
    if own.is_empty() {
        (0..sessions.len()).collect()
    } else {
        own
    }
}

/// Change the volume of a program by hundredths, or only that of the window of `pid` where it has a sound of its own. Returns
/// how loud it is now, `None` if it makes no sound.
pub fn step(e: &IMMDeviceEnumerator, first: &IMMDevice, exe: &str, pid: Option<u32>, n: i32) -> Option<f32> {
    step_sessions(&everywhere(e, first), exe, pid, n)
}

pub(crate) fn step_sessions(controls: &[Control], exe: &str, pid: Option<u32>, n: i32) -> Option<f32> {
    let mut all: Vec<_> = controls.iter().filter(|c| c.2.eq_ignore_ascii_case(exe)).collect();
    if all.is_empty() {
        all = controls.iter().filter(|c| plays_for(c, exe)).collect();
    }
    let lines: Vec<Vec<u32>> = match pid {
        Some(_) if all.len() > 1 => all.iter().map(|c| unsafe { c.0.GetProcessId() }.map(ancestry).unwrap_or_default()).collect(),
        _ => vec![vec![]; all.len()],
    };
    let mut now: Option<(bool, f32)> = None;
    for (c, v, _) in meant(&lines, pid).into_iter().map(|i| &all[i]) {
        unsafe {
            let x = (((v.GetMasterVolume().unwrap_or(1.0) * 100.0).round() + n as f32) / 100.0).clamp(0.0, 1.0);
            let _ = v.SetMasterVolume(x, std::ptr::null());
            let _ = v.SetMute(x <= 0.001, std::ptr::null());
            let playing = c.GetState().is_ok_and(|s| s == AudioSessionStateActive);
            if now.is_none_or(|n| playing && !n.0) {
                now = Some((playing, x));
            }
        }
    }
    now.map(|n| n.1)
}

#[cfg(test)]
mod tests {
    use super::{meant, same_app};

    #[test]
    fn the_helpers_of_an_app_from_the_store_are_known() {
        let apps = r"C:\Program Files\WindowsApps\";
        let music = format!(r"{apps}AppleInc.AppleMusicWin_1.1_x64__nzyj\AppleMusic.exe");
        assert!(same_app(&music, &format!(r"{apps}AppleInc.AppleMusicWin_1.1_x64__nzyj\AMPLibraryAgent.exe").to_uppercase()));
        assert!(!same_app(&music, &format!(r"{apps}Other_1.0_x64__abc\Other.exe")));
        assert!(!same_app(r"C:\a\one.exe", r"C:\a\two.exe"));
    }

    #[test]
    fn a_window_only_changes_its_own_sound_where_it_has_one() {
        // Two players, each a process of its own.
        let players = [vec![10], vec![20]];
        assert_eq!(meant(&players, Some(20)), [1]);
        assert_eq!(meant(&players, None), [0, 1]);
        // Two browsers with their own profile folders; the sound is in a helper.
        assert_eq!(meant(&[vec![11, 10], vec![21, 20]], Some(10)), [0]);
        // Nothing says whose it is.
        assert_eq!(meant(&[vec![], vec![]], Some(10)), [0, 1]);
        assert!(meant(&[], Some(10)).is_empty());
    }
}
