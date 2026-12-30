//! Explorer from the start again, with the same folders open. A mod of Windhawk cannot leave an Explorer that shows folders: each of
//! their windows crashes. So the old Explorer goes first, and nothing is taken out of it.
use crate::look::chosen;
use smooth_platform::util;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// More folders than this are not opened again.
const MANY: usize = 20;

/// Whether files are being copied, moved or deleted. That happens inside Explorer and would be cut off.
pub fn copies() -> bool {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let mut name = [0u16; 64];
        let n = unsafe { GetClassNameW(h, &mut name) } as usize;
        if String::from_utf16_lossy(&name[..n]) == "OperationStatusWindow" && unsafe { IsWindowVisible(h) }.as_bool() {
            unsafe { *(l.0 as *mut bool) = true };
        }
        TRUE
    }
    let mut found = false;
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut found as *mut bool as isize)) };
    found
}
fn shell() -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(GetShellWindow(), Some(&mut pid)) };
    pid
}

/// The folders that were open, and the Explorer they were in.
pub struct Open {
    folders: Vec<String>,
    old: u32,
}
impl Open {
    pub fn now() -> Open {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        Open { folders: chosen::folders(MANY), old: shell() }
    }
    /// Wait for the new Explorer and open them there. Nothing happens if it is still the same one.
    pub fn again(self) {
        let alive = |pid: u32| unsafe {
            OpenProcess(PROCESS_SYNCHRONIZE, false, pid).is_ok_and(|p| {
                let on = WaitForSingleObject(p, 0) == WAIT_TIMEOUT;
                let _ = CloseHandle(p);
                on
            })
        };
        if self.old != 0 && alive(self.old) {
            return;
        }
        let start = Instant::now();
        let mut helped = false;
        while matches!(shell(), 0) || shell() == self.old {
            // Windows starts it again by itself, mostly.
            if !helped && start.elapsed() > Duration::from_secs(3) {
                helped = true;
                let dir = std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into());
                let _ = std::process::Command::new(format!(r"{dir}\explorer.exe")).spawn();
            }
            if start.elapsed() > Duration::from_secs(20) {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        // It has to settle before it takes anything.
        std::thread::sleep(Duration::from_millis(1200));
        for f in self.folders {
            util::open(&target(&f));
        }
    }
}
/// This PC and its like have a number and no path.
fn target(folder: &str) -> String {
    if folder.starts_with("::") {
        format!("shell:{folder}")
    } else {
        folder.into()
    }
}

/// End every Explorer of this session. Only for the helper with administrator rights.
pub fn end() -> std::result::Result<(), String> {
    unsafe {
        let mine = session(GetCurrentProcessId());
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).map_err(|e| e.message())?;
        let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut p).is_ok();
        while more {
            let n = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            if String::from_utf16_lossy(&p.szExeFile[..n]).eq_ignore_ascii_case("explorer.exe") && session(p.th32ProcessID) == mine {
                if let Ok(h) = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, false, p.th32ProcessID) {
                    // What `Stop-Process` says as well. Windows brings it back after that one, and not after a 1.
                    let _ = TerminateProcess(h, u32::MAX);
                    WaitForSingleObject(h, 3000);
                    let _ = CloseHandle(h);
                }
            }
            more = Process32NextW(snap, &mut p).is_ok();
        }
        let _ = CloseHandle(snap);
        Ok(())
    }
}
fn session(pid: u32) -> Option<u32> {
    let mut s = 0;
    unsafe { ProcessIdToSessionId(pid, &mut s) }.is_ok().then_some(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_without_a_path_can_be_opened() {
        assert_eq!(target("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}"), "shell:::{20D04FE0-3AEA-1069-A2D8-08002B30309D}");
        assert_eq!(target(r"C:\Users"), r"C:\Users");
    }
    #[test]
    #[ignore = "looks at the folders that are open"]
    fn open_folders() {
        println!("{:?} copies: {}", Open::now().folders, copies());
    }
}
