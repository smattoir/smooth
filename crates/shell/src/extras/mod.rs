//! What this fork adds, as it is shown. Smooth knows of it through one entry in each of its lists, `What::Extra`, `Act::Extra`
//! and so on, and through a few single lines. So a new version of Smooth can be taken over without anybody's help.
pub mod look;
pub mod pad;
pub mod signs;

use crate::acts::At;
use crate::app::{file, App, Tick};
use crate::jobs::Msg;
use crate::state::{Page, State, What};
use crate::ui::{Ctx, Ui};
use crate::views::topic;
use smooth_core::store::{self, Writer};
use smooth_extras::kept::Kept;
use smooth_platform::keys;
use std::collections::HashSet;
use std::sync::atomic::Ordering::Relaxed;
use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;

const KEPT: &str = "extras.json";
const NOTES: &str = "notes.json";

/// A panel of ours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extra {
    /// What is in the file that is chosen in Explorer.
    Look,
}
/// What can be clicked in them.
#[derive(Clone, Debug)]
pub enum Do {
    Look(look::Step),
    Pad(pad::Step),
    Sign(signs::Pick),
}
/// What is written in them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Text {
    /// A new note, in a line.
    Jot,
    /// The note that is open.
    Note,
}
/// What is dragged in them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bar {
    /// Where the film is.
    Film,
}
/// What happens at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beat {
    /// The film has gone on.
    Film,
    /// What was on show is out of sight.
    Gone,
    /// Write where the user was writing.
    Type,
    /// Nobody said that a note is really to go.
    Asks,
    /// The bar has been in one place for long enough.
    Drift,
    /// Nobody may be there any more, or somebody again.
    Idle,
    /// To the disk.
    Keep,
}
/// What arrives from other threads.
pub enum News {
    Look(look::Told),
    /// Signs that this Windows has no picture for.
    Missing(HashSet<usize>),
    /// The disk may be full.
    NotSaved,
}

/// What there is to show. A part of the state.
#[derive(Default)]
pub struct Shows {
    pub look: Option<look::Shown>,
    pub signs: signs::Signs,
    pub pad: pad::Pad,
    pub kept: Kept,
}
/// What is behind it. A part of the program.
#[derive(Default)]
pub struct Own {
    look: look::Own,
    signs: signs::Own,
    pad: pad::Own,
    pub still: crate::overlay::still::Own,
    /// Whether what was kept has been read, and whether it has changed since.
    read: bool,
    changed: bool,
    writer: Option<Writer>,
}

impl Page {
    /// All pages of the settings, ours before the last one.
    pub const EVERY: [Page; Page::ALL.len() + 1] = {
        let (mut all, last) = ([Page::Extras; Page::ALL.len() + 1], Page::ALL.len() - 1);
        let mut i = 0;
        while i <= last {
            all[if i == last { i + 1 } else { i }] = Page::ALL[i];
            i += 1;
        }
        all
    };
}

pub fn title(st: &State, e: Extra) -> String {
    match e {
        Extra::Look => look::title(st),
    }
}
/// The parts of the state they are about.
pub const TOPICS: u32 = topic::VIEW | topic::ICONS | topic::EDIT;
/// As in `views::key`: the panel, and the list in it.
pub fn key(st: &State, e: Extra) -> (String, String) {
    match e {
        Extra::Look => (format!("look{}", look::path(st)), String::new()),
    }
}
pub fn size(st: &State, ctx: Ctx, e: Extra) -> (f32, f32) {
    match e {
        Extra::Look => look::size(st, ctx),
    }
}
pub fn draw(ui: &mut Ui, e: Extra) {
    match e {
        Extra::Look => look::draw(ui),
    }
}
pub fn body(ui: &mut Ui, e: Extra) {
    match e {
        Extra::Look => look::body(ui),
    }
}
/// One of our panels to be drawn into a file, see `render`: `look=C:\some\file`, `signs`, `signs=` with what is searched for,
/// `notes` or `note`.
pub fn pose(st: &mut State, name: &str) -> Option<What> {
    let (view, what) = name.split_once('=').unwrap_or((name, ""));
    match view {
        "look" => {
            look::show(st, what);
            Some(What::Extra(Extra::Look))
        }
        "signs" => {
            signs::show(st, what);
            Some(What::Clips)
        }
        "notes" | "note" => {
            pad::show(st, view == "note");
            Some(What::Home)
        }
        _ => None,
    }
}
/// The picture for one of our keys, or `None` if it is none of ours. Slow.
pub fn picture(key: &str) -> Option<Option<smooth_platform::image::Pixels>> {
    key.strip_prefix(look::PICTURES).map(look::picture)
}

