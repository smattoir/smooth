//! A short-lived window over the virtual desktop. Only the selected rectangle is read,
//! after the window has gone. No hooks, temporary screenshots or clipboard writes.
use super::local;
use smooth_platform::image::Pixels;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Dwm::DwmFlush, Gdi::*},
        UI::{
            Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture, VK_ESCAPE},
            WindowsAndMessaging::*,
        },
    },
};

fn bounds(a: POINT, b: POINT) -> RECT {
    RECT { left: a.x.min(b.x), top: a.y.min(b.y), right: a.x.max(b.x), bottom: a.y.max(b.y) }
}

fn capture(dc: HDC, r: RECT) -> Result<Pixels> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w < 2 || h < 2 || w as i64 * h as i64 > 24_000_000 {
        return Err(Error::from(E_INVALIDARG));
    }
    let mut info =
        BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
    let mut bgra = vec![0; w as usize * h as usize * 4];
    unsafe {
        let copy = CreateCompatibleDC(Some(dc));
        if copy.is_invalid() {
            return Err(Error::from_thread());
        }
        let bitmap = CreateCompatibleBitmap(dc, w, h);
        if bitmap.is_invalid() {
            let e = Error::from_thread();
            let _ = DeleteDC(copy);
            return Err(e);
        }
        let old = SelectObject(copy, bitmap.into());
        let copied = BitBlt(copy, 0, 0, w, h, Some(dc), r.left, r.top, SRCCOPY | CAPTUREBLT);
        SelectObject(copy, old);
        let rows = GetDIBits(dc, bitmap, 0, h as u32, Some(bgra.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(copy);
        copied?;
        if rows != h {
            return Err(Error::from(E_FAIL));
        }
    }
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel[3] = 255
    }
    Ok(Pixels { w: w as u32, h: h as u32, bgra })
}

fn paint(hwnd: HWND, origin: POINT, start: Option<POINT>, end: POINT) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        let black = HBRUSH(GetStockObject(BLACK_BRUSH).0);
        let white = HBRUSH(GetStockObject(WHITE_BRUSH).0);
        FillRect(dc, &ps.rcPaint, black);
        if let Some(a) = start {
            let mut r = bounds(a, end);
            let _ = OffsetRect(&mut r, -origin.x, -origin.y);
            FillRect(dc, &r, white);
            let _ = InflateRect(&mut r, 2, 2);
            let edge = CreateSolidBrush(COLORREF(0x00ffd080));
            FrameRect(dc, &r, edge);
            let _ = InflateRect(&mut r, 1, 1);
            FrameRect(dc, &r, edge);
            let _ = DeleteObject(edge.into());
        } else {
            let text = local("Drag to select text   ·   Esc to cancel", "Sélectionnez le texte à la souris   ·   Échap pour annuler");
            let mut text: Vec<u16> = text.encode_utf16().collect();
            let mut r = RECT { left: 0, top: 0, right: GetSystemMetrics(SM_CXSCREEN), bottom: 72 };
            let _ = OffsetRect(&mut r, -origin.x, -origin.y);
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0x00feffff));
            DrawTextW(dc, &mut text, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn window_proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CANCELMODE | WM_DISPLAYCHANGE | WM_CLOSE => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(h, msg, w, l),
        }
    }
}

#[derive(Default)]
struct Selection {
    start: Option<POINT>,
    end: POINT,
}

enum Action {
    Begin,
    Redraw,
    Finish(Option<RECT>),
    Dispatch,
}

impl Selection {
    // MSG.pt is already in physical screen coordinates, even over another DPI.
    fn input(&mut self, m: &MSG, captured: bool) -> Action {
        if self.start.is_some() && !captured {
            return Action::Finish(None);
        }
        match m.message {
            WM_RBUTTONDOWN | WM_CLOSE | WM_CANCELMODE | WM_DISPLAYCHANGE | WM_CAPTURECHANGED => Action::Finish(None),
            WM_KEYDOWN if m.wParam.0 == VK_ESCAPE.0 as usize => Action::Finish(None),
            WM_LBUTTONDOWN => {
                self.start = Some(m.pt);
                self.end = m.pt;
                Action::Begin
            }
            WM_MOUSEMOVE if self.start.is_some() => {
                self.end = m.pt;
                Action::Redraw
            }
            WM_LBUTTONUP => Action::Finish(self.start.map(|a| bounds(a, m.pt)).filter(|r| r.right - r.left >= 2 && r.bottom - r.top >= 2)),
            _ => Action::Dispatch,
        }
    }
}

fn choose(hwnd: HWND, origin: POINT, cancel: &AtomicBool) -> Option<RECT> {
    unsafe {
        let mut selection = Selection::default();
        let mut m = MSG::default();
        if SetTimer(Some(hwnd), 1, 100, None) == 0 {
            return None;
        }
        if cancel.load(Ordering::Acquire) {
            return None;
        }
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = InvalidateRect(Some(hwnd), None, false);
        let _ = SetForegroundWindow(hwnd);
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if cancel.load(Ordering::Acquire) || GetForegroundWindow() != hwnd {
                return None;
            }
            if m.hwnd != hwnd {
                DispatchMessageW(&m);
                continue;
            }
            match selection.input(&m, GetCapture() == hwnd) {
                Action::Finish(result) => return result,
                action @ (Action::Begin | Action::Redraw) => {
                    if matches!(action, Action::Begin) {
                        SetCapture(hwnd);
                    }
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                Action::Dispatch if m.message == WM_PAINT => paint(hwnd, origin, selection.start, selection.end),
                Action::Dispatch => {
                    DispatchMessageW(&m);
                }
            }
        }
        None
    }
}

