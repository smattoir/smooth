//! Opt-in bridge to Windhawk's `windows-11-file-explorer-styler` mod (`OS26 Liquid Glass`).
//! Smooth never injects code itself; when the user opts in, this module asks Windows (UAC) to switch Windhawk's
//! Explorer styler to `OS26 Liquid Glass` while disabling Windhawk taskbar/Start/notification mods that would clash
//! with Smooth, and restores everything when turned off.
use serde::{Deserialize, Serialize};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Services::*;
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

const SERVICE: &str = "Windhawk";
const MODS_KEY: &str = r"SOFTWARE\Windhawk\Engine\Mods";
const EXPLORER_MOD: &str = "windows-11-file-explorer-styler";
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
fn key_exists(path: &str) -> bool {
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
    let installed = key_exists(r"SYSTEM\CurrentControlSet\Services\Windhawk") || key_exists(r"SOFTWARE\Windhawk");
    let mod_key = format!(r"{MODS_KEY}\{EXPLORER_MOD}");
    let has_mod = key_exists(&mod_key);
    let mod_enabled = has_mod && reg_dword(&mod_key, "Disabled").unwrap_or(1) == 0;
    let theme = reg_string(&format!(r"{mod_key}\Settings"), "theme").unwrap_or_default();
    Status { installed, has_mod, running: installed && service_running(), theme, mod_enabled }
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
        mod_disabled: reg_dword(&mod_key, "Disabled").unwrap_or(0),
        prev_theme: reg_string(&settings, "theme").unwrap_or_default(),
        prev_effect: reg_string(&settings, "backgroundTranslucentEffect").unwrap_or_default(),
        disabled_others,
    }
}

fn unix_now() -> u32 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_secs() as u32)
}

/// Single-quote escape for PowerShell literals.
fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Build the PowerShell script that applies `OS26 Liquid Glass` in Windhawk.
pub fn enable_script(before: &Before, now: u32) -> String {
    let mut lines = vec!["$ErrorActionPreference = 'Stop'".to_string()];
    let running = before.was_running;
    for m in &before.disabled_others {
        let k = ps_quote(&format!(r"HKLM:\{MODS_KEY}\{m}"));
        lines.push(format!("if (Test-Path {k}) {{ Set-ItemProperty -Path {k} -Name Disabled -Value 1 -Type DWord }}"));
    }
    if running && !before.disabled_others.is_empty() {
        lines.push("Start-Sleep -Milliseconds 400".into());
    }
    let mk = ps_quote(&format!(r"HKLM:\{MODS_KEY}\{EXPLORER_MOD}"));
    let sk = ps_quote(&format!(r"HKLM:\{MODS_KEY}\{EXPLORER_MOD}\Settings"));
    lines.push(format!("if (-not (Test-Path {sk})) {{ New-Item -Path {sk} -Force | Out-Null }}"));
    lines.push(format!("Set-ItemProperty -Path {mk} -Name Disabled -Value 0 -Type DWord"));
    lines.push(format!("Set-ItemProperty -Path {sk} -Name theme -Value {} -Type String", ps_quote(LIQUID_THEME)));
    lines.push(format!("Set-ItemProperty -Path {sk} -Name backgroundTranslucentEffect -Value '' -Type String"));
    lines.push(format!("Set-ItemProperty -Path {mk} -Name SettingsChangeTime -Value {now} -Type DWord"));
    lines.push("if ((Get-Service Windhawk).Status -ne 'Running') { Start-Service Windhawk }".into());
    lines.join("\r\n")
}

/// Build the PowerShell script that restores Windhawk to `before`.
/// When Windhawk is being stopped (`!before.was_running`), we MUST stop Windhawk gracefully FIRST
/// (without triggering a live `SettingsChangeTime` XAML reload right before unload, which races in
/// `explorer.exe` and causes `0xc0000005`), and only restore registry values once Windhawk has stopped.
pub fn disable_script(before: &Before, now: u32) -> String {
    let mut lines = vec!["$ErrorActionPreference = 'Stop'".to_string()];
    let mk = ps_quote(&format!(r"HKLM:\{MODS_KEY}\{EXPLORER_MOD}"));
    let sk = ps_quote(&format!(r"HKLM:\{MODS_KEY}\{EXPLORER_MOD}\Settings"));
    if !before.was_running {
        lines.push("$img = (Get-ItemProperty 'HKLM:\\SYSTEM\\CurrentControlSet\\Services\\Windhawk' -ErrorAction SilentlyContinue).ImagePath".into());
        lines.push("$wh = if ($img -match '^\"([^\"]+)\"') { $Matches[1] } elseif ($img) { $img.Split(' ')[0] } else { '' }".into());
        lines.push("if ($wh -and (Test-Path $wh)) { Start-Process -FilePath $wh -ArgumentList '-exit','-wait' -WindowStyle Hidden -Wait -ErrorAction SilentlyContinue }".into());
        lines.push("$svc = Get-Service Windhawk -ErrorAction SilentlyContinue".into());
        lines.push("if ($svc -and $svc.Status -ne 'Stopped') { Stop-Service Windhawk -ErrorAction SilentlyContinue; $svc.WaitForStatus('Stopped', [TimeSpan]::FromSeconds(10)) }".into());
        lines.push("Start-Sleep -Milliseconds 350".into());
    }
    lines.push(format!("if (Test-Path {sk}) {{"));
    lines.push(format!("  Set-ItemProperty -Path {sk} -Name theme -Value {} -Type String", ps_quote(&before.prev_theme)));
    lines.push(format!("  Set-ItemProperty -Path {sk} -Name backgroundTranslucentEffect -Value {} -Type String", ps_quote(&before.prev_effect)));
    lines.push("}".into());
    lines.push(format!("if (Test-Path {mk}) {{"));
    lines.push(format!("  Set-ItemProperty -Path {mk} -Name Disabled -Value {} -Type DWord", before.mod_disabled));
    if before.was_running {
        lines.push(format!("  Set-ItemProperty -Path {mk} -Name SettingsChangeTime -Value {now} -Type DWord"));
    }
    lines.push("}".into());
    if before.was_running && !before.disabled_others.is_empty() {
        lines.push("Start-Sleep -Milliseconds 400".into());
    }
    for m in &before.disabled_others {
        let k = ps_quote(&format!(r"HKLM:\{MODS_KEY}\{m}"));
        lines.push(format!("if (Test-Path {k}) {{ Set-ItemProperty -Path {k} -Name Disabled -Value 0 -Type DWord }}"));
    }
    lines.join("\r\n")
}

