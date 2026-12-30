//! The windows of other programs: a line around the one in front, their title bars, their corners, and Explorer as glass.
//!
//! No code goes into those programs. Windows is asked to draw the frames of their windows in another way, and what it cannot draw
//! is in windows of our own right below theirs, see `under`. What was changed about a window is noted at the window itself, so
//! that whoever comes later can undo it, also after a crash.
pub mod cursors;
pub mod dress;
mod explorer;
mod hawk;
pub mod system;
mod under;
pub mod windhawk;

use dress::{dress, takes, About, Dress, Want, USUAL};
use smooth_core::extras::Outline;
use smooth_platform::util::{hwnd, id};
use smooth_platform::wins;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use under::{Under, Unders};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The note at a window that was changed: which of the things below, and what they were before.
const NOTE: PCWSTR = w!("Smooth.Changed");
const CHANGED: usize = 1;
const DARK_KNOWN: usize = 2;
const WAS_DARK: usize = 4;
const SHEER: usize = 8;
const LINED: usize = 16;
const COLOURED: usize = 32;
/// These two have what it was in three bits of the note, from the second number on.
const BACKED: (usize, u32) = (64, 8);
const CORNERED: (usize, u32) = (128, 11);
/// Something else is wanted, or something was missed.
const LOOK: u32 = WM_APP + 1;
/// So high is the smallest title bar of Windows, in pixels.
const BAR: i32 = 14;

fn set<T>(h: HWND, what: DWMWINDOWATTRIBUTE, v: T) {
    // It may be gone, or belong to an administrator.
    let _ = unsafe { DwmSetWindowAttribute(h, what, &v as *const T as _, size_of::<T>() as u32) };
}
fn number(h: HWND, what: DWMWINDOWATTRIBUTE) -> Option<u32> {
    let mut v = 0u32;
    unsafe { DwmGetWindowAttribute(h, what, &mut v as *mut _ as _, 4).ok().map(|()| v) }
}
fn is_dark(h: HWND) -> Option<bool> {
    let mut v = BOOL(0);
    unsafe { DwmGetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &mut v as *mut _ as _, 4).ok().map(|()| v.as_bool()) }
}
/// The window without its shadow.
fn frame(h: HWND) -> Option<RECT> {
    let mut r = RECT::default();
    unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).ok()? };
    (r.right > r.left && r.bottom > r.top).then_some(r)
}
fn seen(h: HWND) -> bool {
    let mut cloaked = 0u32;
    unsafe {
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        cloaked == 0 && IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool()
    }
}
fn eligible(h: HWND) -> bool {
    unsafe {
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        GetAncestor(h, GA_ROOT) == h
            && IsWindowVisible(h).as_bool()
            && wins::pid(h) != std::process::id()
            && takes(&wins::class(h), GetWindowLongW(h, GWL_STYLE) as u32, GetWindowLongW(h, GWL_EXSTYLE) as u32, owned)
    }
}
/// Whether Windows draws the title bar. While it is minimised nobody can tell.
fn has_bar(h: HWND) -> Option<bool> {
    let f = frame(h).filter(|_| unsafe { !IsIconic(h).as_bool() })?;
    let mut p = POINT::default();
    unsafe { windows::Win32::Graphics::Gdi::ClientToScreen(h, &mut p).as_bool().then_some(p.y - f.top >= BAR) }
}
fn all() -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
        TRUE
    }
    let mut v: Vec<HWND> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)) };
    v
}

