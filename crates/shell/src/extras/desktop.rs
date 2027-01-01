//! Independent, non-activating windows behind applications. No reparenting
//! into Explorer: the shell, wallpaper and desktop icons are never modified.
use super::{win, Cx, Motion, Overlay, State, Surface, What};
use crate::{
    app::App,
    extras::{widgets, Extra, News},
    jobs::{Link, Msg},
    state::{Act, Display, Menu},
    views::topic,
};
use smooth_core::rect;
use smooth_extras::kept::{Placement, Widget};
use smooth_platform::{
    taskbar,
    util::{self, hwnd, id},
    Post,
};
use std::cell::{Cell, RefCell};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Gdi::ClientToScreen,
        System::{LibraryLoader::GetModuleHandleW, WinRT::Composition::ICompositorDesktopInterop},
        UI::WindowsAndMessaging::*,
    },
    UI::Composition::Desktop::DesktopWindowTarget,
};

const CLASS: PCWSTR = w!("OpalineDesktopCard");
type Point = (i32, i32);
type Area = (i32, i32, i32, i32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Dropped(isize, Point, Point),
    Click(isize, Point),
    Menu(isize, Point),
    Cancelled(isize),
}
#[derive(Clone, Copy)]
struct Drag {
    window: isize,
    origin: Point,
    grip: Point,
    moved: bool,
    locked: bool,
}
impl Drag {
    fn position(&mut self, pt: Point) -> Point {
        self.moved |= (pt.0 - self.origin.0).abs().max((pt.1 - self.origin.1).abs()) >= 5;
        (pt.0 - self.grip.0, pt.1 - self.grip.1)
    }
    fn finish(mut self, pt: Point) -> Event {
        let xy = self.position(pt);
        if !self.moved {
            Event::Click(self.window, self.grip)
        } else if self.locked {
            Event::Cancelled(self.window)
        } else {
            Event::Dropped(self.window, xy, pt)
        }
    }
}
// Window messages can be reentrant. No borrows across Windows calls.
thread_local! {
    static TELL: RefCell<Option<Post<Event>>> = const {RefCell::new(None)};
    static DRAG: Cell<Option<Drag>> = const {Cell::new(None)};
    static LOCKED: Cell<bool> = const {Cell::new(false)};
}
fn tell(e: Event) {
    if let Some(post) = TELL.with_borrow(Clone::clone) {
        post(e)
    }
}
fn mouse_point(l: LPARAM) -> Point {
    ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16) as i16 as i32)
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let key = id(h);
    let current = || DRAG.get().filter(|d| d.window == key);
    // Use this message's position. GetCursorPos may already be ahead of the
    // drag, or unavailable on a non-input desktop. Capture permits negative x/y.
    let client = mouse_point(l);
    let position = || {
        let mut p = POINT { x: client.0, y: client.1 };
        unsafe { ClientToScreen(h, &mut p) }.as_bool().then_some((p.x, p.y))
    };
    match m {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as _),
        WM_ERASEBKGND => return LRESULT(1),
        WM_LBUTTONDOWN => {
            if let Some(p) = position() {
                win::capture(Some(key));
                DRAG.set(Some(Drag { window: key, origin: p, grip: client, moved: false, locked: LOCKED.get() }));
            }
        }
        WM_MOUSEMOVE => {
            if let Some(mut d) = current() {
                let Some(pt) = position() else { return LRESULT(0) };
                let (x, y) = d.position(pt);
                DRAG.set(Some(d));
                if d.moved && !d.locked {
                    let _ = unsafe { SetWindowPos(h, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
                }
            }
        }
        WM_LBUTTONUP => {
            if let Some(d) = current() {
                DRAG.set(None);
                let e = position().map_or(Event::Cancelled(key), |pt| d.finish(pt));
                win::capture(None);
                tell(e);
            }
        }
        WM_CAPTURECHANGED | WM_CANCELMODE | WM_DESTROY => {
            if current().is_some() {
                DRAG.set(None);
                if m != WM_CAPTURECHANGED {
                    win::capture(None);
                }
                if m != WM_DESTROY {
                    tell(Event::Cancelled(key));
                }
            }
        }
        WM_RBUTTONUP => {
            if let Some(pt) = position() {
                tell(Event::Menu(key, pt));
            }
        }
        WM_CLOSE => tell(Event::Menu(key, util::cursor())),
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

struct Window(isize);
impl Drop for Window {
    fn drop(&mut self) {
        win::destroy(self.0);
    }
}
fn window() -> Result<Window> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: module.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_HAND)?, ..Default::default() });
        let h = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, CLASS, w!("Opaline"), WS_POPUP, 0, 0, 1, 1, None, None, Some(module.into()), None)?;
        util::see_behind(id(h));
        Ok(Window(id(h)))
    }
}