impl App {
    /// Start and stop whatever costs something. After every painting. `lit`: the screens are on.
    pub fn mind_extras(&mut self, lit: bool) {
        if !std::mem::replace(&mut self.extras.read, true) {
            self.st.extras.kept = store::load(&file(KEPT));
            self.st.extras.pad.notes = store::load(&file(NOTES));
        }
        let x = &self.st.cfg.extras;
        keys::EMOJI.store(x.emoji && x.emoji_key && !self.run.trial && !self.run.hands_off, Relaxed);
        self.mind_look();
        self.mind_pad();
        self.mind_still(lit);
    }
    /// Something is different that is to be remembered.
    pub fn keep_extras(&mut self) {
        self.extras.changed = true;
        self.after(Tick::Extra(Beat::Keep), 800);
    }
    /// `now`: the program or the computer may be gone in a moment.
    pub fn save_extras(&mut self, now: bool) {
        let link = self.link.clone();
        let own = &mut self.extras;
        if !own.changed && !own.pad.changed && own.writer.is_none() {
            return;
        }
        let to = own.writer.get_or_insert_with(|| Writer::new(move |_| link.send(Msg::Extra(News::NotSaved))));
        if std::mem::take(&mut own.changed) {
            let _ = to.save(file(KEPT), &self.st.extras.kept);
        }
        if std::mem::take(&mut own.pad.changed) {
            let _ = to.save(file(NOTES), &self.st.extras.pad.notes);
        }
        if now {
            to.finish();
        }
    }
    pub fn extra(&mut self, d: Do, _at: At) {
        match d {
            Do::Look(s) => self.look_step(s),
            Do::Pad(s) => self.pad_step(s),
            Do::Sign(p) => self.signs_step(p),
        }
    }
    pub fn extra_news(&mut self, n: News) {
        match n {
            News::Look(n) => self.look_told(n),
            News::Missing(m) => self.signs_missing(m),
            News::NotSaved => {
                (self.extras.changed, self.extras.pad.changed) = (true, true);
                self.later(Tick::Extra(Beat::Keep), 30_000);
            }
        }
    }
    pub fn extra_beat(&mut self, b: Beat) {
        match b {
            Beat::Film => self.film_went_on(),
            Beat::Gone => self.look_gone(),
            Beat::Type => self.go_on_typing(),
            Beat::Asks => self.pad_kept(),
            Beat::Drift => self.move_bar(),
            Beat::Idle => self.look_for_somebody(),
            Beat::Keep => self.save_extras(false),
        }
    }
    /// Enter in one of our fields.
    pub fn extra_submit(&mut self, t: Text, text: &str) {
        if t == Text::Jot {
            self.jot(text);
        }
    }
    pub fn extra_edited(&mut self, t: Text) {
        if t == Text::Note {
            self.note_edited();
        }
    }
    /// A key that may mean something in a list or a page of ours. `None`: it does not.
    pub fn extra_key(&mut self, k: VIRTUAL_KEY, ctrl: bool) -> Option<bool> {
        self.pad_key(k, ctrl).or_else(|| self.signs_key(k, ctrl))
    }
    pub fn extra_slide(&mut self, b: Bar, v: f32) {
        match b {
            Bar::Film => self.film_to(v),
        }
    }
    /// Our own windows have come to the front.
    pub fn extras_raised(&self) {
        self.extras.look.raise();
    }
}
