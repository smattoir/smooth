//! Optional, in-process still screensaver. Windows remains responsible for sleep and sign-in.
use smooth_core::date::{self, Date};
use smooth_extras::kept::rest::{Composition, Screensaver};
use smooth_platform::{image::Pixels, util};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};
use windows::core::{w, Result};
use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::*;

const IDLE: u32 = 300;
const CLASS: windows::core::PCWSTR = w!("SmoothOpalineStillRest");
type Ready = (u64, usize, Option<Vec<(util::Monitor, Pixels)>>, Vec<usize>);

#[cfg(test)]
thread_local! {
    static TEST_IDLE_SECONDS: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
}

struct Frame {
    image: Pixels,
    clock: Vec<u16>,
    date: Vec<u16>,
    week: Vec<u16>,
    motion: bool,
    began: Instant,
    last_crop: (i32, i32),
}

pub struct Saver {
    settings: Option<Screensaver>,
    started: Instant,
    unlocked: bool,
    revision: Arc<AtomicU64>,
    pending: Option<mpsc::Receiver<Ready>>,
    screens: Vec<(util::Monitor, HWND)>,
    minute: i64,
    last_idle: Option<u32>,
    next: Option<Instant>,
    selected: usize,
    attempted: usize,
    failed: Vec<usize>,
    rotation: Option<Instant>,
    display_check: Instant,
}

impl Saver {
    pub fn new() -> Self {
        Self {
            settings: None,
            started: Instant::now(),
            unlocked: true,
            revision: Arc::new(AtomicU64::new(0)),
            pending: None,
            screens: vec![],
            minute: -1,
            last_idle: None,
            next: None,
            selected: 0,
            attempted: 0,
            failed: Vec::new(),
            rotation: None,
            display_check: Instant::now(),
        }
    }

    pub fn session(&mut self, unlocked: bool) {
        self.unlocked = unlocked;
        self.stop();
    }

    pub fn stop(&mut self) {
        self.revision.fetch_add(1, Ordering::Relaxed);
        self.pending = None;
        for (_, h) in self.screens.drain(..) {
            unsafe {
                let _ = DestroyWindow(h);
            }
        }
        self.started = Instant::now();
        self.selected = 0;
        self.attempted = 0;
        self.failed.clear();
        self.rotation = None;
        self.next = Some(Instant::now());
    }

    pub fn due(&self, settings: &Screensaver) -> bool {
        self.settings.as_ref() != Some(settings) || self.next.is_some_and(|when| when <= Instant::now())
    }

    pub fn next(&self) -> Option<Instant> {
        self.next
    }

    /// Poll slowly while waiting for idle, quickly only while visible or preparing.
    pub fn poll(&mut self, settings: &Screensaver, safe: bool, motion: bool, host: isize) -> Option<Instant> {
        let next = self.poll_now(settings, safe, motion, host);
        self.next = next;
        next
    }

