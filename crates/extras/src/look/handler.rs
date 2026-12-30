//! What the programs on this PC have to show their files with: the same that the preview pane of Explorer uses, for Word, Excel,
//! fonts and whatever else there is. None is named here.
//!
//! Each runs in a process of its own, as with Explorer, and only while something is shown. It is told what to do from a thread
//! of its own, so one that hangs holds up nothing else.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
use super::guests;
use smooth_platform::Post;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Once};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("Smooth.Look");
/// What the programs that show a kind of file are listed under.
const SHOWS: PCWSTR = w!("{8895b1c6-b41f-4c1c-a562-0d564250836f}");

/// What Windows shows files with such an ending with, if anything.
pub fn handler_for(ending: &str) -> Option<GUID> {
    let mut b = [0u16; 64];
    let mut n = b.len() as u32;
    unsafe {
        AssocQueryStringW(ASSOCF_INIT_DEFAULTTOSTAR, ASSOCSTR_SHELLEXTENSION, &HSTRING::from(format!(".{ending}")), SHOWS, Some(PWSTR(b.as_mut_ptr())), &mut n).ok().ok()?;
        CLSIDFromString(PCWSTR(b.as_ptr())).ok().filter(runs_apart)
    }
}
/// Whether it can run in a process of its own. One that cannot would only leave a large empty page.
fn runs_apart(id: &GUID) -> bool {
    let key = format!("CLSID\\{{{id:?}}}");
    let has = |sub: &str, value: PCWSTR, view: REG_ROUTINE_FLAGS| {
        let kinds = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND | view;
        unsafe { RegGetValueW(HKEY_CLASSES_ROOT, &HSTRING::from(sub), value, kinds, None, None, None).is_ok() }
    };
    [RRF_SUBKEY_WOW6464KEY, RRF_SUBKEY_WOW6432KEY].into_iter().any(|v| has(&key, w!("AppID"), v) || has(&format!("{key}\\LocalServer32"), PCWSTR::null(), v))
}

fn register() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let Ok(m) = GetModuleHandleW(None) else { return };
        let c = WNDCLASSW {
            lpfnWndProc: Some(answer),
            hInstance: m.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&c);
    });
}
/// A click in there leaves Explorer in front, so what is shown stays.
unsafe extern "system" fn answer(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => unsafe { DefWindowProcW(h, m, w, l) },
    }
}

/// So many run now. One that hangs never ends, and past `MOST` a file is only shown as Explorer does.
static RUNNING: AtomicUsize = AtomicUsize::new(0);
const MOST: usize = 4;
/// One place among them, free again when it goes.
struct Place;
impl Place {
    fn take() -> Option<Place> {
        let (others, place) = (RUNNING.fetch_add(1, SeqCst), Place);
        // One too many goes again right here.
        (others < MOST).then_some(place)
    }
}
impl Drop for Place {
    fn drop(&mut self) {
        RUNNING.fetch_sub(1, SeqCst);
    }
}

/// A file shown by another program, in a window above ours. What is below stays in sight until it has drawn, and if it fails.
pub struct Shown {
    stop: Arc<AtomicBool>,
    /// Its thread, once it can be told to end.
    thread: Arc<AtomicU32>,
    /// Its window, while it is there.
    host: Arc<AtomicIsize>,
}
impl Shown {
    /// Over `r`, in pixels of the screen. `ready` is told whether it has drawn.
    pub fn open(id: GUID, path: String, r: RECT, ready: Post<bool>) -> Shown {
        let s = Shown { stop: Default::default(), thread: Default::default(), host: Default::default() };
        let Some(place) = Place::take() else {
            ready(false);
            return s;
        };
        let (stop, thread, up) = (s.stop.clone(), s.thread.clone(), s.host.clone());
        let look = guests::look();
        let work = move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let mut m = MSG::default();
            // From here on it can be told to end.
            let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
            thread.store(GetCurrentThreadId(), SeqCst);
            let shown = show(&id, &path, r, &stop);
            ready(shown.is_ok());
            if let Ok((host, handler)) = shown {
                up.store(host.0 as isize, SeqCst);
                while !stop.load(SeqCst) && GetMessageW(&mut m, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
                up.store(0, SeqCst);
                let _ = ShowWindow(host, SW_HIDE);
                let _ = handler.Unload();
                drop(handler);
                let _ = DestroyWindow(host);
            }
            CoUninitialize();
            drop(place);
            look.over();
        };
        let _ = std::thread::Builder::new().name("look handler".into()).spawn(work);
        s
    }
    /// Above our own windows again. They have come to the front themselves.
    pub fn raise(&self) {
        self.place(SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS, Some(HWND_TOPMOST));
    }
    fn place(&self, how: SET_WINDOW_POS_FLAGS, after: Option<HWND>) {
        let h = self.host.load(SeqCst);
        if h != 0 {
            let _ = unsafe { SetWindowPos(HWND(h as _), after, 0, 0, 0, 0, how) };
        }
    }
}
/// Its thread takes everything away by itself. Nobody waits for it, as it may be stuck.
impl Drop for Shown {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        // Out of sight first, as putting it away can take its time.
        self.place(SWP_HIDEWINDOW | SWP_ASYNCWINDOWPOS | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER, None);
        let t = self.thread.load(SeqCst);
        if t != 0 {
            let _ = unsafe { PostThreadMessageW(t, WM_QUIT, WPARAM(0), LPARAM(0)) };
        }
    }
}

