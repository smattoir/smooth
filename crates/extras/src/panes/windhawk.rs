//! Opt-in bridge to Windhawk's `windows-11-file-explorer-styler` mod (`OS26 Liquid Glass`).
//! Smooth never injects code itself; when the user opts in, this module asks Windows (UAC) to switch Windhawk's
//! Explorer styler to `OS26 Liquid Glass` while disabling Windhawk taskbar/Start/notification mods that would clash
//! with Smooth, and restores everything when turned off.
use super::{explorer, hawk};
use serde::{Deserialize, Serialize};
use smooth_platform::util::{reg_set_text, reg_set_u32};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Services::*;
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

const SERVICE: &str = "Windhawk";
pub(super) const MODS_KEY: &str = r"SOFTWARE\Windhawk\Engine\Mods";
pub(super) const EXPLORER_MOD: &str = "windows-11-file-explorer-styler";
pub const LIQUID_THEME: &str = "OS26 Liquid Glass";

/// Windhawk mods that overlap with Smooth's bar, Start menu or notifications.
const CLASHES: [&str; 6] = [
    "windows-11-taskbar-styler",
    "windows-11-start-menu-styler",
    "windows-11-notification-center-styler",
    "taskbar-dock-animation",
    "taskbar-notification-icon-spacing",
    "taskbar-auto-hide-when-maximized",
];

/// What we read from Windows about Windhawk, without needing elevation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub installed: bool,
    /// What is missing can be put there by us.
    pub can_add: bool,
    pub has_mod: bool,
    pub running: bool,
    pub theme: String,
    pub mod_enabled: bool,
}
impl Status {
    pub fn ready(&self) -> bool {
        self.installed && self.has_mod
    }
    pub fn active(&self) -> bool {
        self.ready() && self.running && self.mod_enabled && self.theme == LIQUID_THEME
    }
}

/// What Windhawk had before Smooth switched it to `OS26 Liquid Glass`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Before {
    pub was_running: bool,
    pub mod_disabled: u32,
    pub prev_theme: String,
    pub prev_effect: String,
    /// Clashing mods that were enabled before and that Smooth disabled.
    pub disabled_others: Vec<String>,
}

/// Result sent back from the background worker thread.
#[derive(Clone, Debug)]
pub enum Done {
    Status(Status),
    Enabled(std::result::Result<Before, String>, Status),
    Disabled(std::result::Result<(), String>, Status),
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn reg_string(path: &str, name: &str) -> Option<String> {
    unsafe {
        let mut h = HKEY::default();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(wide(path).as_ptr()), Some(0), KEY_READ, &mut h).is_err() {
            return None;
        }
        let mut len = 0u32;
        let wname = wide(name);
        let ok = RegQueryValueExW(h, PCWSTR(wname.as_ptr()), None, None, None, Some(&mut len)).is_ok() && len >= 2;
        let out = if ok {
            let mut buf = vec![0u16; (len as usize / 2) + 1];
            let mut bytes = (buf.len() * 2) as u32;
            if RegQueryValueExW(h, PCWSTR(wname.as_ptr()), None, None, Some(buf.as_mut_ptr() as *mut u8), Some(&mut bytes)).is_ok() {
                let n = (bytes as usize / 2).min(buf.len());
                let end = buf[..n].iter().position(|c| *c == 0).unwrap_or(n);
                Some(String::from_utf16_lossy(&buf[..end]))
            } else {
                None
            }
        } else {
            None
        };
        let _ = RegCloseKey(h);
        out
    }
}
fn reg_dword(path: &str, name: &str) -> Option<u32> {
    unsafe {
        let mut h = HKEY::default();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(wide(path).as_ptr()), Some(0), KEY_READ, &mut h).is_err() {
            return None;
        }
        let mut val = 0u32;
        let mut len = 4u32;
        let wname = wide(name);
        let ok = RegQueryValueExW(h, PCWSTR(wname.as_ptr()), None, None, Some(&mut val as *mut u32 as *mut u8), Some(&mut len)).is_ok();
        let _ = RegCloseKey(h);
        ok.then_some(val)
    }
}
pub(super) fn key_exists(path: &str) -> bool {
    unsafe {
        let mut h = HKEY::default();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(wide(path).as_ptr()), Some(0), KEY_READ, &mut h).is_ok() {
            let _ = RegCloseKey(h);
            true
        } else {
            false
        }
    }
}
fn service_running() -> bool {
    unsafe {
        let Ok(scm) = OpenSCManagerW(None, None, SC_MANAGER_CONNECT) else { return false };
        let Ok(svc) = OpenServiceW(scm, PCWSTR(wide(SERVICE).as_ptr()), SERVICE_QUERY_STATUS) else {
            let _ = CloseServiceHandle(scm);
            return false;
        };
        let mut st = SERVICE_STATUS::default();
        let on = QueryServiceStatus(svc, &mut st).is_ok() && matches!(st.dwCurrentState, SERVICE_RUNNING | SERVICE_START_PENDING);
        let _ = CloseServiceHandle(svc);
        let _ = CloseServiceHandle(scm);
        on
    }
}