    fn poll_now(&mut self, settings: &Screensaver, safe: bool, motion: bool, host: isize) -> Option<Instant> {
        if self.settings.as_ref() != Some(settings) {
            self.stop();
            self.settings = Some(settings.clone());
        }
        if !eligible(settings, safe, self.unlocked) {
            if self.pending.is_some() || !self.screens.is_empty() {
                self.stop();
            }
            return settings.enabled.then(|| Instant::now() + Duration::from_secs(1));
        }
        let Some(idle) = idle_seconds() else {
            self.stop();
            return Some(Instant::now() + Duration::from_secs(1));
        };
        if input_since(self.last_idle, idle) {
            self.started = Instant::now();
            self.failed.clear();
        }
        self.last_idle = Some(idle);
        if idle < IDLE {
            if self.pending.is_some() || !self.screens.is_empty() {
                self.stop();
            }
            return Some(Instant::now() + Duration::from_secs(1));
        }
        if !self.screens.is_empty() {
            if self.display_check.elapsed() >= Duration::from_secs(5) {
                self.display_check = Instant::now();
                let displays = util::monitors();
                if self.screens.iter().map(|(m, _)| m).ne(displays.iter()) {
                    self.stop();
                    return Some(Instant::now() + Duration::from_secs(1));
                }
            }
            let minute = util::local_now().div_euclid(60);
            if self.minute != minute {
                self.minute = minute;
                for (_, h) in &self.screens {
                    unsafe {
                        if let Some(frame) = (GetWindowLongPtrW(*h, GWLP_USERDATA) as *mut Frame).as_mut() {
                            frame.labels(settings);
                        }
                        let _ = InvalidateRect(Some(*h), None, false);
                    }
                }
            }
            for (_, h) in &self.screens {
                unsafe {
                    if let Some(frame) = (GetWindowLongPtrW(*h, GWLP_USERDATA) as *mut Frame).as_mut().filter(|frame| frame.motion != motion) {
                        frame.motion = motion;
                        if motion {
                            SetTimer(Some(*h), 1, 100, None);
                        } else {
                            let _ = KillTimer(Some(*h), 1);
                        }
                        let _ = InvalidateRect(Some(*h), None, false);
                    }
                }
            }
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok((revision, index, pictures, failed)) => {
                    self.pending = None;
                    if revision == self.revision.load(Ordering::Relaxed) && idle_seconds().is_some_and(|idle| ready(idle, self.started.elapsed())) {
                        for item in failed {
                            if !self.failed.contains(&item) {
                                self.failed.push(item);
                            }
                        }
                        if let Some(pictures) = pictures {
                            let displays = util::monitors();
                            if pictures.iter().map(|(m, _)| m).eq(displays.iter()) {
                                if self.screens.is_empty() {
                                    if self.show(pictures, settings, motion).is_err() {
                                        self.stop();
                                    } else {
                                        self.selected = index;
                                        self.rotation = rotation_delay(settings).map(|d| Instant::now() + d);
                                    }
                                } else {
                                    for ((_, h), (_, image)) in self.screens.iter().zip(pictures) {
                                        unsafe {
                                            if let Some(frame) = (GetWindowLongPtrW(*h, GWLP_USERDATA) as *mut Frame).as_mut() {
                                                frame.image = image;
                                                frame.began = Instant::now();
                                                let _ = InvalidateRect(Some(*h), None, false);
                                            }
                                        }
                                    }
                                    self.selected = index;
                                    self.rotation = rotation_delay(settings).map(|d| Instant::now() + d);
                                }
                            }
                        } else if self.screens.is_empty() {
                            self.started = Instant::now();
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.pending = None;
                    if self.screens.is_empty() {
                        self.started = Instant::now();
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
            return Some(Instant::now() + Duration::from_millis(100));
        }
        if !self.screens.is_empty() {
            if self.rotation.is_some_and(|when| when <= Instant::now()) {
                self.rotation = rotation_delay(settings).map(|d| Instant::now() + d);
                if let Some(index) = next_composition(settings, self.attempted, self.selected, &self.failed) {
                    self.attempted = index;
                    let displays = self.screens.iter().map(|(m, _)| m.clone()).collect();
                    self.prepare(settings, index, displays, host);
                } else {
                    self.rotation = None;
                }
            }
            return Some(Instant::now() + Duration::from_millis(250));
        }
        if ready(idle, self.started.elapsed()) {
            if initial_candidates(settings, &self.failed).is_empty() {
                return Some(Instant::now() + Duration::from_secs(60));
            }
            let displays = util::monitors();
            if valid_displays(&displays) {
                self.prepare(settings, 0, displays, host);
            }
        }
        Some(Instant::now() + Duration::from_secs(1))
    }

    fn prepare(&mut self, settings: &Screensaver, index: usize, displays: Vec<util::Monitor>, host: isize) {
        let revision = self.revision.load(Ordering::Relaxed);
        let generation = self.revision.clone();
        let candidates: Vec<_> = if self.screens.is_empty() {
            initial_candidates(settings, &self.failed).into_iter().map(|i| (i, composition(settings, i).clone())).collect()
        } else {
            vec![(index, composition(settings, index).clone())]
        };
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        std::thread::spawn(move || {
            // Resolve the editor's stable display keys before decoding any candidate.
            let display_keys = crate::state::Display::list(&displays, &util::monitor_names());
            let com = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
            let mut found = None;
            let mut failed = Vec::new();
            if com {
                for (candidate, composition) in candidates {
                    let mut pictures = Vec::new();
                    for (monitor, display) in displays.iter().zip(&display_keys) {
                        if generation.load(Ordering::Relaxed) != revision {
                            break;
                        }
                        let size = (monitor.w as u32, monitor.h as u32);
                        match smooth_extras::walls::rest::render(&composition.for_display(&display.key), size, false) {
                            Ok(pixels) => pictures.push((monitor.clone(), pixels)),
                            Err(_) => break,
                        }
                    }
                    if pictures.len() == displays.len() {
                        found = Some((candidate, pictures));
                        break;
                    }
                    failed.push(candidate);
                }
            }
            if generation.load(Ordering::Relaxed) == revision {
                let (index, pictures) = found.map_or((index, None), |(i, pictures)| (i, Some(pictures)));
                let _ = tx.send((revision, index, pictures, failed));
                crate::win::nudge(host);
            }
            if com {
                unsafe { CoUninitialize() };
            }
        });
    }

    fn show(&mut self, pictures: Vec<(util::Monitor, Pixels)>, settings: &Screensaver, motion: bool) -> Result<()> {
        let result = self.show_inner(pictures, settings, motion);
        if result.is_err() {
            self.stop();
        }
        result
    }

    fn show_inner(&mut self, pictures: Vec<(util::Monitor, Pixels)>, settings: &Screensaver, motion: bool) -> Result<()> {
        let module = unsafe { GetModuleHandleW(None)? };
        let class = WNDCLASSW { lpfnWndProc: Some(procedure), hInstance: module.into(), lpszClassName: CLASS, ..Default::default() };
        unsafe {
            RegisterClassW(&class);
        }
        for (monitor, image) in pictures {
            let h = unsafe {
                CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                    CLASS,
                    w!(""),
                    WS_POPUP,
                    monitor.x,
                    monitor.y,
                    monitor.w,
                    monitor.h,
                    None,
                    None,
                    Some(module.into()),
                    None,
                )?
            };
            let mut frame = Box::new(Frame { image, clock: Vec::new(), date: Vec::new(), week: Vec::new(), motion, began: Instant::now(), last_crop: (-1, -1) });
            frame.labels(settings);
            unsafe {
                SetWindowLongPtrW(h, GWLP_USERDATA, Box::into_raw(frame) as isize);
                self.screens.push((monitor, h));
                let _ = SetPropW(h, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
                SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA)?;
                let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
                if motion {
                    SetTimer(Some(h), 1, 100, None);
                }
                let _ = InvalidateRect(Some(h), None, false);
            }
        }
        self.minute = util::local_now().div_euclid(60);
        self.display_check = Instant::now();
        Ok(())
    }
}

fn eligible(settings: &Screensaver, safe: bool, unlocked: bool) -> bool {
    settings.enabled && safe && unlocked && (settings.composition.complete() || rotation_delay(settings).is_some() && settings.playlist.iter().any(Composition::complete))
}

fn valid_displays(displays: &[util::Monitor]) -> bool {
    !displays.is_empty() && displays.iter().all(|m| valid_size(m.w, m.h)) && displays.iter().map(|m| i64::from(m.w) * i64::from(m.h)).sum::<i64>() <= 25_000_000
}

fn valid_size(w: i32, h: i32) -> bool {
    w > 0 && h > 0 && w.max(h) <= 7680 && w.min(h) <= 4320
}

fn composition(settings: &Screensaver, index: usize) -> &Composition {
    if index == 0 {
        &settings.composition
    } else {
        &settings.playlist[index - 1]
    }
}

fn initial_candidates(settings: &Screensaver, failed: &[usize]) -> Vec<usize> {
    let end = if rotation_delay(settings).is_some() { settings.playlist.len() } else { 0 };
    (0..=end).filter(|&i| composition(settings, i).complete() && !failed.contains(&i)).collect()
}

fn rotation_delay(settings: &Screensaver) -> Option<Duration> {
    (settings.interval_minutes > 0 && !settings.playlist.is_empty()).then(|| Duration::from_secs(u64::from(settings.interval_minutes) * 60))
}

fn next_composition(settings: &Screensaver, attempted: usize, selected: usize, failed: &[usize]) -> Option<usize> {
    let len = settings.playlist.len() + 1;
    if len < 2 {
        return None;
    }
    let available: Vec<_> = (1..len).map(|offset| (attempted + offset) % len).filter(|&i| i != selected && !failed.contains(&i) && composition(settings, i).complete()).collect();
    if available.is_empty() {
        return None;
    }
    if settings.shuffle {
        let seed = util::random_id().unwrap_or(0) as usize;
        Some(available[seed % available.len()])
    } else {
        available.first().copied()
    }
}

impl Frame {
    fn labels(&mut self, settings: &Screensaver) {
        let now = util::local_now();
        self.clock = if settings.show_clock { date::clock(date::minutes(now), util::system_look().h24).encode_utf16().collect() } else { Vec::new() };
        self.date = if settings.show_date { util::short_date(Date::of(now)).encode_utf16().collect() } else { Vec::new() };
        let label = if smooth_core::i18n::language_code() == "fr" { "Semaine ISO" } else { "ISO week" };
        self.week = if settings.show_week { format!("{} {:02}", label, Date::of(now).iso_week()).encode_utf16().collect() } else { Vec::new() };
    }

    fn crop(&self) -> (i32, i32) {
        if !self.motion {
            return (0, 0);
        }
        let phase = (self.began.elapsed().as_millis() % 160_000) as i32;
        let travel = if phase < 80_000 { phase } else { 160_000 - phase };
        ((self.image.w as i32 / 50).max(1) * travel / 80_000, (self.image.h as i32 / 50).max(1) * travel / 80_000)
    }
}

fn input_since(previous: Option<u32>, idle: u32) -> bool {
    previous.is_some_and(|last| idle < last)
}

fn ready(idle: u32, since_start: Duration) -> bool {
    idle >= IDLE && since_start >= Duration::from_secs(IDLE.into())
}

fn idle_seconds() -> Option<u32> {
    #[cfg(test)]
    if let Some(idle) = TEST_IDLE_SECONDS.with(std::cell::Cell::get) {
        return Some(idle);
    }
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { GetLastInputInfo(&mut info).as_bool().then(|| GetTickCount().wrapping_sub(info.dwTime) / 1000) }
}

unsafe extern "system" fn procedure(h: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_NCHITTEST => return LRESULT(HTCLIENT as isize),
            // Eat the first waking click; it must not activate a control hidden behind the still.
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATEANDEAT as isize),
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_MOUSEWHEEL | WM_MOUSEHWHEEL => return LRESULT(0),
            WM_TIMER => {
                if (GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Frame).as_ref().is_some_and(|frame| frame.motion && frame.crop() != frame.last_crop) {
                    let _ = InvalidateRect(Some(h), None, false);
                }
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Frame;
                if let Some(frame) = ptr.as_mut() {
                    paint(dc, frame);
                }
                let _ = EndPaint(h, &ps);
                return LRESULT(0);
            }
            WM_NCDESTROY => {
                let _ = KillTimer(Some(h), 1);
                let ptr = SetWindowLongPtrW(h, GWLP_USERDATA, 0) as *mut Frame;
                if !ptr.is_null() {
                    drop(Box::from_raw(ptr));
                }
            }
            _ => {}
        }
        DefWindowProcW(h, message, w, l)
    }
}

