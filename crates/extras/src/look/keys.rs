//! Space on a chosen file, and Space or Esc while it is shown. A hook on a thread of its own looks at those two; any other key
//! only counts as writing a name in Explorer, and none is kept. The hook is there only while Explorer or the desktop is in
//! front, or has just been said to be, so the keys of other programs do not go through it.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
use super::{is_open, over, Ask, News};
use smooth_platform::util::id;
use smooth_platform::{wins, Post};
use std::cell::{Cell, RefCell};
use std::sync::mpsc::Sender;
use windows::Win32::Foundation::*;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// A space this soon after a letter belongs to the name that is being written, in milliseconds.
const WRITING: u64 = 1200;

#[derive(Default)]
struct Typed {
    /// When a letter or a digit last went to a window with files.
    at: u64,
    /// The key that is held down, and whether Explorer was told of it. What it repeats does not count.
    held: Option<(u16, bool)>,
}
thread_local! {
    static TO: RefCell<Option<(Sender<Ask>, Post<News>)>> = const { RefCell::new(None) };
    static HOOK: Cell<Option<HHOOK>> = const { Cell::new(None) };
    /// While it is not clear whether Explorer is being left: what wakes us, and how often it still does.
    static LEAVING: Cell<(usize, u32)> = const { Cell::new((0, 0)) };
    static TYPED: RefCell<Typed> = const { RefCell::new(Typed { at: 0, held: None }) };
}