/// Inspect Windhawk state on this PC (fast, read-only, no admin rights required).
pub fn probe() -> Status {
    // Its key in the registry stays when it is removed.
    let installed = program().is_some();
    let mod_key = format!(r"{MODS_KEY}\{EXPLORER_MOD}");
    let has_mod = key_exists(&mod_key);
    let mod_enabled = has_mod && reg_dword(&mod_key, "Disabled").unwrap_or(1) == 0;
    let theme = reg_string(&format!(r"{mod_key}\Settings"), "theme").unwrap_or_default();
    Status { installed, can_add: hawk::possible(), has_mod, running: installed && service_running(), theme, mod_enabled }
}

/// Snapshot current Windhawk state before modifying anything.
pub fn snapshot() -> Before {
    let mod_key = format!(r"{MODS_KEY}\{EXPLORER_MOD}");
    let settings = format!(r"{mod_key}\Settings");
    let disabled_others = CLASHES
        .iter()
        .filter(|m| {
            let k = format!(r"{MODS_KEY}\{m}");
            key_exists(&k) && reg_dword(&k, "Disabled").unwrap_or(1) == 0
        })
        .map(|m| (*m).to_string())
        .collect();
    Before {
        was_running: service_running(),
        mod_disabled: reg_dword(&mod_key, "Disabled").unwrap_or(!key_exists(&mod_key) as u32),
        prev_theme: reg_string(&settings, "theme").unwrap_or_default(),
        prev_effect: reg_string(&settings, "backgroundTranslucentEffect").unwrap_or_default(),
        disabled_others,
    }
}

fn unix_now() -> u32 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_secs() as u32)
}