pub(super) fn area(cancel: &AtomicBool) -> Result<Option<Pixels>> {
    unsafe {
        let origin = POINT { x: GetSystemMetrics(SM_XVIRTUALSCREEN), y: GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let name = w!("Opaline.OCR.Region");
        let module = HINSTANCE(windows::Win32::System::LibraryLoader::GetModuleHandleW(None)?.0);
        let class = WNDCLASSW { hInstance: module, lpfnWndProc: Some(window_proc), hCursor: LoadCursorW(None, IDC_CROSS)?, lpszClassName: name, ..Default::default() };
        if RegisterClassW(&class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(Error::from_thread());
        }
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            name,
            w!("Opaline OCR"),
            WS_POPUP,
            origin.x,
            origin.y,
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
            None,
            None,
            Some(module),
            None,
        )?;
        let selection = SetLayeredWindowAttributes(hwnd, COLORREF(0x00ffffff), 120, LWA_COLORKEY | LWA_ALPHA).map(|_| choose(hwnd, origin, cancel));
        let _ = ReleaseCapture();
        DestroyWindow(hwnd)?;
        let Some(r) = selection? else { return Ok(None) };
        let _ = DwmFlush();
        if cancel.load(Ordering::Acquire) {
            return Ok(None);
        }
        let dc = GetDC(None);
        if dc.is_invalid() {
            return Err(Error::from_thread());
        }
        let result = capture(dc, r);
        ReleaseDC(None, dc);
        result.map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    #[test]
    fn cancelled_picker_releases_its_native_window_before_showing_it() {
        for _ in 0..2 {
            assert!(area(&AtomicBool::new(true)).unwrap().is_none());
        }
    }
    #[test]
    fn reversed_selection_spans_negative_desktop_coordinates() {
        let a = POINT { x: 12, y: 108 };
        let b = POINT { x: -1250, y: -4 };
        assert_eq!(bounds(a, b), bounds(b, a));
        assert_eq!(bounds(a, b), RECT { left: -1250, top: -4, right: 12, bottom: 108 });
        assert!(capture(HDC::default(), bounds(a, a)).is_err());
    }
    fn mouse(message: u32, x: i32, y: i32) -> MSG {
        MSG { message, pt: POINT { x, y }, ..Default::default() }
    }
    #[test]
    fn cross_monitor_drag_uses_the_release_point_and_aborts_on_capture_loss() {
        let mut drag = Selection::default();
        assert!(matches!(drag.input(&mouse(WM_LBUTTONUP, 10, 10), false), Action::Finish(None)));
        assert!(matches!(drag.input(&mouse(WM_LBUTTONDOWN, 2670, 680), false), Action::Begin));
        assert!(matches!(drag.input(&mouse(WM_MOUSEMOVE, 2400, 420), true), Action::Redraw));
        let up = mouse(WM_LBUTTONUP, -150, 300);
        assert!(matches!(drag.input(&up, true), Action::Finish(Some(RECT { left: -150, top: 300, right: 2670, bottom: 680 }))));
        assert!(matches!(drag.input(&up, false), Action::Finish(None)));
        assert!(matches!(drag.input(&mouse(WM_LBUTTONUP, 2669, 350), true), Action::Finish(None)));
        for message in [WM_KEYDOWN, WM_RBUTTONDOWN, WM_CLOSE, WM_CANCELMODE, WM_DISPLAYCHANGE, WM_CAPTURECHANGED] {
            let m = MSG { message, wParam: WPARAM(VK_ESCAPE.0 as usize), ..Default::default() };
            assert!(matches!(drag.input(&m, true), Action::Finish(None)));
        }
    }
    #[test]
    fn windows_ocr_reads_only_the_selected_memory_bitmap() {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
            let dc = CreateCompatibleDC(None);
            let bitmap = CreateBitmap(680, 160, 1, 1, None);
            let old = SelectObject(dc, bitmap.into());
            PatBlt(dc, 0, 0, 680, 160, WHITENESS).unwrap();
            let font = CreateFontW(-48, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, DEFAULT_QUALITY, 0, w!("Arial"));
            let previous = SelectObject(dc, font.into());
            assert!(TextOutW(dc, 12, 16, &"12345".encode_utf16().collect::<Vec<_>>()).as_bool());
            assert!(TextOutW(dc, 245, 30, &"67890".encode_utf16().collect::<Vec<_>>()).as_bool());
            let mut drag = Selection::default();
            drag.input(&mouse(WM_LBUTTONDOWN, 525, 110), false);
            let Action::Finish(Some(region)) = drag.input(&mouse(WM_LBUTTONUP, 200, 15), true) else { panic!("selection lost") };
            let pixels = capture(dc, region);
            SelectObject(dc, previous);
            SelectObject(dc, old);
            let _ = DeleteObject(font.into());
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(dc);
            let pixels = pixels.unwrap();
            assert_eq!((pixels.w, pixels.h), (325, 95));
            assert!(pixels.bgra.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
            let bytes = smooth_platform::image::png(&pixels).unwrap();
            if smooth_platform::ocr::ready() {
                let lines = smooth_platform::ocr::read_bytes(&bytes).unwrap();
                println!("Windows OCR: {:?}", lines);
                assert_eq!(lines.join("").replace(' ', ""), "67890");
            } else {
                println!("No OCR language installed. Checked region pixels only.");
            }
            CoUninitialize();
        }
    }
}
