//! Opt-in Windows checks. Only operate on our own windows on a fresh, non-input desktop.
use super::*;
use windows::Win32::System::Com::CoCreateGuid;
use windows::Win32::System::StationsAndDesktops::*;

#[test]
#[ignore = "requires an interactive Windows session with at least two monitors"]
fn workspace_and_shelf_on_isolated_desktop() {
    let name = HSTRING::from(format!("SmoothTest-{:?}", unsafe { CoCreateGuid() }.unwrap()));
    // No DESKTOP_SWITCHDESKTOP permission. Keep the handle alive until the UI thread exits,
    // including on a failed assertion, so all of its windows are gone before CloseDesktop.
    let access = DESKTOP_CREATEWINDOW.0 | DESKTOP_READOBJECTS.0 | DESKTOP_WRITEOBJECTS.0;
    let desktop = unsafe { CreateDesktopW(&name, None, None, Default::default(), access, None) }.unwrap();
    let handle = desktop.0 as usize;
    let result = std::thread::Builder::new()
        .spawn(move || {
            unsafe {
                let desk = HDESK(handle as _);
                assert_ne!(GetThreadDesktop(GetCurrentThreadId()).unwrap(), desk);
                SetThreadDesktop(desk).unwrap();
                assert_eq!(GetThreadDesktop(GetCurrentThreadId()).unwrap(), desk);
                assert!(!SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).0.is_null());
            }
            exercise_windows();
        })
        .map(|thread| thread.join());
    unsafe { CloseDesktop(desktop) }.unwrap();
    result.unwrap().unwrap();
}

struct TestWindow(HWND);

impl Drop for TestWindow {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

impl TestWindow {
    fn new(area: Rect) -> Self {
        let pos = fitted(area, [0.12, 0.18, 0.43, 0.46]);
        let window = Self(unsafe {
            CreateWindowExW(WS_EX_APPWINDOW, w!("STATIC"), w!("Smooth test"), WS_OVERLAPPEDWINDOW, pos.x as i32, pos.y as i32, pos.w as i32, pos.h as i32, None, None, None, None).unwrap()
        });
        assert_eq!(pid(window.0), std::process::id());
        let _ = unsafe { ShowWindow(window.0, SW_SHOWNOACTIVATE) };
        window
    }

    fn bounds(&self) -> RECT {
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.0, &mut r) }.unwrap();
        r
    }
}

// ShowWindowAsync queues work on this thread. Pump only this desktop's test thread.
fn until(what: &str, ready: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let mut msg = MSG::default();
        unsafe {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        if ready() {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn exercise_windows() {
    let screens = crate::util::monitors();
    assert!(screens.len() >= 2, "need at least two monitors");
    let process = std::process::id();
    let mut saved = Vec::new();
    for screen in &screens {
        let area = work_area(HMONITOR(screen.id as _)).unwrap();
        let window = TestWindow::new(area);
        let h = id(window.0);
        let (monitor, bounds, maximized) = workspace_bounds(h).unwrap();
        assert_eq!(monitor, screen.id);
        assert!(!maximized);
        let original = window.bounds();
        println!("{}x{} dpi={} original={original:?}", screen.w, screen.h, unsafe { GetDpiForWindow(window.0) });
        saved.push((window, original, monitor, bounds));
    }
    // Displace every window before restoring any of them, including across DPI boundaries.
    for (i, (window, _, monitor, bounds)) in saved.iter().enumerate() {
        let h = id(window.0);
        let next = screens[(i + 1) % screens.len()].id;
        let area = work_area(HMONITOR(next as _)).unwrap();
        unsafe {
            SetWindowPos(window.0, None, area.x as i32 + 20, area.y as i32 + 20, 380, 240, SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
        }
        assert_eq!(monitor_of(h), next);
        let moved = window.bounds();
        assert!(!restore_workspace(h, 0, *monitor, *bounds, false));
        assert!(!restore_workspace(h, process, *monitor, [f32::NAN; 4], false));
        assert_eq!(window.bounds(), moved);
    }
    for (window, _, monitor, bounds) in &saved {
        assert!(restore_workspace(id(window.0), process, *monitor, *bounds, false));
    }
    for (window, original, monitor, _) in &saved {
        let h = id(window.0);
        assert_eq!(monitor_of(h), *monitor);
        assert_eq!(window.bounds(), *original);
        minimize(h);
        until("minimize", || minimized(h));
        assert!(workspace_bounds(h).is_none());
    }
    for (window, original, monitor, _) in &saved {
        let h = id(window.0);
        restore_minimized(h);
        until("restore", || !minimized(h));
        assert_eq!(monitor_of(h), *monitor);
        assert_eq!(window.bounds(), *original);

        // A maximized window also carries its normal rectangle through both operations.
        let _ = unsafe { ShowWindow(window.0, SW_MAXIMIZE) };
        let (screen, normal, maximized) = workspace_bounds(h).unwrap();
        assert!(maximized);
        assert_eq!(screen, *monitor);
        let _ = unsafe { ShowWindow(window.0, SW_RESTORE) };
        assert!(restore_workspace(h, process, screen, normal, maximized));
        until("maximize", || unsafe { IsZoomed(window.0).as_bool() });
        minimize(h);
        until("minimize maximized", || minimized(h));
        restore_minimized(h);
        until("restore maximized", || !minimized(h) && unsafe { IsZoomed(window.0).as_bool() });
        assert_eq!(monitor_of(h), *monitor);
        let _ = unsafe { ShowWindow(window.0, SW_RESTORE) };
        assert_eq!(window.bounds(), *original);
    }
    for (window, _, _, _) in saved {
        let h = id(window.0);
        drop(window);
        assert!(!exists(h));
    }
}
