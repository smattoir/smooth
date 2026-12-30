//! A look into the file that is chosen in Explorer or on the desktop: Space opens it, the arrow keys go on to the next one,
//! Space or Esc closes it. Explorer keeps the keyboard all the while.
//!
//! The way it is done comes from PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
pub(crate) mod chosen;
pub mod film;
mod guests;
pub mod handler;
mod keys;
mod pack;
pub mod pages;
pub(crate) mod picture;
mod read;

pub use read::{lines, look_at, wide, Body, Item, Seen, TAB};

use smooth_platform::util::hwnd;
use smooth_platform::{wins, Post};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::time::Duration;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

/// What the interface is told.
#[derive(Clone, Debug)]
pub enum News {
    /// This is to be shown, and whether there is something to go back to.
    Here(Box<Seen>, bool),
    /// It is over.
    Gone,
    /// What was asked for with `chosen`: the file on show, and all that are chosen with it.
    Chosen(String, Vec<String>),
}
/// What the thread that reads is asked for.
enum Ask {
    /// Space at the files.
    Look,
    /// Something in the folder that is shown.
    Into(String),
    Back,
    /// The same once more, without the program that was to show it.
    Plain,
    /// Which files are chosen besides the one on show.
    Chosen,
}

/// The window whose file is shown, or nothing.
static OPEN: AtomicIsize = AtomicIsize::new(0);
/// Goes up when it is over, so that a file that was still being read does not come after.
static TURN: AtomicU32 = AtomicU32::new(0);

fn is_open() -> Option<isize> {
    Some(OPEN.load(SeqCst)).filter(|w| *w != 0)
}
fn over(post: Option<&Post<News>>) {
    TURN.fetch_add(1, SeqCst);
    if OPEN.swap(0, SeqCst) != 0 {
        if let Some(p) = post {
            p(News::Gone);
        }
    }
}

/// While this is there, Space shows files.
pub struct Look {
    ask: Sender<Ask>,
    _keys: keys::Keys,
}
impl Look {
    pub fn start(post: Post<News>) -> Option<Look> {
        let (ask, asked) = channel();
        let p = post.clone();
        // Explorer speaks only to a thread of this kind.
        let work = move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            work(asked, p);
            CoUninitialize();
        };
        std::thread::Builder::new().name("look".into()).spawn(work).ok()?;
        Some(Look { _keys: keys::Keys::start(ask.clone(), post)?, ask })
    }
    pub fn into(&self, path: String) {
        let _ = self.ask.send(Ask::Into(path));
    }
    pub fn back(&self) {
        let _ = self.ask.send(Ask::Back);
    }
    /// Ask for everything that is chosen.
    pub fn chosen(&self) {
        let _ = self.ask.send(Ask::Chosen);
    }
    /// The program that was to show it could not. Its words can still be read, or its icon seen.
    pub fn plain(&self) {
        let _ = self.ask.send(Ask::Plain);
    }
}
impl Drop for Look {
    fn drop(&mut self) {
        close();
        guests::leave();
    }
}
/// The interface shows it no longer.
pub fn close() {
    over(None);
}
/// Something is shown.
pub fn open() -> bool {
    is_open().is_some()
}
/// The window whose file is shown, or 0.
pub fn window() -> isize {
    OPEN.load(SeqCst)
}

/// How often it is looked whether another file is chosen, while one is shown.
const FOLLOW: Duration = Duration::from_millis(150);
/// So long after the last key or click, in milliseconds, nothing more comes of it. An answer of Explorer counts by when it was
/// asked: with much to do it takes seconds, and by then the next key may have been pressed.
const SETTLED: i32 = 1000;

struct Now {
    turn: u32,
    window: isize,
    /// What is chosen in Explorer.
    chosen: String,
    /// What was shown before, on the way through folders. The last is where back leads.
    trail: Vec<String>,
    /// What is shown.
    path: String,
    /// When Explorer was asked the question it answered last.
    asked: u32,
}

