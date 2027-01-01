//! Wallpaper Studio: transparent, input-free desktop visuals. No wallpaper or
//! Explorer window is changed. All continuous motion runs in the compositor.
use super::{Overlay, State};
use smooth_compose::{Gfx, Layer, Painter};
use smooth_core::{color::Color, rect, Rect};
use smooth_extras::kept::Effect;
use smooth_platform::util::{self, hwnd, id, Monitor};
use std::{rc::Rc, time::Duration};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{LibraryLoader::GetModuleHandleW, WinRT::Composition::ICompositorDesktopInterop},
        UI::WindowsAndMessaging::*,
    },
    UI::Composition::{AnimationIterationBehavior, ContainerVisual, Desktop::DesktopWindowTarget, SpriteVisual},
};
use windows_numerics::{Vector2, Vector3};

const CLASS: PCWSTR = w!("OpalineWallpaperStudio");

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as _),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as _),
        WM_ERASEBKGND => LRESULT(1),
        _ => unsafe { DefWindowProcW(h, m, w, l) },
    }
}

struct Window(isize);
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(hwnd(self.0));
        }
    }
}

fn window(m: &Monitor) -> Result<Window> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module.into(), lpszClassName: CLASS, ..Default::default() });
        let h = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            CLASS,
            w!("Opaline Wallpaper Studio"),
            WS_POPUP,
            m.x,
            m.y,
            m.w,
            m.h,
            None,
            None,
            Some(module.into()),
            None,
        )?;
        if !util::see_behind(id(h)) {
            let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
        }
        // Put it immediately above the desktop shell, below normal windows.
        // Transparent pixels leave the wallpaper and icons visible.
        let shell = GetShellWindow();
        let after = if shell.is_invalid() { HWND_BOTTOM } else { GetWindow(shell, GW_HWNDPREV).unwrap_or(HWND_BOTTOM) };
        if let Err(e) = SetWindowPos(h, Some(after), m.x, m.y, m.w, m.h, SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER) {
            let _ = DestroyWindow(h);
            return Err(e);
        }
        Ok(Window(id(h)))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct ScreenKey {
    id: isize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    scale: u32,
}
impl From<&Monitor> for ScreenKey {
    fn from(m: &Monitor) -> Self {
        Self { id: m.id, x: m.x, y: m.y, w: m.w, h: m.h, scale: m.scale.to_bits() }
    }
}

fn colour(r: f32, g: f32, b: f32, a: f32) -> Color {
    Color { r, g, b, a }
}

// Small transparent stamps are shared by every particle on the same display.
fn stamp(gfx: &Rc<Gfx>, effect: Effect) -> Result<Layer> {
    let layer = gfx.layer()?;
    layer.paint(32.0, 48.0, 1.0, |p| match effect {
        Effect::Rain => {
            p.fill(rect(15.0, 4.0, 1.5, 37.0), 0.75, colour(0.61, 0.82, 1.0, 0.28));
            p.circle(15.75, 41.0, 1.5, colour(0.76, 0.9, 1.0, 0.3));
        }
        Effect::Snow => {
            p.circle(16.0, 23.0, 3.2, colour(0.92, 0.96, 1.0, 0.68));
            p.circle(15.0, 22.0, 1.0, colour(1.0, 1.0, 1.0, 0.75));
        }
        Effect::Particles => {
            p.circle(16.0, 23.0, 3.4, colour(0.91, 0.73, 1.0, 0.21));
            p.circle(16.0, 23.0, 1.4, colour(0.97, 0.87, 1.0, 0.64));
        }
        Effect::Parallax | Effect::Off => {}
    })?;
    Ok(layer)
}

fn hash(mut n: u32) -> f32 {
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb_352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846c_a68b);
    (n ^ (n >> 16)) as f32 / u32::MAX as f32
}

fn amount(effect: Effect, m: &Monitor) -> usize {
    let area = (m.w.max(0) as u64 * m.h.max(0) as u64) as f32 / (1920.0 * 1080.0);
    let density = match effect {
        Effect::Rain => 48.0,
        Effect::Snow => 38.0,
        Effect::Particles => 24.0,
        _ => 0.0,
    };
    (density * area.sqrt()).round().clamp(0.0, 80.0) as usize
}