fn extent(k: Widget, scale: f32) -> Point {
    let (w, h) = widgets::size(k);
    ((w * scale).round() as i32, (h * scale).round() as i32)
}
fn available((l, t, r, b): Area, (w, h): Point) -> Point {
    ((r - l - w).max(0), (b - t - h).max(0))
}
fn at(area: Area, wh: Point, p: &Placement) -> Point {
    let (dx, dy) = available(area, wh);
    (area.0 + (p.x.clamp(0.0, 1.0) * dx as f32).round() as i32, area.1 + (p.y.clamp(0.0, 1.0) * dy as f32).round() as i32)
}
fn relative(area: Area, wh: Point, (x, y): Point, screen: String) -> Placement {
    let (dx, dy) = available(area, wh);
    let ratio = |n: i32, d: i32| (n as f32 / d.max(1) as f32).clamp(0.0, 1.0);
    Placement { screen, x: ratio(x - area.0, dx), y: ratio(y - area.1, dy) }
}
pub(crate) fn screen_key(displays: &[Display], monitor: isize, fallback: &str) -> String {
    displays.iter().find(|d| d.monitor == monitor && !d.key.is_empty()).map_or_else(|| fallback.to_owned(), |d| d.key.clone())
}
fn screen_index<T>(screens: &[T], displays: &[Display], wanted: &str, id: impl Fn(&T) -> isize, name: impl Fn(&T) -> &str, primary: impl Fn(&T) -> bool) -> Option<usize> {
    let matching = displays.iter().find(|d| !wanted.is_empty() && d.key == wanted).map(|d| d.monitor);
    matching
        .and_then(|m| screens.iter().position(|s| id(s) == m))
        .or_else(|| screens.iter().position(|s| name(s) == wanted)) // Earlier versions stored DISPLAYn.
        .or_else(|| screens.iter().position(primary))
        .or((!screens.is_empty()).then_some(0))
}
fn work(s: &Overlay) -> Area {
    taskbar::work_area(s.m.id).unwrap_or((s.m.x, s.m.y, s.m.x + s.m.w, s.m.y + s.m.h))
}
pub(crate) fn room(s: &Overlay) -> (f32, f32) {
    let (l, t, r, b) = work(s);
    ((r - l) as f32 / s.m.scale, (b - t) as f32 / s.m.scale)
}
fn context<'a>(s: &'a Overlay, st: &'a State, motion: Motion) -> Cx<'a> {
    Cx { gfx: &s.gfx, st, motion, ctx: s.ctx, scale: s.m.scale, lens: &s.lens }
}
struct Card {
    kind: Widget,
    monitor: isize,
    scale: f32,
    origin: Option<Point>,
    surface: Surface,
    _target: DesktopWindowTarget,
    window: Window,
}
impl Card {
    fn new(k: Widget, s: &Overlay, st: &State, motion: Motion) -> Result<Self> {
        let window = window()?;
        let cx = context(s, st, motion);
        let (w, h) = widgets::size(k);
        let scale = s.m.scale;
        let what = What::Extra(Extra::Desktop(k));
        let surface = Surface::new(&cx, &s.style, (w * scale, h * scale), &what, rect(0.0, 0.0, w, h), (0.5, 0.5))?;
        let target = unsafe { s.gfx.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd(window.0), false)? };
        target.SetRoot(&surface.glass.root)?;
        surface.glass.show()?;
        Ok(Self { kind: k, monitor: s.m.id, scale, origin: None, surface, _target: target, window })
    }
    fn place(&mut self, s: &Overlay, p: &Placement) -> Result<()> {
        if DRAG.get().is_some_and(|d| d.window == self.window.0) {
            return Ok(());
        }
        let wh = extent(self.kind, self.scale);
        let pt = at(work(s), wh, p);
        if self.origin != Some(pt) {
            unsafe {
                SetWindowPos(hwnd(self.window.0), Some(HWND_BOTTOM), pt.0, pt.1, wh.0, wh.1, SWP_NOACTIVATE | SWP_SHOWWINDOW)?;
            }
            self.origin = Some(pt);
        }
        Ok(())
    }
    fn action(&self, (x, y): Point) -> Option<Act> {
        let page = &self.surface.page;
        let spot = page.spot(page.hit(x as f32 / self.scale, y as f32 / self.scale)?)?;
        Some(spot.act.clone())
    }
}
#[derive(Default)]
pub struct Desktop(Vec<Card>);
impl Desktop {
    pub fn clear(&mut self) {
        self.0.clear();
        TELL.set(None);
    }
    // Show Desktop can raise Explorer above non-minimizable windows.
    // Reinsert only our covered cards directly above the shell, without focus.
    pub fn above_shell(&self, behind: &[isize]) {
        if behind.is_empty() || self.0.is_empty() {
            return;
        }
        for card in self.0.iter().filter(|c| behind.contains(&c.window.0)) {
            unsafe {
                let desktop = GetShellWindow();
                if desktop.is_invalid() {
                    return;
                }
                let after = GetWindow(desktop, GW_HWNDPREV).ok().filter(|&w| !WINDOW_EX_STYLE(GetWindowLongW(w, GWL_EXSTYLE) as u32).contains(WS_EX_TOPMOST)).unwrap_or(HWND_TOP);
                let _ = SetWindowPos(hwnd(card.window.0), Some(after), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER);
            }
        }
    }
    fn sync(&mut self, screens: &[Overlay], st: &State, motion: Motion, dirty: u32, link: &Link) {
        let prefs = &st.extras.kept;
        if st.extras.modes.private || prefs.widgets.is_empty() || screens.is_empty() {
            if !self.0.is_empty() {
                self.clear();
            }
            return;
        }
        if self.0.len() == prefs.widgets.len() && dirty & topic::VIEW == 0 && !prefs.widgets.keys().any(|&k| dirty & widgets::topics(k) != 0) {
            return;
        }
        if self.0.is_empty() {
            TELL.set(Some(link.post(|ev| Msg::Extra(News::Desktop(ev)))));
        }
        LOCKED.set(prefs.widgets_locked);
        let mut old = std::mem::take(&mut self.0);
        for (&k, p) in &prefs.widgets {
            let i = screen_index(screens, &st.displays, &p.screen, |s| s.m.id, |s| &s.m.name, |s| s.m.primary).unwrap();
            let s = &screens[i];
            let make = || Card::new(k, s, st, motion);
            let card = if let Some(i) = old.iter().position(|c| c.kind == k && c.monitor == s.m.id && c.scale == s.m.scale) {
                let mut c = old.swap_remove(i);
                if dirty == topic::ALL || dirty & widgets::topics(k) != 0 {
                    c.surface.redo(&context(s, st, motion), &s.style).map(|_| c).or_else(|_| make())
                } else {
                    Ok(c)
                }
            } else {
                make()
            };
            if let Ok(mut c) = card {
                if (c.origin.is_some() && dirty & topic::VIEW == 0) || c.place(s, p).is_ok() {
                    self.0.push(c);
                }
            }
        }
    }
}