/// One thing the helper with administrator rights does.
#[derive(Clone, Debug, PartialEq)]
enum Job {
    /// End Explorer, which Windows then starts again. See `explorer`.
    Fresh,
    /// Ask Windhawk to leave the programs it is in, and wait until it has.
    Leave,
    Stop,
    Start,
    /// Below the key of the mods. Only written where `made` says so or the key is there.
    Text {
        key: String,
        name: &'static str,
        value: String,
        make: bool,
    },
    Number {
        key: String,
        name: &'static str,
        value: u32,
    },
}
fn number(key: &str, name: &'static str, value: u32) -> Job {
    Job::Number { key: key.into(), name, value }
}
fn on_jobs(before: &Before, now: u32) -> Vec<Job> {
    // Where it is in Explorer already, its mods would have to leave or load again.
    let mut v = if before.was_running { vec![Job::Fresh] } else { vec![] };
    v.extend(before.disabled_others.iter().map(|m| number(m, "Disabled", 1)));
    let settings = format!(r"{EXPLORER_MOD}\Settings");
    v.push(Job::Text { key: settings.clone(), name: "theme", value: LIQUID_THEME.into(), make: true });
    v.push(Job::Text { key: settings, name: "backgroundTranslucentEffect", value: String::new(), make: true });
    v.push(number(EXPLORER_MOD, "SettingsChangeTime", now));
    v.push(number(EXPLORER_MOD, "Disabled", 0));
    v.push(Job::Start);
    v
}
/// Explorer goes first: a mod that leaves it, or loads again, makes every open folder crash. The new one has no folders yet.
fn off_jobs(before: &Before, now: u32) -> Vec<Job> {
    let mut v = if before.was_running { vec![Job::Fresh] } else { vec![Job::Fresh, Job::Leave, Job::Stop] };
    let settings = format!(r"{EXPLORER_MOD}\Settings");
    v.push(Job::Text { key: settings.clone(), name: "theme", value: before.prev_theme.clone(), make: false });
    v.push(Job::Text { key: settings, name: "backgroundTranslucentEffect", value: before.prev_effect.clone(), make: false });
    v.push(number(EXPLORER_MOD, "Disabled", before.mod_disabled));
    if before.was_running {
        v.push(number(EXPLORER_MOD, "SettingsChangeTime", now));
    }
    v.extend(before.disabled_others.iter().map(|m| number(m, "Disabled", 0)));
    v
}
/// The program of the service, which only an administrator can have put there.
pub(super) fn program() -> Option<String> {
    let line = reg_string(r"SYSTEM\CurrentControlSet\Services\Windhawk", "ImagePath")?;
    let exe = match line.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => line.split(".exe").next().map(|s| &line[..(s.len() + 4).min(line.len())])?,
    };
    std::path::Path::new(exe).is_file().then(|| exe.to_string())
}
fn service(start: bool) -> std::result::Result<(), String> {
    let said = |e: Error| e.message();
    unsafe {
        let scm = OpenSCManagerW(None, None, SC_MANAGER_CONNECT).map_err(said)?;
        let svc = OpenServiceW(scm, PCWSTR(wide(SERVICE).as_ptr()), SERVICE_START | SERVICE_STOP | SERVICE_QUERY_STATUS);
        let done = svc.map_err(said).and_then(|svc| {
            let mut st = SERVICE_STATUS::default();
            QueryServiceStatus(svc, &mut st).map_err(said)?;
            let goal = if start { SERVICE_RUNNING } else { SERVICE_STOPPED };
            let mut res = Ok(());
            if st.dwCurrentState != goal {
                res = if start { StartServiceW(svc, None) } else { ControlService(svc, SERVICE_CONTROL_STOP, &mut st) }.map_err(said);
                for _ in 0..50 {
                    if QueryServiceStatus(svc, &mut st).is_err() || st.dwCurrentState == goal {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(200));
                }
                if st.dwCurrentState == goal {
                    res = Ok(());
                }
            }
            let _ = CloseServiceHandle(svc);
            res
        });
        let _ = CloseServiceHandle(scm);
        done
    }
}
fn work(j: Job) -> std::result::Result<(), String> {
    let full = |k: &str| format!(r"{MODS_KEY}\{k}");
    match j {
        Job::Fresh => explorer::end(),
        Job::Leave => {
            if let Some(exe) = program() {
                let _ = std::process::Command::new(exe).args(["-exit", "-wait"]).status();
            }
            Ok(())
        }
        Job::Stop => service(false),
        Job::Start => service(true),
        Job::Text { key, name, value, make } if make || key_exists(&full(&key)) => reg_set_text(HKEY_LOCAL_MACHINE, &full(&key), name, &value).map_err(|e| e.message()),
        Job::Number { key, name, value } if key_exists(&full(&key)) => reg_set_u32(HKEY_LOCAL_MACHINE, &full(&key), name, value).map_err(|e| e.message()),
        _ => Ok(()),
    }
}

/// What the helper is told travels in its command line, which nobody can exchange while Windows asks for permission. It is
/// checked there: it can switch the mods named above and nothing else.
fn pack(how: &str, b: &Before) -> String {
    let json = serde_json::to_string(b).unwrap_or_default();
    format!("--windhawk {how} {}", json.bytes().map(|b| format!("{b:02x}")).collect::<String>())
}
fn unpack(hex: &str) -> Option<Before> {
    let bytes: Option<Vec<u8>> = hex.as_bytes().as_chunks::<2>().0.iter().map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect();
    let mut b: Before = serde_json::from_slice(&bytes?).ok()?;
    b.disabled_others.retain(|m| CLASHES.contains(&m.as_str()));
    b.mod_disabled = b.mod_disabled.min(1);
    let short = |s: &str| s.len() < 200 && !s.chars().any(char::is_control);
    (short(&b.prev_theme) && short(&b.prev_effect)).then_some(b)
}
/// The program was started again as administrator, for this alone. Says how it ends.
pub fn helper(how: &str, hex: &str) -> i32 {
    let Some(b) = unpack(hex) else { return 2 };
    let jobs = match how {
        "on" => on_jobs(&b, unix_now()),
        "add" => match hawk::add() {
            // The setup has started it. It has no mods yet, so it can leave at any time.
            Ok(true) => [Job::Leave, Job::Stop].into_iter().chain(on_jobs(&b, unix_now())).collect(),
            Ok(false) => on_jobs(&b, unix_now()),
            Err(code) => return code,
        },
        "off" => off_jobs(&b, unix_now()),
        _ => return 2,
    };
    jobs.into_iter().try_for_each(work).map_or(1, |()| 0)
}

