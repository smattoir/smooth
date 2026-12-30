//! The programs that Windows starts to show a file with, see `handler`. Most end by themselves when nobody looks at it any more. Word
//! stays for good, out of sight, and does so with Explorer as well. So it is told to close a while later, as if somebody closed its
//! window: only one that was started for this, and only if nothing of it can be seen anywhere.
use crate::convert::{self, office};
use smooth_platform::util::reg_text;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::Duration;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::HKEY_CLASSES_ROOT;
use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
use windows::Win32::UI::WindowsAndMessaging::*;

/// So long they may stay after the last look, as it takes them a second or two to start again.
const STAY: Duration = Duration::from_secs(60);
/// By then one that was told to close is gone, in milliseconds.
const LEAVING: u32 = 5000;

static GUESTS: Mutex<Vec<Guest>> = Mutex::new(vec![]);
/// Held while they leave. A file that comes then would go to one that is closing.
static DOOR: Mutex<()> = Mutex::new(());
/// How many looks there were.
static LOOKS: Mutex<usize> = Mutex::new(0);
static ANOTHER: Condvar = Condvar::new();

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A look at a file with another program.
pub struct Look(usize);
pub fn look() -> Look {
    let mut n = lock(&LOOKS);
    *n += 1;
    ANOTHER.notify_all();
    Look(*n)
}
impl Look {
    /// Nothing is shown any more. Its thread has nothing else to do, so it waits here.
    pub fn over(self) {
        if lock(&GUESTS).is_empty() || !self.last_for(STAY) {
            return;
        }
        let _door = lock(&DOOR);
        // Somebody may have come in the meantime. And what is being converted may be in one that started at the same moment.
        if self.last_for(Duration::ZERO) && !convert::busy() {
            let all = std::mem::take(&mut *lock(&GUESTS));
            all.iter().filter(|g| g.close()).for_each(|g| _ = g.gone(LEAVING));
        }
    }
    /// Whether it stays the last one for so long.
    fn last_for(&self, time: Duration) -> bool {
        let n = ANOTHER.wait_timeout_while(lock(&LOOKS), time, |n| *n == self.0).unwrap_or_else(|e| e.into_inner()).0;
        *n == self.0
    }
}

/// Nothing will be shown any more, so nobody would tell them later.
pub fn leave() {
    lock(&GUESTS).drain(..).for_each(|g| _ = g.close());
}

/// Have Windows start the program of a class, and remember it if it did.
pub fn invite<T>(id: &GUID, start: impl FnOnce() -> T) -> T {
    let Some(exe) = reg_text(HKEY_CLASSES_ROOT, &format!("CLSID\\{{{id:?}}}\\LocalServer32"), "").and_then(|c| file_name(&c)) else { return start() };
    drop(lock(&DOOR));
    let before: Vec<u32> = office::processes().into_iter().map(|p| p.0).collect();
    let made = start();
    let mut all = lock(&GUESTS);
    for pid in office::ours(&exe, &before, &office::processes()) {
        if !all.iter().any(|g| g.pid == pid) {
            all.extend(Guest::new(pid));
        }
    }
    made
}
/// The file in the command that starts a program.
fn file_name(command: &str) -> Option<String> {
    let c = command.trim();
    let path = match c.strip_prefix('"') {
        Some(c) => c.split('"').next()?,
        None => &c[..c.to_ascii_lowercase().find(".exe").map_or(c.len(), |i| i + 4)],
    };
    path.rsplit('\\').next().filter(|n| !n.is_empty()).map(String::from)
}

struct Guest {
    pid: u32,
    /// As long as this is open nobody else gets its number.
    process: OwnedHandle,
}
impl Guest {
    fn new(pid: u32) -> Option<Guest> {
        let h = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) }.ok()?;
        Some(Guest { pid, process: unsafe { OwnedHandle::from_raw_handle(h.0) } })
    }
    fn gone(&self, within: u32) -> bool {
        unsafe { WaitForSingleObject(HANDLE(self.process.as_raw_handle()), within) == WAIT_OBJECT_0 }
    }
    /// Tell it to close, unless it is in use. `true`: it was told.
    fn close(&self) -> bool {
        let (seen, windows) = windows_of(self.pid);
        if seen || self.gone(0) {
            return false;
        }
        windows.iter().for_each(|h| _ = unsafe { PostMessageW(Some(*h), WM_CLOSE, WPARAM(0), LPARAM(0)) });
        !windows.is_empty()
    }
}

/// Whether anything of a program can be seen, be it in the window of another one, and its main windows.
fn windows_of(pid: u32) -> (bool, Vec<HWND>) {
    type Found = (u32, bool, Vec<HWND>);
    fn whose(h: HWND) -> u32 {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        pid
    }
    unsafe extern "system" fn within(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let (pid, seen, _) = &mut *(l.0 as *mut Found);
            *seen |= whose(h) == *pid && IsWindowVisible(h).as_bool();
            (!*seen).into()
        }
    }
    unsafe extern "system" fn top(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let visible = IsWindowVisible(h).as_bool();
            let (pid, seen, windows) = &mut *(l.0 as *mut Found);
            if whose(h) == *pid {
                *seen |= visible;
                let main = GetWindowLongW(h, GWL_STYLE) as u32 & WS_OVERLAPPEDWINDOW.0 == WS_OVERLAPPEDWINDOW.0;
                if main && GetWindow(h, GW_OWNER).is_err() {
                    windows.push(h);
                }
            } else if visible {
                let _ = EnumChildWindows(Some(h), Some(within), l);
            }
        }
        true.into()
    }
    let mut found: Found = (pid, false, vec![]);
    let _ = unsafe { EnumWindows(Some(top), LPARAM(&mut found as *mut _ as isize)) };
    (found.1, found.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_of_a_program_is_found_in_its_command() {
        let word = r"C:\Program Files\Microsoft Office\Root\Office16\WINWORD.EXE";
        for command in [word.to_string(), format!("\"{word}\""), format!("\"{word}\" /Automation"), format!("{word} /Automation")] {
            assert_eq!(file_name(&command).as_deref(), Some("WINWORD.EXE"), "{command}");
        }
        assert_eq!((file_name(""), file_name("\"\"")), (None, None));
    }
    #[test]
    fn only_the_last_look_waits() {
        let long = Duration::from_secs(30);
        let first = look();
        std::thread::scope(|s| {
            let waits = s.spawn(|| first.last_for(long));
            let second = look();
            assert!(!waits.join().unwrap(), "another one has come");
            assert!(!first.last_for(long), "and it does not wait at all now");
            assert!(second.last_for(Duration::from_millis(10)));
        });
    }
    #[test]
    fn a_window_that_can_be_seen_counts() {
        let of_ours = |visible: WINDOW_STYLE| unsafe {
            // Far from every screen.
            CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Static"), None, WS_OVERLAPPEDWINDOW | visible, -30000, -30000, 50, 50, None, None, None, None).unwrap()
        };
        let me = std::process::id();
        let hidden = of_ours(WINDOW_STYLE(0));
        assert!(windows_of(me).1.contains(&hidden));
        let shown = of_ours(WS_VISIBLE);
        assert!(windows_of(me).0);
        assert_eq!(windows_of(0), (false, vec![]));
        for h in [hidden, shown] {
            unsafe { DestroyWindow(h).unwrap() };
        }
    }
}