fn moving(gfx: &Rc<Gfx>, root: &ContainerVisual, m: &Monitor, effect: Effect) -> Result<()> {
    let source = stamp(gfx, effect)?;
    let c = &gfx.compositor;
    let n = amount(effect, m);
    let linear = c.CreateLinearEasingFunction()?;
    for i in 0..n {
        let q = (i as u32).wrapping_add((m.id as u32).wrapping_mul(17));
        let x = hash(q.wrapping_mul(37)) * m.w as f32;
        let y = hash(q.wrapping_mul(71)) * m.h as f32;
        let size = match effect {
            Effect::Rain => 0.7 + hash(q.wrapping_add(7)) * 0.6,
            _ => 0.65 + hash(q.wrapping_add(7)) * 1.1,
        };
        let visual = c.CreateSpriteVisual()?;
        visual.SetBrush(source.brush())?;
        visual.SetSize(Vector2 { X: 32.0 * size, Y: 48.0 * size })?;
        let (dx, dy, period) = match effect {
            Effect::Rain => (-(m.h as f32 * 0.18), m.h as f32 + 96.0, 3.0 + hash(q.wrapping_add(11)) * 2.5),
            Effect::Snow => (m.w as f32 * (0.03 + hash(q.wrapping_add(13)) * 0.08), m.h as f32 + 96.0, 16.0 + hash(q.wrapping_add(11)) * 14.0),
            _ => (m.w as f32 * 0.1, -(m.h as f32 + 96.0), 14.0 + hash(q.wrapping_add(11)) * 18.0),
        };
        // Begin at different positions, then loop solely inside Windows Composition.
        let first = Vector3 { X: x, Y: y, Z: 0.0 };
        let anim = c.CreateVector3KeyFrameAnimation()?;
        anim.InsertKeyFrameWithEasingFunction(0.0, first, &linear)?;
        // Wrap offscreen, preserving a full stream even after many periods.
        let down = dy > 0.0;
        let end_y = if down { m.h as f32 + 48.0 } else { -48.0 };
        let start_y = if down { -48.0 } else { m.h as f32 + 48.0 };
        let split = ((end_y - y).abs() / (m.h as f32 + 96.0)).clamp(0.01, 0.99);
        anim.InsertKeyFrameWithEasingFunction(split, Vector3 { X: x + dx * split, Y: end_y, Z: 0.0 }, &linear)?;
        anim.InsertKeyFrameWithEasingFunction((split + 0.0001).min(0.9999), Vector3 { X: x - dx * (1.0 - split), Y: start_y, Z: 0.0 }, &linear)?;
        anim.InsertKeyFrameWithEasingFunction(1.0, first, &linear)?;
        anim.SetDuration(smooth_compose::glass::span(Duration::from_secs_f32(period)))?;
        anim.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
        visual.StartAnimation(h!("Offset"), &anim)?;
        root.Children()?.InsertAtTop(&visual)?;
    }
    Ok(())
}

fn parallax(gfx: &Rc<Gfx>, root: &ContainerVisual, m: &Monitor) -> Result<Vec<SpriteVisual>> {
    let c = &gfx.compositor;
    let layer = gfx.layer()?;
    layer.paint(160.0, 160.0, 1.0, |p| {
        for i in (0..10).rev() {
            let radius = 8.0 + i as f32 * 7.0;
            p.circle(80.0, 80.0, radius, colour(0.66, 0.79, 1.0, 0.004));
        }
        p.circle(80.0, 80.0, 6.0, colour(0.94, 0.96, 1.0, 0.09));
    })?;
    layer.stretch()?;
    let mut visuals = Vec::new();
    for i in 0..4 {
        let v = c.CreateSpriteVisual()?;
        v.SetBrush(layer.brush())?;
        let size = (m.w.min(m.h) as f32 * (0.24 + i as f32 * 0.06)).max(120.0);
        v.SetSize(Vector2 { X: size, Y: size })?;
        v.SetOffset(Vector3 { X: hash(i * 83 + 1) * (m.w as f32 - size), Y: hash(i * 43 + 4) * (m.h as f32 - size), Z: 0.0 })?;
        root.Children()?.InsertAtTop(&v)?;
        visuals.push(v);
    }
    Ok(visuals)
}