/// Why it was not even tried.
pub const COPIES: &str = "copies";
/// The files of Windhawk could not be had.
pub const NO_FILE: &str = "no file";
/// With the same folders open afterwards.
fn switch(how: &str, b: &Before) -> std::result::Result<(), String> {
    if explorer::copies() {
        return Err(COPIES.into());
    }
    let open = explorer::Open::now();
    let res = run_elevated(&pack(how, b));
    open.again();
    res
}
fn run_elevated(args: &str) -> std::result::Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (verb, file, params) = (wide("runas"), wide(&exe.to_string_lossy()), wide(args));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        ShellExecuteExW(&mut info).map_err(|e| e.message())?;
        let mut code = 1u32;
        if !info.hProcess.is_invalid() {
            WaitForSingleObject(info.hProcess, INFINITE);
            let _ = GetExitCodeProcess(info.hProcess, &mut code);
            let _ = CloseHandle(info.hProcess);
        }
        if code == 0 {
            Ok(())
        } else if code == hawk::NO_FILE as u32 {
            Err(NO_FILE.into())
        } else {
            Err(format!("exit {code}"))
        }
    }
}

/// Ask Windows (UAC) to turn on Windhawk's `OS26 Liquid Glass` Explorer theme, and to add what is missing for it, on a background thread.
pub fn enable(post: smooth_platform::Post<Done>, kept: Option<Before>) {
    std::thread::spawn(move || {
        let before = kept.unwrap_or_else(snapshot);
        let res = switch(if probe().ready() { "on" } else { "add" }, &before).map(|()| before);
        post(Done::Enabled(res, probe()));
    });
}

/// Ask Windows (UAC) to restore Windhawk to its previous state on a background thread.
pub fn disable(post: smooth_platform::Post<Done>, before: Before) {
    std::thread::spawn(move || {
        let res = switch("off", &before);
        post(Done::Disabled(res, probe()));
    });
}

/// Check Windhawk state on a background thread.
pub fn check(post: smooth_platform::Post<Done>) {
    std::thread::spawn(move || post(Done::Status(probe())));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn before() -> Before {
        Before { was_running: false, mod_disabled: 1, prev_theme: "Tinted'Glass".into(), prev_effect: "acrylic".into(), disabled_others: vec![CLASHES[0].into()] }
    }
    #[test]
    fn windhawk_is_gone_before_its_settings_change() {
        let off = off_jobs(&before(), 7);
        assert_eq!(off[..3], [Job::Fresh, Job::Leave, Job::Stop]);
        assert!(!off.iter().any(|j| matches!(j, Job::Number { name: "SettingsChangeTime", .. })), "nothing is loaded again while it leaves");
        assert_eq!(off.last(), Some(&number(CLASHES[0], "Disabled", 0)));
        let stays = off_jobs(&Before { was_running: true, ..before() }, 7);
        assert_eq!(stays[0], Job::Fresh);
        assert_eq!(on_jobs(&Before { was_running: true, ..before() }, 7)[0], Job::Fresh);
        assert!(!stays.contains(&Job::Leave) && !stays.contains(&Job::Stop) && stays.contains(&number(EXPLORER_MOD, "SettingsChangeTime", 7)));
        let on = on_jobs(&before(), 7);
        assert_eq!((on.first(), on.last()), (Some(&number(CLASHES[0], "Disabled", 1)), Some(&Job::Start)));
    }
    #[test]
    fn the_helper_does_nothing_else_with_its_rights() {
        let line = pack("off", &before());
        let hex = line.rsplit(' ').next().unwrap();
        assert!(line.starts_with("--windhawk off ") && hex.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(unpack(hex), Some(before()));
        let evil = Before { disabled_others: vec![r"..\..\..\Evil".into(), CLASHES[1].into()], ..before() };
        assert_eq!(unpack(pack("on", &evil).rsplit(' ').next().unwrap()).unwrap().disabled_others, [CLASHES[1]]);
        assert_eq!((helper("on", "zz"), helper("else", hex)), (2, 2));
    }
    #[test]
    fn status_active_requires_running_and_matching_theme() {
        let s = Status { installed: true, can_add: true, has_mod: true, running: true, theme: LIQUID_THEME.into(), mod_enabled: true };
        assert!(s.ready() && s.active());
        assert!(!Status { running: false, ..s.clone() }.active());
        assert!(!Status { theme: "TintedGlass".into(), ..s }.active());
    }
}
