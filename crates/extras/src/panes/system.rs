//! Light or dark and the accent colour of Windows itself, and how they were before.
use super::dress::number;
use serde::{Deserialize, Serialize};
use smooth_core::color::Color;
use smooth_platform::util::*;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::Mutex;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::WindowsAndMessaging::*;

const MODE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const DWM: &str = r"Software\Microsoft\Windows\DWM";
const ACCENT: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent";
const NUMBERS: [(&str, &str); 7] = [
    (MODE, "SystemUsesLightTheme"),
    (MODE, "AppsUseLightTheme"),
    (DWM, "AccentColor"),
    (DWM, "ColorizationColor"),
    (DWM, "ColorizationAfterglow"),
    (ACCENT, "AccentColorMenu"),
    (ACCENT, "StartColorMenu"),
];
const PALETTE: &str = "AccentPalette";

/// Everything that is changed, as Windows has it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Colours {
    numbers: Vec<Option<u32>>,
    palette: Option<Vec<u8>>,
}
impl Colours {
    pub fn now() -> Colours {
        Colours { numbers: NUMBERS.iter().map(|(k, v)| reg_u32(HKEY_CURRENT_USER, k, v)).collect(), palette: reg_bytes(HKEY_CURRENT_USER, ACCENT, PALETTE) }
    }
    fn write(&self) {
        for ((k, v), n) in NUMBERS.iter().zip(&self.numbers) {
            match n {
                Some(n) => _ = reg_set_u32(HKEY_CURRENT_USER, k, v, *n),
                None => reg_delete(HKEY_CURRENT_USER, k, v),
            }
        }
        match &self.palette {
            Some(p) => _ = reg_set_bytes(HKEY_CURRENT_USER, ACCENT, PALETTE, p),
            None => reg_delete(HKEY_CURRENT_USER, ACCENT, PALETTE),
        }
    }
}

/// What Windows is to take over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wish {
    /// `None`: that is for Windows to say.
    pub dark: Option<bool>,
    pub accent: Option<Color>,
}
/// The eight shades of an accent colour that Windows keeps, from light to dark. The last one is another colour, for one that differs.
fn shades(c: Color) -> Vec<u8> {
    let s = [0.6, 0.4, 0.2, 0.0, -0.2, -0.4, -0.6, 0.0].map(|t: f32| if t >= 0.0 { c.mix(Color::WHITE, t) } else { c.mix(Color::BLACK, -t) });
    s.iter().flat_map(|c| number(*c).to_le_bytes()).collect()
}
fn with_accent(mut was: Colours, c: Color) -> Colours {
    let (n, dark) = (number(c), number(c.mix(Color::BLACK, 0.2)));
    // These two are 0xaarrggbb.
    let turned = 0xc400_0000 | n.swap_bytes() >> 8;
    was.numbers.resize(NUMBERS.len(), None);
    was.numbers[2..].copy_from_slice(&[Some(0xff00_0000 | n), Some(turned), Some(turned), Some(0xff00_0000 | n), Some(0xff00_0000 | dark)]);
    was.palette = Some(shades(c));
    was
}

/// Windows has no public way to change its accent colour. This is what its settings call.
fn prefer(start: u32, accent: u32) {
    type Prefer = unsafe extern "system" fn(*const [u32; 2], BOOL) -> HRESULT;
    unsafe {
        if let Ok(m) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) {
            if let Some(f) = GetProcAddress(m, PCSTR(122 as _)) {
                let _ = std::mem::transmute::<unsafe extern "system" fn() -> isize, Prefer>(f)(&[start, accent], TRUE);
            }
        }
    }
}
fn tell() {
    unsafe { SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w!("ImmersiveColorSet").as_ptr() as isize), SMTO_ABORTIFHUNG, 1000, None) };
}

static LAST: AtomicU32 = AtomicU32::new(0);
static ONE: Mutex<()> = Mutex::new(());
/// Each waits for the one before, and of several only the last one counts.
fn soon(f: impl FnOnce() + Send + 'static) {
    let n = LAST.fetch_add(1, SeqCst) + 1;
    thread("colours", move || {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        if LAST.load(SeqCst) == n {
            f();
        }
    });
}
fn put(c: Colours) {
    if Colours::now() != c {
        let n = |i: usize| c.numbers.get(i).copied().flatten();
        if let (Some(start), Some(accent)) = (n(6), n(5)) {
            prefer(start, accent);
        }
        c.write();
        tell();
    }
}
pub fn follow(w: Wish) {
    soon(move || {
        let mut c = Colours::now();
        if let Some(a) = w.accent {
            c = with_accent(c, a);
        }
        if let Some(dark) = w.dark {
            (c.numbers[0], c.numbers[1]) = (Some(!dark as u32), Some(!dark as u32));
        }
        put(c);
    });
}
/// As it was before. `wait`: the program is about to end.
pub fn give_back(c: Colours, wait: bool) {
    if wait {
        LAST.fetch_add(1, SeqCst);
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        put(c);
    } else {
        soon(move || put(c));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::color::rgb;

    #[test]
    fn an_accent_is_written_the_way_windows_does_it() {
        // Measured on a computer with #d0000c: 0xff0c00d0 and 0xc4d0000c.
        let c = with_accent(Colours::default(), rgb(0xd0000c));
        assert_eq!(c.numbers[2..5], [Some(4278976720), Some(3301965836), Some(3301965836)]);
        assert_eq!(c.numbers[..2], [None, None], "light or dark is another matter");
        let p = c.palette.unwrap();
        assert_eq!((p.len(), &p[12..15]), (32, &[0xd0, 0, 0x0c][..]));
        assert!(p[0] > p[12] && p[24] < p[12]);
    }
}