pub struct Keys {
    thread: u32,
}
impl Keys {
    pub fn start(ask: Sender<Ask>, post: Post<News>) -> Option<Keys> {
        let (tx, rx) = std::sync::mpsc::channel();
        smooth_platform::util::thread("look keys", move || unsafe {
            let e = EVENT_SYSTEM_FOREGROUND;
            let events = SetWinEventHook(e, e, None, Some(came), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
            TO.set(Some((ask, post)));
            listen(shows_files(GetForegroundWindow()));
            // From here on it can be told to end.
            let mut m = MSG::default();
            let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
            let _ = tx.send(GetCurrentThreadId());
            while GetMessageW(&mut m, None, 0, 0).0 > 0 {
                DispatchMessageW(&m);
            }
            listen(false);
            let _ = UnhookWinEvent(events);
        });
        rx.recv_timeout(std::time::Duration::from_secs(2)).ok().map(|thread| Keys { thread })
    }
}
impl Drop for Keys {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

fn is_file_window(class: &str) -> bool {
    matches!(class, "CabinetWClass" | "Progman" | "WorkerW")
}
/// The files themselves, and not the address, the search or a name that is being changed.
fn is_file_list(class: &str) -> bool {
    matches!(class, "DirectUIHWND" | "SysListView32" | "SHELLDLL_DefView")
}
/// A window of Explorer, or the desktop.
pub fn shows_files(h: HWND) -> bool {
    is_file_window(&wins::class(h))
}
/// The keyboard is at the files.
fn at_the_files() -> bool {
    unsafe {
        let front = GetForegroundWindow();
        let mut i = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        shows_files(front) && GetGUIThreadInfo(GetWindowThreadProcessId(front, None), &mut i).is_ok() && is_file_list(&wins::class(i.hwndFocus))
    }
}

/// Another program is in front than the one with that window. Our own do not count, and neither does it when none is.
pub fn elsewhere(window: isize) -> bool {
    let front = unsafe { GetForegroundWindow() };
    !front.is_invalid() && id(front) != window && wins::pid(front) != std::process::id()
}

/// Have the keys come past, or no longer.
fn listen(on: bool) {
    unsafe {
        match (on, HOOK.take()) {
            (true, None) => {
                TYPED.set(Typed::default());
                HOOK.set(SetWindowsHookExW(WH_KEYBOARD_LL, Some(key), None, 0).ok());
            }
            (false, Some(h)) => {
                let _ = UnhookWindowsHookEx(h);
            }
            (_, had) => HOOK.set(had),
        }
    }
}
/// Another window came to the front, or is said to have. With much to do Windows says so a second before it is true, and Excel
/// says so of its hidden window when it is to show a file. So the keys come past if either of the two shows files: where they go
/// is looked at with each of them.
unsafe extern "system" fn came(_: HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
    // Windows shows a picture in the place of a window that does not answer, and does not say when it is back.
    if wins::class(h) == "Ghost" {
        return;
    }
    let said = shows_files(h);
    let still = !said && shows_files(unsafe { GetForegroundWindow() });
    listen(said || still);
    // The file belongs to the window it was chosen in.
    TO.with_borrow(|to| {
        if let Some((_, post)) = to.as_ref().filter(|_| is_open().is_some_and(elsewhere)) {
            over(Some(post));
        }
    });
    // Explorer is still in front, and may be left in a moment or not at all.
    let (timer, _) = LEAVING.get();
    if still {
        LEAVING.set((unsafe { SetTimer(None, timer, 500, Some(leaving)) }, 10));
    } else if timer != 0 {
        stop_waiting(timer);
    }
}
unsafe extern "system" fn leaving(_: HWND, _: u32, timer: usize, _: u32) {
    let still = shows_files(unsafe { GetForegroundWindow() });
    let (_, looks) = LEAVING.get();
    LEAVING.set((timer, looks.saturating_sub(1)));
    if !still || looks <= 1 {
        stop_waiting(timer);
        listen(still);
    }
}
fn stop_waiting(timer: usize) {
    let _ = unsafe { KillTimer(None, timer) };
    LEAVING.set((0, 0));
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Meaning {
    Look,
    Close,
}
/// What a key means that is pressed at the files.
fn meaning(k: VIRTUAL_KEY, with_another: bool, open: bool, since_letter: u64) -> Option<Meaning> {
    match k {
        _ if with_another => None,
        VK_SPACE | VK_ESCAPE if open => Some(Meaning::Close),
        VK_SPACE if since_letter >= WRITING => Some(Meaning::Look),
        _ => None,
    }
}
/// A key goes down for the first time. Says whether Explorer is not told: the Space that opens goes on to it, as that chooses
/// the file with the frame around it.
fn pressed(k: VIRTUAL_KEY) -> bool {
    let writes = (0x30..=0x5a).contains(&k.0) || (VK_NUMPAD0.0..=VK_NUMPAD9.0).contains(&k.0);
    let open = is_open().is_some();
    if !(writes || k == VK_SPACE || k == VK_ESCAPE && open) || !at_the_files() {
        return false;
    }
    let now = unsafe { GetTickCount64() };
    if writes {
        TYPED.with_borrow_mut(|t| t.at = now);
        return false;
    }
    let held = |k: VIRTUAL_KEY| unsafe { GetAsyncKeyState(k.0 as i32) } < 0;
    let with_another = [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].into_iter().any(held);
    let since = TYPED.with_borrow(|t| now.saturating_sub(t.at));
    TO.with_borrow(|to| {
        let Some((ask, post)) = to else { return false };
        match meaning(k, with_another, open, since) {
            Some(Meaning::Look) => {
                let _ = ask.send(Ask::Look);
                false
            }
            Some(Meaning::Close) => {
                over(Some(post));
                true
            }
            None => false,
        }
    })
}
unsafe extern "system" fn key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code == HC_ACTION as i32 {
            let k = &*(l.0 as *const KBDLLHOOKSTRUCT);
            let v = k.vkCode as u16;
            let held = TYPED.with_borrow(|t| t.held.filter(|h| h.0 == v));
            let eaten = if k.flags.contains(LLKHF_UP) {
                TYPED.with_borrow_mut(|t| t.held = None);
                held.is_some_and(|h| h.1)
            } else {
                // A Space that is held writes nothing in Explorer.
                let eaten = held.map_or_else(|| pressed(VIRTUAL_KEY(v)), |h| h.1 || v == VK_SPACE.0 && is_open().is_some());
                TYPED.with_borrow_mut(|t| t.held = Some((v, eaten)));
                eaten
            };
            if eaten {
                return LRESULT(1);
            }
        }
        CallNextHookEx(None, code, w, l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn space_looks_at_the_file_unless_a_name_is_being_written() {
        assert_eq!(meaning(VK_SPACE, false, false, 5000), Some(Meaning::Look));
        assert_eq!(meaning(VK_SPACE, false, false, 300), None);
        assert_eq!(meaning(VK_SPACE, true, false, 5000), None);
        // With a file shown nobody writes a name.
        assert_eq!(meaning(VK_SPACE, false, true, 300), Some(Meaning::Close));
    }
    #[test]
    fn esc_is_ours_only_while_something_is_shown() {
        assert_eq!(meaning(VK_ESCAPE, false, true, 0), Some(Meaning::Close));
        assert_eq!(meaning(VK_ESCAPE, false, false, 5000), None);
        assert_eq!(meaning(VK_A, false, true, 5000), None);
    }
    #[test]
    fn only_lists_of_files_count() {
        assert!(is_file_window("CabinetWClass") && is_file_window("Progman") && !is_file_window("Chrome_WidgetWin_1"));
        assert!(is_file_list("DirectUIHWND") && is_file_list("SysListView32"));
        // A name that is being changed, the folders at the side, and what Windows 11 has at the top.
        assert!(!is_file_list("Edit") && !is_file_list("SysTreeView32") && !is_file_list("Microsoft.UI.Content.DesktopChildSiteBridge"));
    }
}