/// Bring a window from how it is to how it should be.
fn change(h: HWND, was: Dress, to: Dress) {
    unsafe {
        let mut note = GetPropW(h, NOTE).0 as usize;
        if to != Dress::default() && note & CHANGED == 0 {
            note |= CHANGED;
        }
        if to.dark.is_some() && note & DARK_KNOWN == 0 {
            if let Some(d) = is_dark(h) {
                note |= DARK_KNOWN | if d { WAS_DARK } else { 0 };
            }
        }
        for (bit, now) in [(LINED, to.border.is_some()), (COLOURED, to.caption.is_some() || to.text.is_some())] {
            note |= if now { bit } else { 0 };
        }
        for ((bit, at), now, what) in [(BACKED, to.backdrop, DWMWA_SYSTEMBACKDROP_TYPE), (CORNERED, to.corner, DWMWA_WINDOW_CORNER_PREFERENCE)] {
            if now.is_some() && note & bit == 0 {
                note |= bit | (number(h, what).unwrap_or(0) as usize & 7) << at;
            }
        }
        let layered = GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED.0 != 0;
        // One that is layered by itself knows why.
        let sheer = to.alpha.is_some() && (note & SHEER != 0 || !layered);
        if sheer {
            note |= SHEER;
        }
        // First the note, then the change.
        if note & CHANGED != 0 && SetPropW(h, NOTE, Some(HANDLE(note as _))).is_err() {
            return;
        }
        let before = |(_, at): (usize, u32)| (note >> at & 7) as u32;
        for (a, b, what, bit, usual) in [
            (was.border, to.border, DWMWA_BORDER_COLOR, LINED, USUAL),
            (was.caption, to.caption, DWMWA_CAPTION_COLOR, COLOURED, USUAL),
            (was.text, to.text, DWMWA_TEXT_COLOR, COLOURED, USUAL),
            (was.backdrop, to.backdrop, DWMWA_SYSTEMBACKDROP_TYPE, BACKED.0, before(BACKED)),
            (was.corner, to.corner, DWMWA_WINDOW_CORNER_PREFERENCE, CORNERED.0, before(CORNERED)),
        ] {
            // What was never touched stays as its program wants it.
            if a != b && note & bit != 0 {
                set(h, what, b.unwrap_or(usual));
            }
        }
        if was.dark != to.dark {
            match to.dark {
                Some(d) => set(h, DWMWA_USE_IMMERSIVE_DARK_MODE, BOOL(d as i32)),
                None if note & DARK_KNOWN != 0 => set(h, DWMWA_USE_IMMERSIVE_DARK_MODE, BOOL((note & WAS_DARK != 0) as i32)),
                None => {}
            }
        }
        if was.alpha != to.alpha {
            if sheer {
                if !layered {
                    SetWindowLongW(h, GWL_EXSTYLE, GetWindowLongW(h, GWL_EXSTYLE) | WS_EX_LAYERED.0 as i32);
                }
                let _ = SetLayeredWindowAttributes(h, COLORREF(0), to.alpha.unwrap_or(255), LWA_ALPHA);
            } else if note & SHEER != 0 {
                solid(h);
                let _ = SetPropW(h, NOTE, Some(HANDLE((note & !SHEER) as _)));
            }
        }
        if to == Dress::default() {
            let _ = RemovePropW(h, NOTE);
        }
    }
}
fn solid(h: HWND) {
    unsafe {
        let _ = SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA);
        SetWindowLongW(h, GWL_EXSTYLE, GetWindowLongW(h, GWL_EXSTYLE) & !(WS_EX_LAYERED.0 as i32));
    }
}
/// Every window gets back what it had, by the notes at them. For after a crash, and when it is all over.
pub fn give_back() {
    for h in all().into_iter().filter(|h| unsafe { GetPropW(*h, NOTE).0 as usize } & CHANGED != 0) {
        let every = Dress { border: Some(0), caption: Some(0), text: Some(0), dark: Some(true), backdrop: Some(9), corner: Some(9), alpha: Some(1) };
        change(h, every, Dress::default());
    }
}