/// Make the window and have it drawn in. It comes into sight once that is done.
unsafe fn show(id: &GUID, path: &str, r: RECT, stop: &AtomicBool) -> Result<(HWND, IPreviewHandler)> {
    unsafe {
        register();
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let ex = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let host = CreateWindowExW(ex, CLASS, None, WS_POPUP | WS_CLIPCHILDREN, r.left, r.top, w, h, None, None, Some(GetModuleHandleW(None)?.into()), None)?;
        let made = (|| -> Result<IPreviewHandler> {
            let p: IPreviewHandler = guests::invite(id, || CoCreateInstance(id, None, CLSCTX_LOCAL_SERVER))?;
            hand_over(&p, path)?;
            p.SetWindow(host, &RECT { left: 0, top: 0, right: w, bottom: h })?;
            p.DoPreview()?;
            Ok(p)
        })();
        match made {
            Ok(p) if !stop.load(SeqCst) => {
                let round = DWMWCP_ROUNDSMALL;
                let _ = DwmSetWindowAttribute(host, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, size_of_val(&round) as u32);
                let _ = SetWindowPos(host, Some(HWND_TOPMOST), r.left, r.top, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                Ok((host, p))
            }
            made => {
                if let Ok(p) = &made {
                    let _ = p.Unload();
                }
                let _ = DestroyWindow(host);
                Err(made.err().unwrap_or_else(|| E_ABORT.into()))
            }
        }
    }
}
/// Give it the file the way it takes one: as a stream, which Explorer prefers too, as an item of the shell, or by its path.
fn hand_over(p: &IPreviewHandler, path: &str) -> Result<()> {
    let at = HSTRING::from(path);
    unsafe {
        if let Ok(i) = p.cast::<IInitializeWithStream>() {
            return i.Initialize(&SHCreateStreamOnFileEx(&at, (STGM_READ | STGM_SHARE_DENY_NONE).0, 0, false, None)?, STGM_READ.0);
        }
        if let Ok(i) = p.cast::<IInitializeWithItem>() {
            return i.Initialize(&SHCreateItemFromParsingName::<_, _, IShellItem>(&at, None)?, STGM_READ.0);
        }
        p.cast::<IInitializeWithFile>()?.Initialize(&at, STGM_READ.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_so_many_run_at_once() {
        let mut taken: Vec<Place> = (0..MOST).filter_map(|_| Place::take()).collect();
        assert_eq!(taken.len(), MOST);
        assert!(Place::take().is_none());
        taken.pop();
        assert!(Place::take().is_some(), "one that has ended makes room");
    }
    #[test]
    fn one_that_windows_does_not_know_is_not_used() {
        assert!(!runs_apart(&GUID::from_u128(0x1234)));
        assert_eq!(handler_for("smooth-has-no-such-ending"), None);
    }
    /// What there is on this PC: `cargo test -p smooth-extras what_shows_files_here -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn what_shows_files_here() {
        for e in ["docx", "xlsx", "pptx", "doc", "xls", "ppt", "rtf", "pdf", "ttf", "otf", "msg", "eml", "stl", "3mf", "glb", "svg", "md", "html", "zip", "psd", "txt", "mp4", "mp3", "odt"] {
            println!("{e:>6} {:?}", handler_for(e));
        }
    }
}