struct Screen {
    key: ScreenKey,
    effect: Effect,
    _window: Window,
    _target: DesktopWindowTarget,
    _root: ContainerVisual,
    parallax: Vec<SpriteVisual>,
    pointer: Option<(i32, i32)>,
}
impl Screen {
    fn new(gfx: &Rc<Gfx>, m: &Monitor, effect: Effect) -> Result<Self> {
        let window = window(m)?;
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        root.SetSize(Vector2 { X: m.w as f32, Y: m.h as f32 })?;
        let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(window.0), false)? };
        target.SetRoot(&root)?;
        let parallax = if effect == Effect::Parallax {
            parallax(gfx, &root, m)?
        } else {
            moving(gfx, &root, m, effect)?;
            Vec::new()
        };
        Ok(Self { key: m.into(), effect, _window: window, _target: target, _root: root, parallax, pointer: None })
    }
    fn pointer(&mut self, xy: (i32, i32)) {
        if self.pointer == Some(xy) || self.parallax.is_empty() {
            return;
        }
        self.pointer = Some(xy);
        let nx = ((xy.0 - self.key.x) as f32 / self.key.w.max(1) as f32 - 0.5).clamp(-0.5, 0.5);
        let ny = ((xy.1 - self.key.y) as f32 / self.key.h.max(1) as f32 - 0.5).clamp(-0.5, 0.5);
        for (i, visual) in self.parallax.iter().enumerate() {
            let size = self.key.w.min(self.key.h) as f32 * (0.24 + i as f32 * 0.06);
            let depth = 14.0 + i as f32 * 11.0;
            let _ = visual.SetOffset(Vector3 { X: hash(i as u32 * 83 + 1) * (self.key.w as f32 - size) + nx * depth, Y: hash(i as u32 * 43 + 4) * (self.key.h as f32 - size) + ny * depth, Z: 0.0 });
        }
    }
}

#[derive(Default)]
pub struct Studio(Vec<Screen>);
impl Studio {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn sync(&mut self, screens: &[Overlay], st: &State, enabled: bool) {
        let effect = st.extras.kept.effect;
        if !enabled || effect == Effect::Off || st.contrast.is_some() || st.saving() || !st.moves() || st.extras.modes.private || screens.is_empty() {
            self.clear();
            return;
        }
        let same = self.0.len() == screens.len() && screens.iter().all(|s| self.0.iter().any(|old| old.key == ScreenKey::from(&s.m) && old.effect == effect));
        if same {
            return;
        }
        let mut old = std::mem::take(&mut self.0);
        for s in screens {
            let key = ScreenKey::from(&s.m);
            if let Some(i) = old.iter().position(|o| o.key == key && o.effect == effect) {
                self.0.push(old.swap_remove(i));
            } else if let Ok(new) = Screen::new(&s.gfx, &s.m, effect) {
                self.0.push(new);
            }
        }
    }

    /// Call from the existing 50 ms Tick only while Parallax is selected and
    /// `sync` has kept it enabled. No timer or input hook is created here.
    pub fn tick(&mut self) {
        if self.0.iter().any(|s| s.effect == Effect::Parallax) {
            let xy = util::cursor();
            for screen in &mut self.0 {
                screen.pointer(xy);
            }
        }
    }
    pub fn active_parallax(&self) -> bool {
        self.0.iter().any(|s| s.effect == Effect::Parallax)
    }
}

