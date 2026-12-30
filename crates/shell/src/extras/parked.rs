//! A panel in the middle of the screen that is not in use lies in a window of its own: it can be behind others, and Alt+Tab
//! finds it. What was on the glass moves there as it is and back again. This is a part of `overlay`, which owns the glass.
use super::*;
use smooth_platform::util::{hwnd, id};
use smooth_platform::{wins, Post};
use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

const CLASS: PCWSTR = w!("SmoothPanel");

/// What somebody did with the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Told {
    Wanted,
    Closed,
}
thread_local! {
    static TELL: RefCell<Option<Post<Told>>> = const { RefCell::new(None) };
}

/// A panel that has been put away.
pub struct Parked {
    pub what: What,
    pub monitor: isize,
    scale: f32,
    surface: Surface,
    pub window: Window,
    _target: DesktopWindowTarget,
}
/// There until this is dropped.
pub struct Window(isize);
impl Drop for Window {
    fn drop(&mut self) {
        win::destroy(self.0);
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let tell = |t| {
        if let Some(post) = TELL.with_borrow(|p| p.clone()) {
            post(t);
        }
    };
    match m {
        WM_ACTIVATE if w.0 & 0xffff != WA_INACTIVE as usize => tell(Told::Wanted),
        WM_CLOSE => {
            tell(Told::Closed);
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        _ => {}
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}
/// Not shown yet, and as large as what will be in it.
fn window(title: &str, x: i32, y: i32, w: i32, h: i32) -> Result<Window> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        // The number of the icon in `build.rs`.
        let icon = LoadIconW(Some(hi.into()), PCWSTR(1 as _)).unwrap_or_default();
        let cursor = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        // The second time it is there already.
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: CLASS, hIcon: icon, hCursor: cursor, ..Default::default() });
        let h = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW, CLASS, &HSTRING::from(title), WS_POPUP, x, y, w, h, None, None, Some(hi.into()), None)?;
        smooth_platform::util::see_behind(id(h));
        let on = BOOL(1);
        for what in [DWMWA_USE_HOSTBACKDROPBRUSH, DWMWA_TRANSITIONS_FORCEDISABLED] {
            let _ = DwmSetWindowAttribute(h, what, &on as *const _ as _, 4);
        }
        Ok(Window(id(h)))
    }
}
/// Right behind the window in front, or before all others if that is the desktop.
fn behind(h: isize, front: isize) {
    if matches!(wins::class(hwnd(front)).as_str(), "Progman" | "WorkerW") {
        let _ = unsafe { SetWindowPos(hwnd(h), Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
    } else {
        win::below(h, front);
    }
}

impl Overlay {
    /// Move what is in the middle of the screen into a window of its own.
    pub fn park(&mut self, title: &str, front: isize, tell: Post<Told>) -> Option<Parked> {
        let s = self.sheet.take()?;
        let _ = self.panels.Children().and_then(|c| c.Remove(&s.glass.root));
        let r = px(s.rect, self.scale);
        let window = window(title, self.m.x + r.x as i32, self.m.y + r.y as i32, r.w as i32, r.h as i32).ok()?;
        let fill = || -> Result<DesktopWindowTarget> {
            let c = &self.gfx.compositor;
            let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(window.0), false)? };
            // The glass knows its place on the screen.
            let desk = c.CreateContainerVisual()?;
            desk.SetOffset(Vector3 { X: -r.x, Y: -r.y, Z: 0.0 })?;
            desk.Children()?.InsertAtTop(&s.glass.root)?;
            target.SetRoot(&desk)?;
            Ok(target)
        };
        let target = fill().ok()?;
        TELL.set(Some(tell));
        behind(window.0, front);
        win::visible(window.0, true);
        Some(Parked { what: s.what.clone(), monitor: self.m.id, scale: self.scale, surface: s, window, _target: target })
    }
    /// Take it back as it was. `false`: this screen is another one by now, so it has to be made anew. The window is still
    /// there afterwards, because it is the one in front at the moment.
    pub fn unpark(&mut self, st: &State, motion: Motion, p: Parked) -> (Window, bool) {
        let Parked { monitor, scale, mut surface, window, _target, .. } = p;
        if monitor != self.m.id || scale != self.scale {
            return (window, false);
        }
        if let Some(old) = self.sheet.take() {
            let _ = old.glass.pop_out(motion.popover().mul_f32(0.8));
            self.leaving.push((old, None));
        }
        let mut take = || -> Result<()> {
            surface.glass.root.Parent()?.Children()?.Remove(&surface.glass.root)?;
            // Colours or words may be others by now.
            let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
            surface.redo(&cx, &self.style)?;
            self.panels.Children()?.InsertAtTop(&surface.glass.root)
        };
        let done = take().is_ok();
        if done {
            self.sheet = Some(surface);
        }
        (window, done)
    }
}