struct Pane {
    now: Dress,
    bar: Option<bool>,
    explorer: bool,
    full: bool,
    /// It has no frame for now, like a film in full screen.
    bare: bool,
    under: Option<Under>,
}
struct Room {
    want: Want,
    /// Only these, for trying things out.
    only: Option<Vec<isize>>,
    panes: HashMap<isize, Pane>,
    front: isize,
    /// Listens to the threads of the windows we have something below.
    moves: HashMap<u32, HWINEVENTHOOK>,
    unders: Option<Unders>,
}
impl Room {
    fn takes(&self, h: HWND) -> bool {
        self.only.as_ref().is_none_or(|o| o.contains(&id(h))) && eligible(h)
    }
    /// See that a window looks as it should.
    fn see(&mut self, h: HWND) {
        let key = id(h);
        if !self.takes(h) {
            // Hidden ones come back. One that is seen has put its frame away: without the glass below nothing may shine through.
            if let Some(p) = self.panes.get_mut(&key) {
                p.under = None;
                if unsafe { IsWindowVisible(h).as_bool() } {
                    (p.bare, p.full) = (true, wins::fullscreen(key).is_some());
                    change(h, std::mem::take(&mut p.now), Dress::default());
                }
            }
            return;
        }
        let pane = self.panes.entry(key).or_insert_with(|| Pane { now: Dress::default(), bar: None, explorer: wins::class(h) == "CabinetWClass", full: false, bare: false, under: None });
        pane.bare = false;
        pane.bar = pane.bar.or_else(|| has_bar(h));
        pane.full = wins::fullscreen(key).is_some();
        let to = dress(&self.want, About { bar: pane.bar == Some(true), explorer: pane.explorer, front: key == self.front, full: pane.full });
        if to != pane.now {
            change(h, pane.now, to);
            pane.now = to;
        }
        self.lay(h);
    }
    /// What lies below a window: the glass, and the line around it.
    fn lay(&mut self, h: HWND) {
        let key = id(h);
        let (max, full) = (unsafe { IsZoomed(h).as_bool() }, wins::fullscreen(key).is_some());
        if self.panes.get(&key).is_some_and(|p| p.full != full) {
            return self.see(h);
        }
        let Some(pane) = self.panes.get_mut(&key) else { return };
        let line = matches!(self.want.outline, Outline::Thick | Outline::Glass) && key == self.front && !max;
        let glass = pane.now.alpha.is_some();
        let at = frame(h).filter(|_| (line || glass) && !full && seen(h));
        match at {
            Some(at) => {
                if pane.under.is_none() {
                    pane.under = self.unders.as_ref().and_then(|u| u.make().ok());
                }
                if let Some(u) = &mut pane.under {
                    let _ = u.put(h, at, &self.want, line, glass, max);
                }
            }
            None => pane.under = None,
        }
        self.listen();
    }
    /// Whether something else came between a window and what lies below it. A busy program comes forward only after Windows said
    /// so, and one can also be raised without any word of it. What is behind would then be seen through it, and sharp.
    fn mend(&mut self) {
        // Nobody says either when a film leaves the full screen.
        let other = |(h, p): &(&isize, &Pane)| p.full != wins::fullscreen(**h).is_some() || p.bare && eligible(hwnd(**h));
        let other: Vec<isize> = self.panes.iter().filter(other).map(|(h, _)| *h).collect();
        for h in other {
            self.see(hwnd(h));
        }
        let torn = |(h, p): &(&isize, &Pane)| (p.now.alpha.is_some() || p.under.is_some()) && !p.full && seen(hwnd(**h)) && !p.under.as_ref().is_some_and(|u| u.is_below(hwnd(**h)));
        let torn: Vec<isize> = self.panes.iter().filter(torn).map(|(h, _)| *h).collect();
        for h in torn {
            self.lay(hwnd(h));
        }
    }
    fn listen(&mut self) {
        let wanted: Vec<u32> = self.panes.iter().filter(|(_, p)| p.under.is_some()).map(|(h, _)| unsafe { GetWindowThreadProcessId(hwnd(*h), None) }).collect();
        self.moves.retain(|t, hook| wanted.contains(t) || unsafe { !UnhookWinEvent(*hook).as_bool() });
        let e = EVENT_OBJECT_LOCATIONCHANGE;
        for t in wanted.into_iter().filter(|t| *t != 0) {
            self.moves.entry(t).or_insert_with(|| unsafe { SetWinEventHook(e, e, None, Some(told), 0, t, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS) });
        }
    }
    fn front(&mut self, h: HWND) {
        // While one of ours is there, the last one stays the one that stands out.
        if wins::pid(h) == std::process::id() {
            return;
        }
        let was = std::mem::replace(&mut self.front, id(h));
        for h in [was, self.front] {
            if h != 0 {
                self.see(hwnd(h));
            }
        }
    }
    fn every(&mut self) {
        self.panes.retain(|h, _| unsafe { IsWindow(Some(hwnd(*h))).as_bool() });
        for h in all() {
            self.see(h);
        }
    }
    fn wish(&mut self, w: Want) {
        self.want = w;
        self.every();
    }
    fn end(&mut self) {
        for (h, p) in self.panes.drain() {
            change(hwnd(h), p.now, Dress::default());
        }
        for (_, hook) in self.moves.drain() {
            let _ = unsafe { UnhookWinEvent(hook) };
        }
    }
}
thread_local! {
    static ROOM: RefCell<Option<Room>> = const { RefCell::new(None) };
}
fn with(f: impl FnOnce(&mut Room)) {
    ROOM.with(|r| match r.try_borrow_mut() {
        Ok(mut r) => {
            if let Some(r) = &mut *r {
                f(r)
            }
        }
        // It came in the middle of something else.
        Err(_) => _ = unsafe { PostThreadMessageW(GetCurrentThreadId(), LOOK, WPARAM(0), LPARAM(0)) },
    });
}
unsafe extern "system" fn look_again(_: HWND, _: u32, _: usize, _: u32) {
    with(Room::mend);
}
/// The order of the windows on the desktop changed.
unsafe extern "system" fn reordered(_: HWINEVENTHOOK, _: u32, h: HWND, _: i32, _: i32, _: u32, _: u32) {
    if h == unsafe { GetDesktopWindow() } {
        with(Room::mend);
    }
}
unsafe extern "system" fn told(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, _: u32) {
    if obj != OBJID_WINDOW.0 || child != 0 || h.is_invalid() {
        return;
    }
    with(|r| match ev {
        EVENT_SYSTEM_FOREGROUND => r.front(h),
        EVENT_OBJECT_DESTROY => {
            if r.panes.remove(&id(h)).is_some() {
                r.listen();
            }
        }
        EVENT_OBJECT_LOCATIONCHANGE => {
            if r.panes.get(&id(h)).is_some_and(|p| p.under.is_some()) {
                r.lay(h);
            }
        }
        // Parts of windows come and go all the time.
        _ if unsafe { GetAncestor(h, GA_ROOT) } == h => r.see(h),
        _ => {}
    });
}