impl App {
    pub fn sync_desktop(&mut self, dirty: u32) {
        self.extras.desktop.sync(&self.screens, &self.st, self.motion, dirty, &self.link);
    }
    pub fn desktop_stats(&self) -> bool {
        !self.st.extras.modes.private && self.st.extras.kept.widgets.contains_key(&Widget::System) && !self.screens.is_empty()
    }
    pub fn desktop_event(&mut self, e: Event) {
        if self.st.extras.modes.private {
            return;
        }
        let key = match e {
            Event::Click(h, _) | Event::Menu(h, _) | Event::Cancelled(h) | Event::Dropped(h, ..) => h,
        };
        let Some(card) = self.extras.desktop.0.iter_mut().find(|c| c.window.0 == key) else { return };
        let (kind, monitor) = (card.kind, card.monitor);
        match e {
            Event::Click(_, pt) => match card.action(pt) {
                Some(Act::Open(w)) => self.open(w, Some(monitor), None),
                Some(Act::Media(cmd)) => {
                    let _ = self.to.media.send(cmd);
                }
                _ => {}
            },
            Event::Menu(_, (x, y)) => {
                if let Some(s) = self.screens.iter().find(|s| s.m.id == monitor) {
                    self.open_menu(What::Menu(Menu::DesktopWidgets), monitor, (x - s.m.x) as f32 / s.scale, (y - s.m.y) as f32 / s.scale);
                }
            }
            Event::Cancelled(_) | Event::Dropped(..) => {
                card.origin = None;
                self.dirty |= topic::VIEW;
                if self.st.extras.kept.widgets_locked {
                    return;
                }
                if let Event::Dropped(_, xy, pt) = e {
                    let to = util::monitor_at(pt.0, pt.1);
                    let Some(s) = self.screens.iter().find(|s| s.m.id == to) else { return };
                    let wh = extent(kind, s.m.scale);
                    let factor = s.m.scale / card.scale;
                    let dest = (pt.0 - ((pt.0 - xy.0) as f32 * factor).round() as i32, pt.1 - ((pt.1 - xy.1) as f32 * factor).round() as i32);
                    let p = relative(work(s), wh, dest, screen_key(&self.st.displays, s.m.id, &s.m.name));
                    self.st.extras.kept.widgets.insert(kind, p);
                    self.keep_extras();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        overlay::{Panel, Shown, Side, Slot},
        ui::tests::state,
    };
    use smooth_core::config::Island;
    use smooth_platform::util::Monitor;
    #[test]
    fn placement_round_trip_and_clamping_on_negative_monitor() {
        let area = (-1920, -340, 0, 740);
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let wh = extent(Widget::Clock, scale);
            let xy = (-1370, 10);
            assert_eq!(at(area, wh, &relative(area, wh, xy, "left".into())), xy);
            assert_eq!(at(area, wh, &relative(area, wh, (-4000, 2000), "left".into())), (-1920, 740 - wh.1));
            assert_eq!(at((4, 4, 80, 40), wh, &Placement::default()), (4, 4));
        }
    }
    #[test]
    fn two_displays_unplug_replug_and_dpi_change_keep_remembered_screen() {
        let left = Monitor { id: 11, name: "DISPLAY2".into(), x: -2560, y: -240, w: 2560, h: 1440, scale: 1.25, primary: false };
        let right = Monitor { id: 22, name: "DISPLAY1".into(), x: 0, y: 0, w: 1920, h: 1080, scale: 1.5, primary: true };
        let displays = [Display { monitor: 11, key: "left-device".into(), name: "Left".into() }, Display { monitor: 22, key: "right-device".into(), name: "Right".into() }];
        let choose = |screens: &[Monitor], known: &[Display], wanted: &str| screen_index(screens, known, wanted, |m| m.id, |m| &m.name, |m| m.primary).map(|i| screens[i].id);
        let left_work = (-2560, -200, -40, 1200);
        let right_work = (0, 0, 1920, 1040);
        let left_size = extent(Widget::Clock, left.scale);
        let right_size = extent(Widget::Music, right.scale);
        let remembered = relative(left_work, left_size, (-1840, 100), screen_key(&displays, left.id, &left.name));
        let other = relative(right_work, right_size, (820, 420), screen_key(&displays, right.id, &right.name));
        assert_eq!(choose(&[left.clone(), right.clone()], &displays, &remembered.screen), Some(11));
        assert_eq!(choose(&[left.clone(), right.clone()], &displays, &other.screen), Some(22));
        assert_eq!(at(left_work, left_size, &remembered), (-1840, 100));
        assert_eq!(at(right_work, right_size, &other), (820, 420));

        // The unplugged card temporarily uses the primary screen; its placement stays unchanged.
        assert_eq!(choose(std::slice::from_ref(&right), &displays[1..], &remembered.screen), Some(22));
        let fallback = at(right_work, left_size, &remembered);
        assert!(fallback.0 >= right_work.0 && fallback.1 >= right_work.1);
        assert!(fallback.0 + left_size.0 <= right_work.2 && fallback.1 + left_size.1 <= right_work.3);

        // Windows assigns different DISPLAYn names on reconnection, and the left DPI changes.
        let returned_left = Monitor { id: 33, name: "DISPLAY1".into(), scale: 1.5, ..left };
        let returned_right = Monitor { id: 44, name: "DISPLAY2".into(), ..right };
        let reconnected = [Display { monitor: 33, key: "left-device".into(), name: "Left".into() }, Display { monitor: 44, key: "right-device".into(), name: "Right".into() }];
        let screens = [returned_left, returned_right];
        assert_eq!(choose(&screens, &reconnected, &remembered.screen), Some(33));
        assert_eq!(choose(&screens, &reconnected, &other.screen), Some(44));
        let restored_size = extent(Widget::Clock, screens[0].scale);
        let restored = at(left_work, restored_size, &remembered);
        assert!(restored.0 >= left_work.0 && restored.1 >= left_work.1);
        assert!(restored.0 + restored_size.0 <= left_work.2);
        assert!(restored.1 + restored_size.1 <= left_work.3);
        assert_eq!(choose(&screens, &reconnected, "DISPLAY2"), Some(44)); // Old saved placements still load.
        let unnamed = [Display { monitor: 33, key: String::new(), name: "Virtual".into() }];
        assert_eq!(screen_key(&unnamed, 33, "DISPLAY1"), "DISPLAY1");
        assert_eq!(choose(&screens, &unnamed, ""), Some(44));
    }
    #[test]
    fn captured_mouse_messages_keep_signed_offsets_outside_the_widget() {
        assert_eq!(mouse_point(LPARAM(0x0010_fffc)), (-4, 16));
        assert_eq!(mouse_point(LPARAM(-65524)), (12, -1));
        assert_eq!(mouse_point(LPARAM(0x8000_8000u32 as isize)), (-32768, -32768));
    }
    #[test]
    fn dragging_or_moving_a_locked_widget_cannot_activate_a_button() {
        let mut d = Drag { window: 77, origin: (170, 90), grip: (70, 10), moved: false, locked: false };
        assert_eq!(d.finish((171, 91)), Event::Click(77, (70, 10)));
        assert_eq!(d.finish((270, 110)), Event::Dropped(77, (200, 100), (270, 110)));
        d.position((400, 100));
        assert_eq!(d.finish(d.origin), Event::Dropped(77, (100, 80), d.origin));
        d.locked = true;
        assert_eq!(d.finish((270, 110)), Event::Cancelled(77));
    }
    #[test]
    fn native_windows_render_receive_actions_move_and_disappear() -> Result<()> {
        use windows::Win32::System::WinRT::*;
        let _queue = unsafe {
            RoInitialize(RO_INIT_SINGLETHREADED)?;
            CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?
        };
        let mut st = state();
        st.cfg.bar.order = vec![Island::Pill];
        st.weather = None;
        st.cfg.bar.left.clear();
        st.cfg.bar.right.clear();
        st.track = Some(crate::state::tests::track("test", true));
        let m = Monitor { id: 1, name: "virtual".into(), x: -28000, y: -28000, w: 1280, h: 800, scale: 1.25, primary: true };
        // Private test window class, separate from the shell's registered pair.
        let (show, input) = (window()?, window()?);
        let mut s = Overlay::inside(&smooth_compose::Gfx::new()?, &st, &m, show.0, input.0, true, true)?;
        std::mem::forget((show, input)); // now owned by Overlay
        let motion = Motion::default();
        s.side = Side::Here;
        let mut shown = Shown::default();
        s.refresh(&st, motion, &shown, topic::ALL)?;
        let from = s.island(Island::Pill).unwrap();
        shown.panel = Some(Panel { what: crate::extras::activities::PANEL, monitor: 1, from });
        s.refresh(&st, motion, &shown, topic::VIEW)?;
        assert!([Slot::Bar(Island::Pill), Slot::Pop].into_iter().any(|slot| s.surface(slot).is_some_and(|f| f.what == crate::extras::activities::PANEL)));
        shown.panel = None;
        s.refresh(&st, motion, &shown, topic::VIEW)?;
        assert_eq!(s.surface(Slot::Bar(Island::Pill)).unwrap().what, What::Island(Island::Pill));
        let mut desktop = Desktop::default();
        for k in [Widget::Clock, Widget::Weather, Widget::Music, Widget::System] {
            st.extras.kept.widgets.insert(k, Placement { screen: "unplugged".into(), x: 0.25, y: 0.5 });
        }
        let (link, rx) = Link::new(s.show);
        let screens = [s];
        desktop.sync(&screens, &st, motion, topic::ALL, &link);
        assert_eq!(desktop.0.len(), 4);
        let card = desktop.0.iter().find(|c| c.kind == Widget::Music).unwrap();
        assert_eq!(card.monitor, 1);
        let h = card.window.0;
        let weather = desktop.0.iter().find(|c| c.kind == Widget::Weather).unwrap();
        assert!(matches!(weather.action((30, 30)), Some(Act::Open(What::Settings(crate::state::Page::Feeds)))));
        let style = WINDOW_EX_STYLE(unsafe { GetWindowLongW(hwnd(h), GWL_EXSTYLE) } as u32);
        assert!(style.contains(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) && !style.contains(WS_EX_TOPMOST));
        assert!(unsafe { IsWindowVisible(hwnd(h)) }.as_bool());
        desktop.above_shell(&[h]);
        assert!(!smooth_platform::wins::behind_desktop().contains(&h));
        assert_eq!(unsafe { GetWindowLongW(hwnd(h), GWL_EXSTYLE) } as u32 & WS_EX_TOPMOST.0, 0);
        let btn = card.surface.page.out.spots.iter().find(|s| matches!(s.act, Act::Media(_))).unwrap();
        let pt = ((btn.r.cx() * card.scale) as i32, (btn.r.cy() * card.scale) as i32);
        assert!(matches!(card.action(pt), Some(Act::Media(_))));
        assert!(matches!(card.action((30, 30)), Some(Act::Open(What::Player))));
        unsafe {
            SendMessageW(hwnd(h), WM_RBUTTONUP, None, None);
        }
        assert!(matches!(rx.try_recv(),Ok(Msg::Extra(News::Desktop(Event::Menu(id,_))))if id==h));
        st.extras.kept.widgets.get_mut(&Widget::Music).unwrap().x = 1.0;
        st.track = None;
        desktop.sync(&screens, &st, motion, topic::MEDIA | topic::VIEW, &link);
        let mut r = RECT::default();
        unsafe {
            GetWindowRect(hwnd(h), &mut r)?;
        }
        assert_eq!(r.right, screens[0].m.x + screens[0].m.w);
        assert!(matches!(desktop.0.iter().find(|c| c.kind == Widget::Music).unwrap().action(pt), Some(Act::Open(What::Extra(Extra::Activities)))));
        st.extras.modes.private = true;
        desktop.sync(&screens, &st, motion, topic::ALL, &link);
        assert!(desktop.0.is_empty() && !unsafe { IsWindow(Some(hwnd(h))) }.as_bool());
        assert_eq!(st.extras.kept.widgets.len(), 4);
        Ok(())
    }
}