fn run_elevated(script: &str) -> std::result::Result<(), String> {
    let path = std::env::temp_dir().join(format!("smooth-wh-{}-{}.ps1", std::process::id(), unix_now()));
    std::fs::write(&path, script).map_err(|e| e.to_string())?;
    let args = format!("-NoProfile -NonInteractive -ExecutionPolicy Bypass -File \"{}\"", path.display());
    let verb = wide("runas");
    let file = wide("powershell.exe");
    let params = wide(&args);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    let res = unsafe { ShellExecuteExW(&mut info) };
    let out = match res {
        Ok(()) => {
            let mut code = 1u32;
            if !info.hProcess.is_invalid() {
                unsafe {
                    WaitForSingleObject(info.hProcess, INFINITE);
                    let _ = GetExitCodeProcess(info.hProcess, &mut code);
                    let _ = CloseHandle(info.hProcess);
                }
            }
            if code == 0 {
                Ok(())
            } else {
                Err(format!("exit {code}"))
            }
        }
        Err(e) => Err(e.message()),
    };
    let _ = std::fs::remove_file(&path);
    out
}

/// Ask Windows (UAC) to turn on Windhawk's `OS26 Liquid Glass` Explorer theme on a background thread.
pub fn enable(post: smooth_platform::Post<Done>, kept: Option<Before>) {
    std::thread::spawn(move || {
        let before = kept.unwrap_or_else(snapshot);
        let script = enable_script(&before, unix_now());
        let res = run_elevated(&script).map(|()| before);
        post(Done::Enabled(res, probe()));
    });
}

/// Ask Windows (UAC) to restore Windhawk to its previous state on a background thread.
pub fn disable(post: smooth_platform::Post<Done>, before: Before) {
    std::thread::spawn(move || {
        let script = disable_script(&before, unix_now());
        let res = run_elevated(&script);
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

    #[test]
    fn scripts_escape_quotes_and_restore_clashing_mods() {
        let b = Before { was_running: false, mod_disabled: 1, prev_theme: "Tinted'Glass".into(), prev_effect: "acrylic".into(), disabled_others: vec!["windows-11-taskbar-styler".into()] };
        let on = enable_script(&b, 12345);
        assert!(on.contains("'OS26 Liquid Glass'"));
        assert!(on.contains("windows-11-taskbar-styler"));
        assert!(on.contains("SettingsChangeTime -Value 12345"));
        assert!(on.contains("Start-Service Windhawk"));
        let off = disable_script(&b, 12346);
        assert!(off.contains("'Tinted''Glass'"));
        assert!(off.contains("-Name Disabled -Value 1"));
        assert!(off.contains("Stop-Service Windhawk"));
        assert!(!off.contains("Stop-Service Windhawk -Force"), "never force-kill Windhawk while Explorer is hooked");
        assert!(!off.contains("SettingsChangeTime"), "do not trigger live XAML reload when stopping Windhawk");
        assert!(off.find("Stop-Service Windhawk").unwrap() < off.find("'Tinted''Glass'").unwrap(), "stop Windhawk BEFORE restoring registry");
        assert!(off.contains("windows-11-taskbar-styler"));

        let stayed = disable_script(&Before { was_running: true, ..b }, 12347);
        assert!(stayed.contains("SettingsChangeTime -Value 12347"));
        assert!(!stayed.contains("Stop-Service Windhawk"));
    }
    #[test]
    fn status_active_requires_running_and_matching_theme() {
        let s = Status { installed: true, has_mod: true, running: true, theme: LIQUID_THEME.into(), mod_enabled: true };
        assert!(s.ready() && s.active());
        assert!(!Status { running: false, ..s.clone() }.active());
        assert!(!Status { theme: "TintedGlass".into(), ..s }.active());
    }
}