/// Looks after the windows until it is dropped. Then they are as before.
pub struct Panes {
    thread: u32,
    want: Arc<Mutex<Option<Want>>>,
    done: Receiver<()>,
}
impl Panes {
    /// `only`: leave all others alone, for trying things out.
    pub fn start(want: Want, only: Option<Vec<isize>>) -> Option<Panes> {
        let ((ready, up), (over, done)) = (channel(), channel());
        let next = Arc::new(Mutex::new(None));
        let new = next.clone();
        let work = move || unsafe {
            let unders = Unders::new().ok();
            let room = Room { want, only, panes: HashMap::new(), front: id(GetForegroundWindow()), moves: HashMap::new(), unders };
            ROOM.set(Some(room));
            let hooks: Vec<_> = [
                (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
                (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
                (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
                (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
            ]
            .map(|(a, b)| SetWinEventHook(a, b, None, Some(told), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS))
            .into();
            let order = SetWinEventHook(EVENT_OBJECT_REORDER, EVENT_OBJECT_REORDER, None, Some(reordered), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
            // For what no event tells.
            let timer = SetTimer(None, 0, 1000, Some(look_again));
            let mut m = MSG::default();
            let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
            let _ = ready.send(GetCurrentThreadId());
            with(Room::every);
            while GetMessageW(&mut m, None, 0, 0).0 > 0 {
                if m.hwnd.is_invalid() && m.message == LOOK {
                    let next = new.lock().unwrap_or_else(|e| e.into_inner()).take();
                    with(|r| match next {
                        Some(w) => r.wish(w),
                        None => r.every(),
                    });
                } else {
                    DispatchMessageW(&m);
                }
            }
            let _ = KillTimer(None, timer);
            hooks.into_iter().chain([order]).for_each(|h| _ = UnhookWinEvent(h));
            if let Some(mut r) = ROOM.take() {
                r.end();
            }
            let _ = over.send(());
        };
        std::thread::Builder::new().name("panes".into()).spawn(work).ok()?;
        up.recv_timeout(Duration::from_secs(3)).ok().map(|thread| Panes { thread, want: next, done })
    }
    pub fn set(&self, w: Want) {
        *self.want.lock().unwrap_or_else(|e| e.into_inner()) = Some(w);
        let _ = unsafe { PostThreadMessageW(self.thread, LOOK, WPARAM(0), LPARAM(0)) };
    }
}
impl Drop for Panes {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        let _ = self.done.recv_timeout(Duration::from_secs(2));
    }
}