unsafe fn paint(dc: HDC, frame: &mut Frame) {
    unsafe {
        let image = &frame.image;
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = image.w as i32;
        info.bmiHeader.biHeight = -(image.h as i32);
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB.0;
        let inset_x = if frame.motion { (image.w as i32 / 50).max(1) } else { 0 };
        let inset_y = if frame.motion { (image.h as i32 / 50).max(1) } else { 0 };
        let (x, y) = frame.crop();
        frame.last_crop = (x, y);
        StretchDIBits(dc, 0, 0, image.w as i32, image.h as i32, x, y, image.w as i32 - inset_x, image.h as i32 - inset_y, Some(image.bgra.as_ptr().cast()), &info, DIB_RGB_COLORS, SRCCOPY);
        SetBkMode(dc, TRANSPARENT);
        let clock_size = (image.h as i32 / 10).clamp(32, 112);
        let font = CreateFontW(clock_size, 0, 0, 0, 500, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        let old = SelectObject(dc, font.into());
        let center = image.h as i32 / 2;
        if !frame.clock.is_empty() {
            let mut rect = RECT { left: 0, top: center - clock_size - 10, right: image.w as i32, bottom: center + 10 };
            SetTextColor(dc, COLORREF(0x00101010));
            let mut shadow = RECT { left: 2, top: rect.top + 2, right: rect.right + 2, bottom: rect.bottom + 2 };
            DrawTextW(dc, &mut frame.clock, &mut shadow, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SetTextColor(dc, COLORREF(0x00ffffff));
            DrawTextW(dc, &mut frame.clock, &mut rect, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        }
        SelectObject(dc, old);
        let _ = DeleteObject(font.into());
        if !frame.date.is_empty() || !frame.week.is_empty() {
            let date_size = (image.h as i32 / 24).clamp(18, 50);
            let font = CreateFontW(date_size, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
            let old = SelectObject(dc, font.into());
            let top = if !frame.clock.is_empty() { center + 16 } else { center - date_size / 2 };
            if !frame.date.is_empty() {
                let mut rect = RECT { left: 0, top, right: image.w as i32, bottom: top + date_size + 12 };
                SetTextColor(dc, COLORREF(0x00101010));
                let mut shadow = RECT { left: 2, top: rect.top + 2, right: rect.right + 2, bottom: rect.bottom + 2 };
                DrawTextW(dc, &mut frame.date, &mut shadow, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                SetTextColor(dc, COLORREF(0x00ffffff));
                DrawTextW(dc, &mut frame.date, &mut rect, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
            if !frame.week.is_empty() {
                let week_top = if frame.date.is_empty() { top } else { top + date_size + 12 };
                let mut rect = RECT { left: 0, top: week_top, right: image.w as i32, bottom: week_top + date_size + 12 };
                SetTextColor(dc, COLORREF(0x00101010));
                let mut shadow = RECT { left: 2, top: rect.top + 2, right: rect.right + 2, bottom: rect.bottom + 2 };
                DrawTextW(dc, &mut frame.week, &mut shadow, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                SetTextColor(dc, COLORREF(0x00ffffff));
                DrawTextW(dc, &mut frame.week, &mut rect, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
            SelectObject(dc, old);
            let _ = DeleteObject(font.into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_extras::kept::rest::{Framing, Layout, Zoom};

    #[test]
    fn preparation_uses_the_editors_stable_display_keys() {
        let monitors = [
            util::Monitor { id: 101, name: "DISPLAY1".into(), x: 0, y: 0, w: 1920, h: 1080, scale: 1.0, primary: true },
            util::Monitor { id: 202, name: "DISPLAY2".into(), x: 1920, y: 0, w: 1080, h: 1920, scale: 1.0, primary: false },
        ];
        let names = std::collections::HashMap::from([
            ("DISPLAY1".into(), util::MonitorName { path: "stable-left".into(), label: "Panel".into() }),
            ("DISPLAY2".into(), util::MonitorName { path: "stable-right".into(), label: "Panel".into() }),
        ]);
        let displays = crate::state::Display::list(&monitors, &names);
        assert_eq!((displays[0].key.as_str(), displays[1].key.as_str()), ("stable-left", "stable-right"));
        let mut composition = Composition::default();
        composition.primary.id = Some("ps-1".into());
        composition.primary.set_framing(&displays[1].key, Framing { zoom: Zoom::new(240), ..Default::default() });
        assert_eq!(composition.for_display(&displays[0].key).primary.zoom.get(), 100);
        assert_eq!(composition.for_display(&displays[1].key).primary.zoom.get(), 240);
    }
    #[test]
    fn activation_needs_complete_source_and_safe_session() {
        let mut s = Screensaver::default();
        assert!(!eligible(&s, true, true));
        s.enabled = true;
        assert!(!eligible(&s, true, true));
        s.composition.primary.id = Some("ps-1".into());
        assert!(eligible(&s, true, true));
        assert!(!eligible(&s, false, true));
        assert!(!eligible(&s, true, false));
        s.composition.layout = Layout::TwoImages;
        assert!(!eligible(&s, true, true));
        s.composition.secondary.id = Some("ps-2".into());
        assert!(eligible(&s, true, true));
    }

    #[test]
    fn idle_and_restart_transitions() {
        assert!(!ready(299, Duration::from_secs(300)));
        assert!(!ready(300, Duration::from_secs(299)));
        assert!(ready(300, Duration::from_secs(300)));
        assert!(!input_since(None, 0));
        assert!(!input_since(Some(299), 300));
        assert!(input_since(Some(300), 0));
        assert!(!ready(300, Duration::from_secs(0)), "lock and wake require a new delay");
    }

    #[test]
    fn rotation_skips_incomplete_and_failed_sources() {
        let mut s = Screensaver { enabled: true, ..Default::default() };
        s.composition.primary.id = Some("ps-1".into());
        let mut second = s.composition.clone();
        second.primary.id = Some("ps-2".into());
        let mut third = second.clone();
        third.primary.id = Some("ps-3".into());
        s.playlist = vec![second, third];
        s.interval_minutes = 1;
        assert_eq!(rotation_delay(&s), Some(Duration::from_secs(60)));
        assert_eq!(next_composition(&s, 0, 0, &[]), Some(1));
        assert_eq!(next_composition(&s, 1, 0, &[1]), Some(2));
        assert_eq!(next_composition(&s, 2, 2, &[0, 1]), None);
        s.composition.primary.id = None;
        assert!(eligible(&s, true, true), "a valid playlist may rescue a missing initial image");
        assert_eq!(initial_candidates(&s, &[]), vec![1, 2]);
        assert_eq!(initial_candidates(&s, &[1]), vec![2]);
        assert_eq!(next_composition(&s, 2, 2, &[1]), None);
        s.interval_minutes = 0;
        assert!(!eligible(&s, true, true), "rotation off allows only the initial composition");
        s.composition.primary.id = Some("ps-1".into());
        assert_eq!(initial_candidates(&s, &[]), vec![0]);
        let mut saver = Saver::new();
        saver.failed.push(0);
        saver.attempted = 1;
        saver.stop();
        assert!(saver.failed.is_empty());
        assert_eq!(saver.attempted, 0);
        s.composition.primary.id = None;
        s.playlist.clear();
        assert!(!eligible(&s, true, true));
    }

    #[test]
    fn both_monitor_orientations_fit_the_same_bound() {
        assert!(valid_size(3840, 2160));
        assert!(valid_size(2160, 3840));
        assert!(valid_size(4320, 7680));
        assert!(!valid_size(7681, 4320));
        assert!(!valid_size(0, 1080));
    }

    struct TestSaver(Saver);

    impl Drop for TestSaver {
        fn drop(&mut self) {
            self.0.stop();
        }
    }

    #[test]
    #[ignore = "creates windows only on a fresh non-input desktop; run after code review"]
    fn isolated_desktop_windows_wake_and_close() {
        use windows::core::HSTRING;
        use windows::Win32::System::StationsAndDesktops::*;
        use windows::Win32::System::Threading::GetCurrentThreadId;
        use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};

        let name = HSTRING::from(format!("SmoothSaverTest-{}-{}", std::process::id(), util::random_id().unwrap()));
        // No DESKTOP_SWITCHDESKTOP permission and no SwitchDesktop call.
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
                let monitors = util::monitors();
                assert!(valid_displays(&monitors));
                let pictures = || monitors.iter().map(|m| (m.clone(), Pixels { w: m.w as u32, h: m.h as u32, bgra: vec![112; m.w as usize * m.h as usize * 4] })).collect::<Vec<_>>();
                let mut saver = TestSaver(Saver::new());
                let settings = Screensaver::default();
                saver.0.show(pictures(), &settings, false).unwrap();
                assert_eq!(saver.0.screens.len(), monitors.len());
                let handles: Vec<_> = saver.0.screens.iter().map(|(_, h)| *h).collect();
                for ((m, h), expected) in saver.0.screens.iter().zip(&monitors) {
                    assert_eq!(m, expected);
                    let mut rect = RECT::default();
                    unsafe {
                        GetWindowRect(*h, &mut rect).unwrap();
                        assert_eq!((rect.left, rect.top, rect.right, rect.bottom), (m.x, m.y, m.x + m.w, m.y + m.h));
                        assert_eq!(SendMessageW(*h, WM_NCHITTEST, None, None).0, HTCLIENT as isize);
                        assert_eq!(SendMessageW(*h, WM_MOUSEACTIVATE, None, None).0, MA_NOACTIVATEANDEAT as isize);
                    }
                }
                saver.0.session(false);
                assert!(handles.iter().all(|h| !unsafe { IsWindow(Some(*h)).as_bool() }));
                saver.0.session(true);
                saver.0.show(pictures(), &settings, false).unwrap();
                let reopened: Vec<_> = saver.0.screens.iter().map(|(_, h)| *h).collect();
                saver.0.stop();
                assert!(reopened.iter().all(|h| !unsafe { IsWindow(Some(*h)).as_bool() }));
            })
            .map(|thread| thread.join());
        unsafe { CloseDesktop(desktop) }.unwrap();
        result.unwrap().unwrap();
    }

    #[test]
    #[ignore = "requires SMOOTH_TEST=1 and an empty disposable SMOOTH_HOME on H:; never run on the input desktop"]
    fn isolated_desktop_offline_rotation() {
        use std::path::{Component, Prefix};
        use windows::core::HSTRING;
        use windows::Win32::System::StationsAndDesktops::*;
        use windows::Win32::System::Threading::GetCurrentThreadId;
        use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};

        assert_eq!(std::env::var("SMOOTH_TEST").as_deref(), Ok("1"));
        let home = std::env::var_os("SMOOTH_HOME").filter(|value| !value.is_empty()).map(std::path::PathBuf::from).expect("SMOOTH_HOME must name an empty disposable directory on H:");
        let home = home.canonicalize().expect("SMOOTH_HOME must already exist");
        assert!(matches!(home.components().next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(b'H' | b'h') | Prefix::VerbatimDisk(b'H' | b'h'))));
        assert!(home.is_dir() && home.read_dir().unwrap().next().is_none(), "SMOOTH_HOME must be an empty directory");

        let name = HSTRING::from(format!("SmoothSaverRotationTest-{}-{}", std::process::id(), util::random_id().unwrap()));
        // No DESKTOP_SWITCHDESKTOP permission and no SwitchDesktop call.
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
                unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.unwrap();
                let cache = home.join("compositions").join("images");
                std::fs::create_dir_all(&cache).unwrap();
                let ids = ["local-00000000000000000000000000000001", "local-00000000000000000000000000000002", "local-00000000000000000000000000000003"];
                for (id, blue) in [(ids[0], 24), (ids[2], 192)] {
                    let pixel = Pixels { w: 1, h: 1, bgra: vec![blue, 0, 0, 255] };
                    std::fs::write(cache.join(format!("{id}.png")), smooth_platform::image::png(&pixel).unwrap()).unwrap();
                }
                assert!(!cache.join(format!("{}.png", ids[1])).exists());

                let mut settings = Screensaver { enabled: true, interval_minutes: 1, show_clock: false, show_date: false, ..Default::default() };
                settings.composition.primary.id = Some(ids[0].into());
                for id in &ids[1..] {
                    let mut next = settings.composition.clone();
                    next.primary.id = Some((*id).into());
                    settings.playlist.push(next);
                }
                TEST_IDLE_SECONDS.with(|idle| idle.set(Some(IDLE + 1)));
                let mut saver = TestSaver(Saver::new());
                saver.0.poll(&settings, true, false, 0);
                saver.0.started = Instant::now() - Duration::from_secs(u64::from(IDLE + 1));
                saver.0.poll(&settings, true, false, 0);
                let deadline = Instant::now() + Duration::from_secs(120);
                fn until(saver: &mut Saver, settings: &Screensaver, deadline: Instant, check: impl Fn(&Saver) -> bool) {
                    while !check(saver) {
                        assert!(Instant::now() < deadline, "timed out waiting for isolated desktop rotation");
                        std::thread::sleep(Duration::from_millis(50));
                        saver.poll(settings, true, false, 0);
                    }
                }
                let blue = |s: &Saver| s.screens.iter().map(|(_, h)| unsafe { &*(GetWindowLongPtrW(*h, GWLP_USERDATA) as *const Frame) }.image.bgra[0]).collect::<Vec<_>>();
                until(&mut saver.0, &settings, deadline, |s| !s.screens.is_empty());
                let count = saver.0.screens.len();
                assert_eq!(count, util::monitors().len());
                assert_eq!(saver.0.selected, 0);
                assert_eq!(blue(&saver.0), vec![24; count]);

                saver.0.rotation = Some(Instant::now());
                until(&mut saver.0, &settings, deadline, |s| s.failed.contains(&1) && s.pending.is_none());
                assert_eq!(saver.0.selected, 0);
                assert_eq!(blue(&saver.0), vec![24; count], "missing source must preserve the first frame");

                saver.0.rotation = Some(Instant::now());
                until(&mut saver.0, &settings, deadline, |s| s.selected == 2 && s.pending.is_none());
                assert_eq!(blue(&saver.0), vec![192; count]);

                let handles: Vec<_> = saver.0.screens.iter().map(|(_, h)| *h).collect();
                TEST_IDLE_SECONDS.with(|idle| idle.set(Some(0)));
                saver.0.poll(&settings, true, false, 0);
                assert!(saver.0.screens.is_empty());
                assert!(handles.iter().all(|h| !unsafe { IsWindow(Some(*h)).as_bool() }));
                TEST_IDLE_SECONDS.with(|idle| idle.set(None));
                drop(saver);
                unsafe { CoUninitialize() };
            })
            .map(|thread| thread.join());
        unsafe { CloseDesktop(desktop) }.unwrap();
        result.unwrap().unwrap();
    }

    #[test]
    #[ignore = "five real minutes plus CPU sampling; requires SMOOTH_TEST=1 and empty disposable SMOOTH_HOME on H:; never run on the input desktop"]
    fn isolated_desktop_five_minute_load_and_wake() {
        use std::path::{Component, Prefix};
        use windows::core::HSTRING;
        use windows::Win32::System::{ProcessStatus::*, StationsAndDesktops::*, Threading::*};
        use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};

        assert_eq!(std::env::var("SMOOTH_TEST").as_deref(), Ok("1"));
        let home = std::env::var_os("SMOOTH_HOME").filter(|value| !value.is_empty()).map(std::path::PathBuf::from).expect("SMOOTH_HOME must name an empty disposable directory on H:");
        let home = home.canonicalize().expect("SMOOTH_HOME must already exist");
        assert!(matches!(home.components().next(), Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(b'H' | b'h') | Prefix::VerbatimDisk(b'H' | b'h'))));
        assert!(home.is_dir() && home.read_dir().unwrap().next().is_none(), "SMOOTH_HOME must be an empty directory");

        let name = HSTRING::from(format!("SmoothSaverLongTest-{}-{}", std::process::id(), util::random_id().unwrap()));
        // The test thread can create windows, but has no permission to switch desktops.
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
                    CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
                }
                let monitors = util::monitors();
                assert!(!monitors.is_empty(), "the load measurement needs at least one attached screen");
                assert!(valid_displays(&monitors));
                println!("screens={:?}", monitors.iter().map(|m| (m.w, m.h)).collect::<Vec<_>>());

                let cache = home.join("compositions").join("images");
                std::fs::create_dir_all(&cache).unwrap();
                let id = "local-00000000000000000000000000000004";
                let pixel = Pixels { w: 1, h: 1, bgra: vec![112, 80, 48, 255] };
                std::fs::write(cache.join(format!("{id}.png")), smooth_platform::image::png(&pixel).unwrap()).unwrap();
                let mut settings = Screensaver { enabled: true, interval_minutes: 0, show_clock: false, show_date: false, ..Default::default() };
                settings.composition.primary.id = Some(id.into());
                TEST_IDLE_SECONDS.with(|idle| idle.set(Some(0)));
                let mut saver = TestSaver(Saver::new());
                saver.0.poll(&settings, true, false, 0);
                let started = saver.0.started;
                let deadline = started + Duration::from_secs(335);
                while saver.0.screens.is_empty() {
                    assert!(Instant::now() < deadline, "screensaver did not appear within 35 seconds after the five-minute threshold");
                    let elapsed = started.elapsed();
                    TEST_IDLE_SECONDS.with(|idle| idle.set(Some(elapsed.as_secs().min(u64::from(IDLE + 1)) as u32)));
                    if saver.0.due(&settings) {
                        saver.0.poll(&settings, true, false, 0);
                    }
                    if elapsed < Duration::from_secs(IDLE.into()) {
                        assert!(saver.0.screens.is_empty(), "screensaver appeared before five real minutes");
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                let appeared = started.elapsed();
                assert!(appeared >= Duration::from_secs(IDLE.into()));
                assert_eq!(saver.0.screens.len(), monitors.len());
                println!("appeared_after_seconds={:.3}", appeared.as_secs_f64());

                fn sample() -> (u64, usize) {
                    unsafe {
                        let process = GetCurrentProcess();
                        let (mut birth, mut exit, mut kernel, mut user) = (Default::default(), Default::default(), Default::default(), Default::default());
                        GetProcessTimes(process, &mut birth, &mut exit, &mut kernel, &mut user).unwrap();
                        let ticks = |time: windows::Win32::Foundation::FILETIME| ((time.dwHighDateTime as u64) << 32) | u64::from(time.dwLowDateTime);
                        let mut memory = PROCESS_MEMORY_COUNTERS::default();
                        K32GetProcessMemoryInfo(process, &mut memory, size_of::<PROCESS_MEMORY_COUNTERS>() as u32).unwrap();
                        (ticks(kernel) + ticks(user), memory.WorkingSetSize)
                    }
                }
                fn measure(saver: &mut Saver, settings: &Screensaver, motion: bool, expected_screens: usize) {
                    saver.poll(settings, true, motion, 0);
                    let began = Instant::now();
                    let (cpu_start, _) = sample();
                    let (mut minimum, mut maximum) = (usize::MAX, 0usize);
                    let mut messages = 0u64;
                    while began.elapsed() < Duration::from_secs(20) {
                        let mut msg = MSG::default();
                        unsafe {
                            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                                messages += 1;
                                let _ = TranslateMessage(&msg);
                                DispatchMessageW(&msg);
                            }
                        }
                        if saver.due(settings) {
                            saver.poll(settings, true, motion, 0);
                        }
                        let (_, memory) = sample();
                        minimum = minimum.min(memory);
                        maximum = maximum.max(memory);
                        std::thread::sleep(Duration::from_millis(50));
                    }
                    let (cpu_end, _) = sample();
                    let cpu_percent_one_core = (cpu_end - cpu_start) as f64 / 10_000_000.0 / began.elapsed().as_secs_f64() * 100.0;
                    println!(
                        "motion={motion} duration_seconds={:.2} cpu_one_core_percent={cpu_percent_one_core:.2} working_set_mib_min={:.1} working_set_mib_max={:.1} messages={messages}",
                        began.elapsed().as_secs_f64(),
                        minimum as f64 / 1_048_576.0,
                        maximum as f64 / 1_048_576.0
                    );
                    assert_eq!(saver.screens.len(), expected_screens);
                    assert!(messages > 0, "isolated desktop did not dispatch window messages");
                }
                measure(&mut saver.0, &settings, false, monitors.len());
                measure(&mut saver.0, &settings, true, monitors.len());
                assert!(saver
                    .0
                    .screens
                    .iter()
                    .all(|(_, h)| unsafe { (GetWindowLongPtrW(*h, GWLP_USERDATA) as *const Frame).as_ref().is_some_and(|frame| frame.motion && frame.last_crop != (-1, -1)) }));

                let handles: Vec<_> = saver.0.screens.iter().map(|(_, h)| *h).collect();
                TEST_IDLE_SECONDS.with(|idle| idle.set(Some(0)));
                saver.0.poll(&settings, true, false, 0);
                assert!(saver.0.screens.is_empty(), "synthetic input should wake the saver without a click");
                assert!(handles.iter().all(|h| !unsafe { IsWindow(Some(*h)).as_bool() }));
                TEST_IDLE_SECONDS.with(|idle| idle.set(None));
                drop(saver);
                unsafe { CoUninitialize() };
            })
            .map(|thread| thread.join());
        unsafe { CloseDesktop(desktop) }.unwrap();
        result.unwrap().unwrap();
    }
}
