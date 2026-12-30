//! The file that is chosen in a window of Explorer or on the desktop.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
use smooth_platform::util::{hwnd, take};
use windows::core::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::FindWindowExW;

/// More than this at once is not looked through for the one with the frame.
const MANY: u32 = 200;

/// The path of what is chosen in `explorer`. Of several it is the one with the frame around it, which is where the arrow keys are.
pub fn chosen(explorer: isize) -> Option<String> {
    unsafe {
        let view: IFolderView = browser(explorer).ok()?.QueryActiveShellView().ok()?.cast().ok()?;
        // Fails when nothing is chosen.
        let all: IShellItemArray = view.Items(SVGIO_SELECTION).ok()?;
        let n = all.GetCount().ok()?;
        if n == 0 {
            return None;
        }
        let path = |i: &IShellItem| i.GetDisplayName(SIGDN_FILESYSPATH).map(take).ok().filter(|p| !p.is_empty());
        if n > 1 {
            let framed = view.cast::<IFolderView2>().and_then(|v| v.GetItem::<IShellItem>(v.GetFocusedItem()?)).ok().and_then(|i| path(&i));
            let is_chosen = |p: &String| (0..n.min(MANY)).any(|i| all.GetItemAt(i).ok().and_then(|i| path(&i)).as_ref() == Some(p));
            if let Some(p) = framed.filter(is_chosen) {
                return Some(p);
            }
        }
        path(&all.GetItemAt(0).ok()?)
    }
}

/// All that is chosen there, in the order in which it is shown. Not more than a few hundred.
pub fn all(explorer: isize) -> Vec<String> {
    let read = || unsafe {
        let view: IFolderView = browser(explorer)?.QueryActiveShellView()?.cast()?;
        let all: IShellItemArray = view.Items(_SVGIO(SVGIO_SELECTION.0 | SVGIO_FLAG_VIEWORDER.0))?;
        let paths = (0..all.GetCount()?.min(500)).filter_map(|i| all.GetItemAt(i).and_then(|i| i.GetDisplayName(SIGDN_FILESYSPATH)).map(take).ok());
        Result::Ok(paths.filter(|p| !p.is_empty()).collect())
    };
    read().unwrap_or_default()
}

/// The folders that are open, once for each tab.
pub fn folders(most: usize) -> Vec<String> {
    let read = || unsafe {
        let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let place = |i: i32| {
            let view: IFolderView = top(&all.Item(&VARIANT::from(i))?)?.QueryActiveShellView()?.cast()?;
            view.GetFolder::<IShellItem>()?.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).map(take)
        };
        Result::Ok((0..all.Count()?).filter_map(|i| place(i).ok()).take(most).collect())
    };
    read().unwrap_or_default()
}

fn top(window: &IDispatch) -> Result<IShellBrowser> {
    unsafe { window.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser) }
}
fn browser(explorer: isize) -> Result<IShellBrowser> {
    unsafe {
        let all: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        // A window of Explorer is there once for each of its tabs. The one in front is the first among its children.
        let tab = FindWindowExW(Some(hwnd(explorer)), None, w!("ShellTabWindowClass"), None).ok();
        for i in 0..all.Count()? {
            let Ok(window) = all.Item(&VARIANT::from(i)) else { continue };
            if !window.cast::<IWebBrowserApp>().and_then(|b| b.HWND()).is_ok_and(|h| h.0 == explorer) {
                continue;
            }
            let Ok(b) = top(&window) else { continue };
            if tab.is_none() || b.GetWindow().ok() == tab {
                return Ok(b);
            }
        }
        let mut h = 0;
        top(&all.FindWindowSW(&VARIANT::from(CSIDL_DESKTOP as i32), &VARIANT::default(), SWC_DESKTOP, &mut h, SWFO_NEEDDISPATCH)?)
    }
}