/// Deterministic preview for the settings miniature. No window is created.
pub fn preview(p: &Painter, area: Rect, effect: Effect, seconds: f32) {
    if effect == Effect::Off || area.w <= 0.0 || area.h <= 0.0 {
        return;
    }
    let n = match effect {
        Effect::Rain => 24,
        Effect::Snow => 18,
        Effect::Particles => 14,
        Effect::Parallax => 4,
        Effect::Off => 0,
    };
    for i in 0..n {
        let q = i as u32;
        let x = area.x + hash(q * 37 + 3) * area.w;
        let y = area.y + hash(q * 71 + 5) * area.h;
        let speed = match effect {
            Effect::Rain => 110.0,
            Effect::Snow => 18.0,
            Effect::Particles => -12.0,
            _ => 0.0,
        };
        let y = area.y + (y - area.y + seconds * speed).rem_euclid(area.h);
        match effect {
            Effect::Rain => p.fill(rect(x, y, 1.0, (area.h * 0.09).clamp(4.0, 20.0)), 0.5, colour(0.64, 0.84, 1.0, 0.45)),
            Effect::Snow => p.circle(x, y, 1.5 + hash(q + 8) * 1.5, colour(0.94, 0.97, 1.0, 0.75)),
            Effect::Particles => p.circle(x, y, 1.0 + hash(q + 8) * 2.0, colour(0.94, 0.78, 1.0, 0.65)),
            Effect::Parallax => {
                let drift = (seconds * 0.7 + i as f32).sin() * 5.0;
                p.circle(x + drift, y, area.w.min(area.h) * (0.05 + i as f32 * 0.01), colour(0.72, 0.82, 1.0, 0.12));
            }
            Effect::Off => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::WinRT::*;

    // Explicit benchmark only. Measure this process, never claim DWM/GPU usage.
    #[test]
    #[ignore = "isolated idle CPU and working set sample"]
    fn studio_idle_cost() -> Result<()> {
        use windows::Win32::System::{ProcessStatus::*, Threading::*};
        fn sample() -> Result<(u64, usize)> {
            unsafe {
                let proc = GetCurrentProcess();
                let (mut birth, mut exit, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
                GetProcessTimes(proc, &mut birth, &mut exit, &mut kernel, &mut user)?;
                let ticks = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
                let mut memory = PROCESS_MEMORY_COUNTERS::default();
                K32GetProcessMemoryInfo(proc, &mut memory, size_of::<PROCESS_MEMORY_COUNTERS>() as u32).ok()?;
                Ok((ticks(kernel) + ticks(user), memory.WorkingSetSize))
            }
        }
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED)?;
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?
        };
        let gfx = Gfx::new()?;
        let m = Monitor { id: 713, name: "idle-test".into(), x: -28000, y: -28000, w: 1920, h: 1080, scale: 1., primary: false };
        for effect in Effect::ALL {
            let mut screen = if effect == Effect::Off { None } else { Some(Screen::new(&gfx, &m, effect)?) };
            let pump = || unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = DispatchMessageW(&msg);
                }
            };
            pump();
            std::thread::sleep(Duration::from_millis(250));
            let start = sample()?;
            let clock = std::time::Instant::now();
            for _ in 0..60 {
                if effect == Effect::Parallax {
                    if let Some(s) = screen.as_mut() {
                        s.pointer(util::cursor())
                    }
                }
                pump();
                std::thread::sleep(Duration::from_millis(50));
            }
            let end = sample()?;
            println!("{effect:?} elapsed_ms={} cpu_ms={:.3} working_set_kib={}", clock.elapsed().as_millis(), (end.0 - start.0) as f64 / 10000., end.1 / 1024);
        }
        Ok(())
    }

    #[test]
    fn native_offscreen_effects_and_preview() -> Result<()> {
        let _queue = unsafe {
            let _ = RoInitialize(RO_INIT_SINGLETHREADED);
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?
        };
        let gfx = Gfx::new()?;
        let m = Monitor { id: 713, name: "studio-test".into(), x: -28000, y: -28000, w: 360, h: 240, scale: 1.0, primary: false };
        for effect in [Effect::Rain, Effect::Snow, Effect::Particles, Effect::Parallax] {
            let start = gfx.offscreen(180, 120, 1.0, |p| preview(p, p.area(), effect, 0.0))?;
            let later = gfx.offscreen(180, 120, 1.0, |p| preview(p, p.area(), effect, 2.0))?;
            assert_ne!(start, later, "{effect:?} preview must move");
            let mut screen = Screen::new(&gfx, &m, effect)?;
            let style = WINDOW_EX_STYLE(unsafe { GetWindowLongW(hwnd(screen._window.0), GWL_EXSTYLE) } as u32);
            assert!(style.contains(WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED));
            if effect == Effect::Parallax {
                screen.pointer((m.x + 30, m.y + 30));
                assert_eq!(screen.pointer, Some((m.x + 30, m.y + 30)));
            }
            let handle = screen._window.0;
            drop(screen);
            assert!(!unsafe { IsWindow(Some(hwnd(handle))) }.as_bool());
        }
        Ok(())
    }
}
