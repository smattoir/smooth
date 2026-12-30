//! Keys that play the sounds while another program is in front: Ctrl + Alt + F1 to F9, and F10 to stop. The digits would be the
//! usual choice, but Ctrl + Alt is AltGr, which types signs with them on many keyboards.
use smooth_platform::Post;
use std::sync::mpsc::channel;
use std::time::Duration;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// So many sounds have a key.
pub const MOST: usize = 9;

/// The keys are ours until this is dropped.
pub struct Hotkeys(u32);
impl Hotkeys {
    /// `post` gets the place of a sound, or `None` for stop. A key that another program has stays with it.
    pub fn start(post: Post<Option<usize>>) -> Option<Hotkeys> {
        let keys = (0..=MOST).map(|i| (MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VIRTUAL_KEY(VK_F1.0 + i as u16))).collect();
        Hotkeys::of(keys, std::sync::Arc::new(move |i| post((i < MOST).then_some(i))))
    }
    /// Any keys. `post` gets the place of the one that was pressed.
    pub fn of(keys: Vec<(HOT_KEY_MODIFIERS, VIRTUAL_KEY)>, post: Post<usize>) -> Option<Hotkeys> {
        let (ready, up) = channel();
        let work = move || unsafe {
            let mut m = MSG::default();
            let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
            let _ = ready.send(GetCurrentThreadId());
            for (i, (with, key)) in keys.iter().enumerate() {
                // Ours from a moment ago may still be on its way back to Windows.
                let _ = (0..5).any(|n| {
                    std::thread::sleep(Duration::from_millis(20 * n.min(1)));
                    RegisterHotKey(None, i as i32 + 1, *with, key.0 as u32).is_ok()
                });
            }
            while GetMessageW(&mut m, None, 0, 0).0 > 0 {
                if m.message == WM_HOTKEY {
                    post(m.wParam.0.saturating_sub(1));
                }
            }
            for i in 0..keys.len() {
                let _ = UnregisterHotKey(None, i as i32 + 1);
            }
        };
        std::thread::Builder::new().name("keys".into()).spawn(work).ok()?;
        up.recv_timeout(Duration::from_secs(2)).ok().map(Hotkeys)
    }
}
impl Drop for Hotkeys {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.0, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_says_which_sound_it_is() {
        let (say, said) = channel();
        let keys = Hotkeys::start(std::sync::Arc::new(move |k| _ = say.send(k))).unwrap();
        for id in [1, 9, 10] {
            // What Windows sends when one is pressed.
            unsafe { PostThreadMessageW(keys.0, WM_HOTKEY, WPARAM(id), LPARAM(0)).unwrap() };
        }
        let next = || said.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!([next(), next(), next()], [Some(0), Some(8), None]);
        drop(keys);
        assert!(said.recv_timeout(Duration::from_secs(2)).is_err(), "the thread is gone");
    }
}
