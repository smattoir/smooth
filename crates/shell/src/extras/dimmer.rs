//! A faint, input-free veil over visible inactive application windows.
//! `sync` is driven by the shell's existing foreground/screen refresh; there is no timer or hook.
use smooth_platform::wins;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::*;

const ALPHA: u8 = 30;
const MIN_INTERVAL: Duration = Duration::from_millis(100);

type Box = (i32, i32, i32, i32);

#[derive(Clone, PartialEq, Eq)]
struct Scene {
    front: isize,
    screen: Box,
    // Back to front: an application adds its area, a protected window removes it.
    layers: Vec<(bool, Box)>,
}

fn rect(h: HWND) -> Option<Box> {
    let mut r = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, std::mem::size_of::<RECT>() as u32).is_err() {
            GetWindowRect(h, &mut r).ok()?;
        }
    }
    (r.right > r.left && r.bottom > r.top).then_some((r.left, r.top, r.right, r.bottom))
}

fn cloaked(h: HWND) -> bool {
    let mut value = 0u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut value as *mut _ as _, 4).is_err() || value != 0 }
}

fn shown(h: HWND) -> bool {
    unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() && !cloaked(h) }
}

fn screen() -> Option<Box> {
    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        (w > 0 && h > 0).then_some((x, y, x + w, y + h))
    }
}

fn intersect(a: Box, b: Box) -> Option<Box> {
    let r = (a.0.max(b.0), a.1.max(b.1), a.2.min(b.2), a.3.min(b.3));
    (r.2 > r.0 && r.3 > r.1).then_some(r)
}

fn system_window(h: HWND) -> bool {
    matches!(wins::class(h).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Shell_SystemDialogProxy")
}

fn capture(front: HWND, area: Box, veil: Option<HWND>) -> Option<Scene> {
    let own = unsafe { GetCurrentProcessId() };
    if front.is_invalid() || !shown(front) || !wins::stays(front.0 as isize) || wins::pid(front) == own {
        return None;
    }
    // A topmost app can place a normal veil in a different z-order band. Avoid that case.
    if WINDOW_EX_STYLE(unsafe { GetWindowLongW(front, GWL_EXSTYLE) } as u32).contains(WS_EX_TOPMOST) {
        return None;
    }
    let front_pid = wins::pid(front);
    let mut scene = Scene { front: front.0 as isize, screen: area, layers: Vec::new() };
    let mut apps = 0;
    for h in wins::all().into_iter().rev() {
        if h == front || Some(h) == veil || !shown(h) {
            continue;
        }
        if matches!(wins::class(h).as_str(), "Progman" | "WorkerW") {
            continue;
        }
        let pid = wins::pid(h);
        // Our bar is a transparent monitor-sized window, not a protected rectangle.
        if pid == own {
            continue;
        }
        let topmost = WINDOW_EX_STYLE(unsafe { GetWindowLongW(h, GWL_EXSTYLE) } as u32).contains(WS_EX_TOPMOST);
        let app = pid != 0 && pid != front_pid && !topmost && !system_window(h) && wins::stays(h.0 as isize);
        if let Some(r) = rect(h).and_then(|r| intersect(r, area)) {
            scene.layers.push((app, r));
            if app {
                apps += 1;
            }
        }
    }
    if let Some(r) = rect(front).and_then(|r| intersect(r, area)) {
        scene.layers.push((false, r));
    }
    (apps > 0).then_some(scene)
}

unsafe extern "system" fn proc(h: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as _),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as _),
        _ => unsafe { DefWindowProcW(h, message, w, l) },
    }
}

fn create() -> Option<HWND> {
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        let class = w!("SmoothInactiveDimmer");
        let brush = HBRUSH(GetStockObject(BLACK_BRUSH).0);
        // A previous Dimmer instance may already have registered this process-local class.
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module.into(), lpszClassName: class, hbrBackground: brush, ..Default::default() });
        let h = CreateWindowExW(WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, class, w!(""), WS_POPUP, 0, 0, 1, 1, None, None, Some(module.into()), None).ok()?;
        if SetLayeredWindowAttributes(h, COLORREF(0), ALPHA, LWA_ALPHA).is_err() {
            let _ = DestroyWindow(h);
            return None;
        }
        Some(h)
    }
}

/// Replay the visible stack into a region. On success Windows owns the region.
fn apply_region(h: HWND, scene: &Scene) -> bool {
    unsafe {
        let region = CreateRectRgn(0, 0, 0, 0);
        if region.is_invalid() {
            return false;
        }
        let origin = (scene.screen.0, scene.screen.1);
        let mut ok = true;
        for &(add, (left, top, right, bottom)) in &scene.layers {
            let part = CreateRectRgn(left - origin.0, top - origin.1, right - origin.0, bottom - origin.1);
            if part.is_invalid() {
                ok = false;
                break;
            }
            ok = CombineRgn(Some(region), Some(region), Some(part), if add { RGN_OR } else { RGN_DIFF }) != RGN_ERROR;
            let _ = DeleteObject(HGDIOBJ(part.0));
            if !ok {
                break;
            }
        }
        if ok {
            ok = SetWindowRgn(h, Some(region), true) != 0;
        }
        if !ok {
            let _ = DeleteObject(HGDIOBJ(region.0));
        }
        ok
    }
}

#[derive(Default)]
pub struct Dimmer {
    window: Option<HWND>,
    scene: Option<Scene>,
    last: Option<Instant>,
}

impl Dimmer {
    /// Call on foreground/screen changes and refresh. `false` immediately hides the veil.
    pub fn sync(&mut self, enabled: bool) {
        if !enabled {
            if let Some(h) = self.window.filter(|_| self.scene.is_some()) {
                unsafe {
                    let _ = ShowWindow(h, SW_HIDE);
                }
            }
            self.scene = None;
            self.last = None;
            return;
        }
        let front = unsafe { GetForegroundWindow() };
        let Some(area) = screen() else {
            self.sync(false);
            return;
        };
        if self.scene.as_ref().is_some_and(|s| s.front == front.0 as isize && s.screen == area) && self.last.is_some_and(|t| t.elapsed() < MIN_INTERVAL) {
            return;
        }
        self.last = Some(Instant::now());
        let Some(next) = capture(front, area, self.window) else {
            self.sync(false);
            return;
        };
        if unsafe { GetForegroundWindow() } != front {
            self.sync(false);
            return;
        }
        let h = match self.window {
            Some(h) => h,
            None => match create() {
                Some(h) => {
                    self.window = Some(h);
                    h
                }
                None => return,
            },
        };
        let changed = self.scene.as_ref() != Some(&next);
        if changed && !apply_region(h, &next) {
            self.sync(false);
            return;
        }
        let above = unsafe { GetWindow(h, GW_HWNDPREV).ok() };
        if changed || above != Some(front) {
            let (x, y, right, bottom) = area;
            let flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW | if changed { SET_WINDOW_POS_FLAGS(0) } else { SWP_NOMOVE | SWP_NOSIZE };
            if unsafe { SetWindowPos(h, Some(front), x, y, right - x, bottom - y, flags) }.is_err() {
                self.sync(false);
                return;
            }
        }
        self.scene = Some(next);
    }
}

impl Drop for Dimmer {
    fn drop(&mut self) {
        if let Some(h) = self.window.take() {
            unsafe {
                let _ = DestroyWindow(h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intersection_is_strict_and_clipped() {
        assert_eq!(intersect((0, 0, 10, 10), (5, -2, 20, 7)), Some((5, 0, 10, 7)));
        assert_eq!(intersect((0, 0, 10, 10), (10, 0, 20, 10)), None);
    }
}