/// Whether another file may be chosen since Explorer was last asked. The clock begins again every seven weeks.
fn unsettled(asked: u32, last_input: u32) -> bool {
    (asked.wrapping_sub(last_input) as i32) < SETTLED
}
fn last_input() -> u32 {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    let _ = unsafe { GetLastInputInfo(&mut i) };
    i.dwTime
}
/// The Space has only just gone to Explorer, and may choose a file there first.
fn first(window: isize) -> Option<String> {
    (0..5).find_map(|i| {
        std::thread::sleep(Duration::from_millis(if i == 0 { 0 } else { 30 }));
        chosen::chosen(window)
    })
}
fn work(asked: Receiver<Ask>, post: Post<News>) {
    let mut now: Option<Now> = None;
    loop {
        // While nothing is shown nothing runs.
        let ask = match &now {
            None => asked.recv().map(Some).map_err(|_| RecvTimeoutError::Disconnected),
            Some(_) => asked.recv_timeout(FOLLOW).map(Some).or_else(|e| if e == RecvTimeoutError::Timeout { Ok(None) } else { Err(e) }),
        };
        let Ok(ask) = ask else { return };
        let turn = TURN.load(SeqCst);
        now = now.filter(|n| n.turn == turn);
        // Reads it, and shows it unless all is over by then.
        let show = |path: &str, window: isize, back: bool, theirs: bool| {
            let seen = look_at(path, theirs);
            let still = TURN.load(SeqCst) == turn && wins::foreground() == window;
            if still {
                OPEN.store(window, SeqCst);
                post(News::Here(Box::new(seen), back));
            }
            still
        };
        match (ask, &mut now) {
            (Some(Ask::Look), Some(_)) => {
                over(Some(&post));
                now = None;
            }
            (Some(Ask::Look), None) => {
                let (window, asked) = (wins::foreground(), unsafe { GetTickCount() });
                let Some(chosen) = Some(window).filter(|w| keys::shows_files(hwnd(*w))).and_then(first) else { continue };
                if show(&chosen, window, false, true) {
                    now = Some(Now { turn, window, path: chosen.clone(), chosen, trail: vec![], asked });
                }
            }
            (Some(Ask::Into(path)), Some(n)) => {
                n.trail.push(std::mem::replace(&mut n.path, path));
                show(&n.path, n.window, true, true);
            }
            (Some(Ask::Back), Some(n)) => {
                if let Some(path) = n.trail.pop() {
                    n.path = path;
                    show(&n.path, n.window, !n.trail.is_empty(), true);
                }
            }
            (Some(Ask::Plain), Some(n)) => {
                show(&n.path, n.window, !n.trail.is_empty(), false);
            }
            (Some(Ask::Chosen), Some(n)) => {
                let all = Some(chosen::all(n.window)).filter(|all| all.contains(&n.path));
                post(News::Chosen(n.path.clone(), all.unwrap_or_else(|| vec![n.path.clone()])));
            }
            (None, Some(n)) if keys::elsewhere(n.window) => over(Some(&post)),
            (None, Some(n)) if unsettled(n.asked, last_input()) => {
                n.asked = unsafe { GetTickCount() };
                if let Some(path) = chosen::chosen(n.window).filter(|p| *p != n.chosen) {
                    if show(&path, n.window, false, true) {
                        n.trail.clear();
                        (n.chosen, n.path) = (path.clone(), path);
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_is_asked_until_an_answer_is_newer_than_the_last_key() {
        assert!(unsettled(5000, 5000) && unsettled(5900, 5000));
        assert!(!unsettled(6000, 5000) && !unsettled(90_000, 5000));
        // It took its time to answer, and another key was pressed meanwhile.
        assert!(unsettled(5000, 6500));
        // The clock has begun again.
        assert!(unsettled(u32::MAX - 100, 300) && !unsettled(1200, u32::MAX - 100));
    }
}
