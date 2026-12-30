//! Emojis, signs and faces made of letters, on a page next to what was copied. Which there are and what they are called is in
//! `smooth_extras::emoji`. The page shares the search field with the list of what was copied.
use super::{Beat, Do, News};
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::state::{Act, Field, State, What};
use crate::surface::Place;
use crate::ui::{g, Role, Ui};
use crate::views::topic;
use crate::win;
use smooth_compose::{Align, Bitmap};
use smooth_core::stash::Sort;
use smooth_core::{rect, Rect};
use smooth_extras::brush::{self, Done, How, Key};
use smooth_extras::emoji::{self, Group};
use smooth_extras::lang::xt;
use smooth_platform::{keys, util, wins};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

// The same as in `views::clips`, whose place this page takes.
const PAD: f32 = 18.0;
const TOP: f32 = 44.0;
const FOOT: f32 = 20.0;

const GROUPS: f32 = 36.0;
/// How many stand next to each other, and how high a row is. Faces need more room.
const COLS: usize = 16;
const ROW: f32 = 46.0;
const FACE_COLS: usize = 4;
const FACE_ROW: f32 = 42.0;
/// How many of those used last are remembered.
const RECENT: usize = 48;
/// What stands for the page.
pub const SIGN: char = '\u{E76E}';

#[derive(Clone, Debug)]
pub enum Pick {
    /// Go to the page.
    Open,
    Group(Group),
    /// Write it where the user was writing.
    Type(usize),
    /// The next colour for hands and people.
    Tone,
}

/// The page, as it is shown.
#[derive(Default)]
pub struct Signs {
    pub open: bool,
    group: Option<Group>,
    /// What is listed, as places in `emoji::all`, and which of them is chosen.
    list: Vec<usize>,
    at: usize,
    /// What this Windows has no picture for, once that is known.
    missing: HashSet<usize>,
    /// Chosen with Shift, to be written together with the last one.
    picked: String,
    /// Those that have been painted, for the look they were painted in. Nothing in the place of one that cannot be.
    pictures: HashMap<Key, Option<Rc<Bitmap>>>,
    of: Option<How>,
    /// What was looked for there and not found when the page was drawn, and the look it has now.
    wanted: RefCell<Vec<Key>>,
    how: Cell<Option<How>>,
    /// They are drawn on the spot, however long it takes.
    at_once: bool,
}
impl Signs {
    fn fill(&mut self, list: impl IntoIterator<Item = usize>) {
        self.list = list.into_iter().filter(|i| !self.missing.contains(i)).collect();
        self.list.sort_by_key(|i| emoji::all()[*i].group == Group::Faces);
        self.at = 0;
    }
}
/// Something on its way to the window the user was in.
struct Typing {
    text: String,
    to: isize,
    since: Instant,
    /// Since when that window has the keyboard again.
    there: Option<Instant>,
}
#[derive(Default)]
pub struct Own {
    typing: Option<Typing>,
    /// Whether it was asked what Windows has no picture for.
    asked: bool,
}

/// What stands for a group, and what it is called.
fn sign_of(group: Group) -> (&'static str, &'static str) {
    match group {
        Group::Recent => ("🕘", xt("Recently used")),
        Group::Smileys => ("😀", xt("Smileys")),
        Group::People => ("👋", xt("People")),
        Group::Nature => ("🐻", xt("Animals and nature")),
        Group::Food => ("🍔", xt("Food and drink")),
        Group::Travel => ("🚗", xt("Travel and places")),
        Group::Activities => ("⚽", xt("Activities")),
        Group::Objects => ("💡", xt("Objects")),
        Group::Symbols => ("❤️", xt("Symbols")),
        Group::Flags => ("🏁", xt("Flags")),
        Group::Signs => ("Ω", xt("Special characters")),
        Group::Faces => (":-)", xt("Faces made of letters")),
    }
}
/// Where each of them is in a list that wide: small ones first, and below them the faces, which need more room.
fn places(list: &[usize], w: f32) -> Vec<Rect> {
    let small = list.iter().take_while(|i| emoji::all()[**i].group != Group::Faces).count();
    let below = small.div_ceil(COLS) as f32 * ROW;
    let one = |n: usize| {
        let (n, cols, h, top) = if n < small { (n, COLS, ROW, 0.0) } else { (n - small, FACE_COLS, FACE_ROW, below) };
        let w = w / cols as f32;
        rect((n % cols) as f32 * w, top + (n / cols) as f32 * h, w, h)
    };
    (0..list.len()).map(one).collect()
}
/// The one that is so many rows further down, or up.
fn step(places: &[Rect], mut at: usize, rows: i32) -> usize {
    for _ in 0..rows.abs() {
        let Some(from) = places.get(at) else { return at };
        // They are in the order of the rows, so the next row begins right where this one ends.
        let next = if rows > 0 { places.iter().find(|r| r.y > from.y) } else { places.iter().rev().find(|r| r.y < from.y) };
        let Some(y) = next.map(|r| r.y) else { return at };
        let far = |r: &Rect| (r.cx() - from.cx()).abs();
        at = places.iter().enumerate().filter(|(_, r)| r.y == y).min_by(|a, b| far(a.1).total_cmp(&far(b.1))).map_or(at, |x| x.0);
    }
    at
}

/// The pages over the list of what was copied, with this one among them.
pub fn beside(st: &State, mut pages: Vec<(String, bool, Act)>) -> Vec<(String, bool, Act)> {
    if st.cfg.extras.emoji {
        let on = st.extras.signs.open;
        pages.iter_mut().for_each(|p| p.1 &= !on);
        pages.push((xt("Emojis").into(), on, Act::Extra(Do::Sign(Pick::Open))));
    }
    pages
}
/// For `views::key`: another list under the same chrome.
pub fn key(st: &State) -> (String, String) {
    ("clipsfalse".into(), format!("signs{:?}{}", st.extras.signs.group, !st.draft(Field::Clips).trim().is_empty()))
}

/// Draws the page if it is open, and says whether it is.
pub fn draw(ui: &mut Ui) -> bool {
    let (st, c) = (ui.st, ui.c);
    let s = &st.extras.signs;
    if !s.open {
        return false;
    }
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut top = a.cut_top(TOP);
    let pages = [(Sort::All, xt("All")), (Sort::Pictures, xt("Pictures")), (Sort::Texts, xt("Texts")), (Sort::Files, xt("Files"))];
    let pages = beside(st, pages.into_iter().map(|(s, name)| (name.to_string(), false, Act::Sort(s))).collect());
    let w = pages.iter().map(|s| ui.p.measure(&s.0, 12.5, 600) + 26.0).fold(0.0, f32::max) * pages.len() as f32;
    ui.segments(top.cut_right(w.min(top.w * 0.62)), &pages);
    top.cut_right(10.0);
    ui.field(top, Field::Clips, xt("Search emojis and signs"), Some(g::SEARCH), 15.0);
    a.cut_top(12.0);

    let foot = a.cut_bottom(FOOT);
    a.cut_bottom(12.0);
    self::foot(ui, s, foot);

    let mut groups = a.cut_top(GROUPS);
    a.cut_top(8.0);
    let searching = !st.draft(Field::Clips).trim().is_empty();
    let tone = groups.cut_right(GROUPS);
    let hand = emoji::which("✋").map_or("✋".into(), |i| emoji::all()[i].with(st.cfg.extras.emoji_tone));
    picture(ui, &hand, tone, 18.0);
    ui.spot(tone, xt("Skin colour"), 10.0, Act::Extra(Do::Sign(Pick::Tone))).tip = Some(xt("Skin colour").into());
    let n = Group::ALL.len();
    let step = (groups.w - 12.0) / n as f32;
    for g in Group::ALL {
        let r = groups.cut_left(step).center(GROUPS + 6.0, GROUPS);
        let (sign, name) = sign_of(g);
        let on = !searching && s.group == Some(g);
        if on {
            ui.plate(r, 10.0, c.raised);
        }
        match g {
            Group::Signs => letters(ui, sign, r, 17.0, 400),
            Group::Faces => letters(ui, sign, r, 13.0, 600),
            _ => picture(ui, sign, r, 18.0),
        }
        let spot = ui.spot(r, name, 10.0, Act::Extra(Do::Sign(Pick::Group(g))));
        (spot.role, spot.tip) = (Role::Radio(on), Some(name.into()));
    }

    if s.list.is_empty() {
        if searching {
            ui.empty(a, g::SEARCH, xt("Nothing found"), st.draft(Field::Clips));
        } else {
            ui.empty(a, g::CLOCK, xt("Nothing here yet"), xt("What you use often is here"));
        }
        return true;
    }
    let high = places(&s.list, a.w).last().map_or(0.0, |r| r.bottom());
    ui.out.body = Some((a, high));
    true
}
/// An emoji in the middle of `r`. One that is not painted yet comes into sight when it is, see `smooth_extras::brush`.
fn picture(ui: &Ui, text: &str, r: Rect, size: f32) {
    let s = &ui.st.extras.signs;
    if s.at_once {
        return ui.p.emoji(text, r, size, ui.c.text);
    }
    if !ui.p.sees(r) {
        return;
    }
    let how = How { scale: ui.p.scale, ink: ui.c.text };
    s.how.set(Some(how));
    let key = (size as u8, text.to_string());
    match s.pictures.get(&key).filter(|_| s.of == Some(how)) {
        Some(Some(b)) => {
            // On whole pixels it stays as sharp as it is.
            let whole = |v: f32| (v * how.scale).round() / how.scale;
            let side = b.w as f32 / how.scale;
            let at = r.center(side, side);
            ui.p.image_fit(b, rect(whole(at.x), whole(at.y), side, side), 1.0);
        }
        Some(None) => ui.p.emoji(text, r, size, ui.c.text),
        None => s.wanted.borrow_mut().push(key),
    }
}
/// A sign as it is, with the digits it has.
fn letters(ui: &Ui, s: &str, r: Rect, size: f32, weight: u16) {
    ui.p.verbatim(|| ui.p.text(s, r, Ui::style(size, weight, ui.c.text, Align::Center)));
}
fn foot(ui: &Ui, s: &Signs, mut r: Rect) {
    let c = ui.c;
    let more = !s.picked.is_empty();
    for (key, what) in [("Esc", xt("Close")), ("Shift + Enter", xt("Several")), ("Enter", if more { xt("Insert all") } else { xt("Insert") })] {
        let w = ui.p.measure(what, 11.5, 400) + 4.0;
        ui.right(what, r.cut_right(w), 11.5, 400, c.faint);
        r.cut_right(5.0);
        let k = r.cut_right(ui.p.measure(key, 11.0, 600) + 12.0);
        ui.plate(k, 6.0, c.track);
        ui.center(key, k, 11.0, 600, c.dim);
        r.cut_right(16.0);
    }
    if more {
        let w = (ui.p.measure(&s.picked, 15.0, 400) + 8.0).min(r.w * 0.5);
        let at = r.cut_left(w);
        ui.p.verbatim(|| ui.text(&s.picked, at, 15.0, 400, c.text));
        r.cut_left(10.0);
    }
    if let Some(i) = s.list.get(s.at) {
        ui.text(emoji::name(*i), r, 12.5, 400, c.dim);
    }
}

/// The list, if the page is open.
pub fn body(ui: &mut Ui) -> bool {
    let st = ui.st;
    let s = &st.extras.signs;
    if !s.open {
        return false;
    }
    let tone = st.cfg.extras.emoji_tone;
    for (n, (i, r)) in s.list.iter().zip(places(&s.list, ui.p.area().w)).enumerate() {
        let (r, on) = (r.inset(1.5, 1.5), n == s.at);
        if on {
            ui.out.ring = Some((r, 11.0));
        }
        let spot = ui.spot(r, emoji::name(*i), 11.0, Act::Extra(Do::Sign(Pick::Type(*i))));
        spot.role = Role::Radio(on);
        if ui.p.sees(r) {
            let sign = &emoji::all()[*i];
            match sign.group {
                Group::Faces => letters(ui, sign.text, r, 13.5, 400),
                Group::Signs => letters(ui, sign.text, r, 19.0, 400),
                _ => picture(ui, &sign.with(tone), r, 25.0),
            }
        }
    }
    true
}

impl App {
    /// Whether the page is what is on the screen.
    fn at_signs(&self) -> bool {
        self.st.extras.signs.open && self.panel() == Some(&What::Clips)
    }
    /// Look up what the page shows, from its beginning.
    fn list_signs(&mut self) {
        let recent = &self.st.extras.kept.signs;
        let s = &mut self.st.extras.signs;
        let q = self.st.drafts.get(&Field::Clips).map_or("", |t| t.text.trim());
        let list = match s.group {
            _ if !q.is_empty() => emoji::find(q),
            Some(Group::Recent) | None => recent.iter().filter_map(|t| emoji::which(t)).collect(),
            Some(g) => (0..emoji::all().len()).filter(|i| emoji::all()[*i].group == g).collect(),
        };
        s.fill(list);
        self.reveal = true;
        self.dirty |= topic::VIEW;
    }
    /// Something else was typed into the search. Says whether that was meant for this page.
    pub fn first_sign(&mut self) -> bool {
        if self.st.extras.signs.open {
            self.list_signs();
        }
        self.st.extras.signs.open
    }
    /// From what was copied to this page.
    pub fn open_signs(&mut self) {
        let none = self.st.extras.kept.signs.is_empty();
        let s = &mut self.st.extras.signs;
        s.open = true;
        s.picked.clear();
        s.group = Some(if none { Group::Smileys } else { Group::Recent });
        self.st.peek = false;
        if !std::mem::replace(&mut self.extras.signs.asked, true) {
            let link = self.link.clone();
            util::thread("signs", move || link.send(Msg::Extra(News::Missing(emoji::missing()))));
        }
        self.set_field(Some(Field::Clips));
        self.list_signs();
    }
    /// Win and the full stop.
    pub fn signs_by_key(&mut self) {
        if self.at_signs() {
            return self.close(true);
        }
        self.open(What::Clips, Some(self.here()), None);
        self.open_signs();
    }
    pub fn signs_missing(&mut self, m: HashSet<usize>) {
        if !m.is_empty() {
            self.st.extras.signs.missing = m;
            if self.at_signs() {
                self.list_signs();
            }
        }
    }
    /// After every painting: have painted what the page had to do without.
    pub fn mind_signs(&mut self) {
        let gone = Tick::Extra(Beat::Signs);
        if !self.at_signs() {
            if !self.st.extras.signs.pictures.is_empty() && !self.waiting(gone) {
                brush::stop();
                self.after(gone, 60_000);
            }
            return;
        }
        self.cancel(gone);
        let s = &mut self.st.extras.signs;
        let wanted = s.wanted.take();
        let Some(how) = s.how.get().filter(|_| !wanted.is_empty()) else { return };
        if s.of.replace(how) != Some(how) {
            s.pictures.clear();
        }
        brush::paint(how, wanted, self.link.post(|d| Msg::Extra(News::Painted(d))));
    }
    pub fn signs_painted(&mut self, d: Done) {
        brush::arrived(&d);
        let s = &mut self.st.extras.signs;
        if s.of == Some(d.0) {
            s.pictures.extend(d.1.into_iter().map(|(k, p)| (k, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)))));
            self.dirty |= topic::EDIT;
        }
    }
    /// The page has been closed for a while.
    pub fn signs_gone(&mut self) {
        if !self.at_signs() {
            self.st.extras.signs.pictures = HashMap::new();
        }
    }
    pub fn signs_step(&mut self, p: Pick) {
        match p {
            Pick::Open => self.open_signs(),
            Pick::Group(g) => {
                self.st.extras.signs.group = Some(g);
                self.st.drafts.insert(Field::Clips, Default::default());
                self.list_signs();
            }
            Pick::Tone => {
                let next = (self.st.cfg.extras.emoji_tone + 1) % 6;
                self.set(move |c| c.extras.emoji_tone = next);
            }
            Pick::Type(i) => self.pick_sign(i, win::held(VK_SHIFT)),
        }
    }
    /// `more`: the page stays for another one.
    fn pick_sign(&mut self, i: usize, more: bool) {
        let Some(sign) = emoji::all().get(i) else { return };
        let s = &mut self.st.extras.signs;
        s.picked += &sign.with(self.st.cfg.extras.emoji_tone);
        let recent = &mut self.st.extras.kept.signs;
        recent.retain(|t| t != sign.text);
        recent.insert(0, sign.text.into());
        recent.truncate(RECENT);
        self.keep_extras();
        self.dirty |= topic::VIEW;
        if !more {
            let text = std::mem::take(&mut self.st.extras.signs.picked);
            self.type_there(text);
        }
    }
    /// Go back to the window the user was in, and write it there.
    pub fn type_there(&mut self, text: String) {
        let to = self.before();
        // Windows does not pass keys on to a program that may do more than we may.
        let blocked = to == 0 || !wins::exists(to) || wins::is_shell(wins::pid(util::hwnd(to))) || wins::elevated(wins::pid(util::hwnd(to))) && !wins::elevated(std::process::id());
        if blocked || self.run.hands_off {
            if self.copy(&text) {
                self.close(true);
                self.say(xt("Copied"), &text);
            }
            return;
        }
        self.close(false);
        wins::activate(to);
        self.extras.signs.typing = Some(Typing { text, to, since: Instant::now(), there: None });
        self.later(Tick::Extra(Beat::Type), 0);
    }
    /// The next step on the way, as in `clips::go_on_pasting`: an Enter that is still down would send a message there.
    pub fn go_on_typing(&mut self) {
        let Some(mut t) = self.extras.signs.typing.take() else { return };
        if t.since.elapsed() > Duration::from_secs(3) || !wins::exists(t.to) {
            if self.copy(&t.text) {
                self.say(xt("Copied"), xt("Ctrl+V puts it where you want it"));
            }
            return;
        }
        if wins::foreground() != t.to {
            t.there = None;
        } else if !keys::busy() && t.there.get_or_insert_with(Instant::now).elapsed() >= Duration::from_millis(30) {
            emoji::type_out(&t.text);
            return;
        }
        self.extras.signs.typing = Some(t);
        self.after(Tick::Extra(Beat::Type), 12);
    }

    /// The pointer has moved: what it is on is chosen.
    pub fn point_sign(&mut self) {
        if !self.at_signs() || self.shown.menu.is_some() {
            return;
        }
        let Some((h, slot, Some(place @ Place::Body(_)))) = self.hover else { return };
        let Some(Act::Extra(Do::Sign(Pick::Type(i)))) = self.screens.iter().find(|s| s.input == h).and_then(|s| s.spot(slot, place)).map(|(s, _)| s.act.clone()) else { return };
        let s = &mut self.st.extras.signs;
        if let Some(n) = s.list.iter().position(|x| *x == i).filter(|n| *n != s.at) {
            s.at = n;
            self.dirty |= topic::VIEW;
        }
    }
    /// The keyboard. `None`: it means what it means in the list of what was copied.
    pub fn signs_key(&mut self, k: VIRTUAL_KEY, ctrl: bool) -> Option<bool> {
        if self.panel() != Some(&What::Clips) || self.focus.is_some() || self.shown.menu.is_some() {
            return None;
        }
        if k == VK_TAB && ctrl && self.st.cfg.extras.emoji {
            // It is the last of the pages, and after it the first comes again.
            if self.st.extras.signs.open {
                self.sort_clips(Sort::All);
                return Some(true);
            }
            return (Some(&self.st.sort) == Sort::ALL.last()).then(|| {
                self.open_signs();
                true
            });
        }
        if !self.st.extras.signs.open {
            return None;
        }
        let k = self.ahead(k);
        let s = &self.st.extras.signs;
        let (at, last) = (s.at, s.list.len().saturating_sub(1));
        let rows = |n: i32| step(&places(&s.list, 1.0), at, n);
        let to = match k {
            VK_UP => rows(-1),
            VK_DOWN => rows(1),
            VK_PRIOR => rows(-6),
            VK_NEXT => rows(6),
            VK_LEFT if !ctrl => at.saturating_sub(1),
            VK_RIGHT if !ctrl => (at + 1).min(last),
            VK_RETURN => {
                if let Some(i) = s.list.get(at).copied() {
                    self.pick_sign(i, win::held(VK_SHIFT));
                } else if !s.picked.is_empty() {
                    let text = std::mem::take(&mut self.st.extras.signs.picked);
                    self.type_there(text);
                }
                return Some(true);
            }
            _ => return Some(false),
        };
        self.st.extras.signs.at = to;
        self.reveal = true;
        self.dirty |= topic::VIEW;
        Some(true)
    }
}

/// For pictures of the interface.
pub fn show(st: &mut State, query: &str) {
    let s = &mut st.extras.signs;
    (s.open, s.at_once, s.group, s.missing) = (true, true, Some(Group::Smileys), emoji::missing());
    s.fill(if query.is_empty() { (0..emoji::all().len()).filter(|i| emoji::all()[*i].group == Group::Smileys).collect() } else { emoji::find(query) });
    st.drafts.insert(Field::Clips, smooth_core::edit::TextBox::new(query));
    st.field = Some(Field::Clips);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::{screen, state, Easel};

    #[test]
    fn the_arrows_go_from_row_to_row_and_on_to_the_faces() {
        let of = |g: Group, n: usize| (0..emoji::all().len()).filter(move |i| emoji::all()[*i].group == g).take(n);
        let mut s = Signs::default();
        // Two rows and a half, and the faces are listed first.
        s.fill(of(Group::Faces, 6).chain(of(Group::Smileys, COLS * 2 + 8)));
        assert_eq!(emoji::all()[s.list[0]].group, Group::Smileys);
        let p = places(&s.list, 800.0);
        assert!(p.windows(2).all(|w| w[1].y > w[0].y || w[1].x >= w[0].right() - 0.01), "none is on another");
        assert!(p.iter().all(|r| r.right() <= 800.01));
        assert_eq!(step(&p, 3, 1), 3 + COLS);
        assert_eq!(step(&p, 3 + COLS, -1), 3);
        assert_eq!(step(&p, 3, -1), 3, "there is nothing above");
        // Below the end of the last row the nearest is taken.
        assert_eq!(step(&p, COLS * 2 - 1, 1), COLS * 2 + 7);
        let first = COLS * 2 + 8;
        assert_eq!(step(&p, COLS * 2, 1), first);
        assert_eq!(step(&p, first, -1), COLS * 2 + 1);
        assert_eq!(step(&p, 0, 6), first + 4, "at the end it stops");
        assert_eq!(step(&[], 0, 1), 0);
    }
    #[test]
    fn each_sign_can_be_clicked() {
        let easel = Easel::new();
        let mut st = state();
        assert!(!easel.draw(&st, screen(1080.0), (820.0, 560.0), |ui| assert!(!draw(ui))).spots.iter().any(|s| s.label == "Emojis"));
        show(&mut st, "heart");
        let out = easel.draw(&st, screen(1080.0), (820.0, 560.0), |ui| assert!(draw(ui)));
        let (a, h) = out.body.unwrap();
        assert!(h > ROW);
        assert_eq!(out.spots.iter().filter(|s| matches!(s.act, Act::Extra(Do::Sign(Pick::Group(_))))).count(), Group::ALL.len());
        assert!(out.spots.iter().any(|s| matches!(s.act, Act::Extra(Do::Sign(Pick::Tone)))));
        let out = easel.draw(&st, screen(1080.0), (a.w, h), |ui| assert!(body(ui)));
        assert_eq!(out.spots.len(), st.extras.signs.list.len());
        assert!(out.spots.iter().any(|s| s.label == "red heart"));
        st.cfg.extras.emoji = false;
        assert!(beside(&st, vec![]).is_empty());
    }
    #[test]
    fn what_is_not_painted_yet_is_asked_for_once() {
        let easel = Easel::new();
        let mut st = state();
        show(&mut st, "heart");
        st.extras.signs.at_once = false;
        let draw = |st: &State| easel.draw(st, screen(1080.0), (800.0, 400.0), |ui| assert!(body(ui)));
        draw(&st);
        let s = &mut st.extras.signs;
        let (wanted, how) = (s.wanted.take(), s.how.get());
        assert_eq!(wanted.len(), s.list.iter().filter(|i| !matches!(emoji::all()[**i].group, Group::Signs | Group::Faces)).count());
        assert!(wanted.len() > 10 && wanted.contains(&(25, "❤️".into())));
        // One has come, and one cannot be painted.
        s.of = how;
        s.pictures = [(wanted[0].clone(), Some(Bitmap::new(1, 1, vec![255; 4]))), (wanted[1].clone(), None)].into();
        draw(&st);
        assert_eq!(st.extras.signs.wanted.take(), wanted[2..]);
        // In other colours all of them are painted anew.
        st.extras.signs.of = how.map(|h| How { scale: h.scale * 2.0, ..h });
        draw(&st);
        assert_eq!(st.extras.signs.wanted.take(), wanted);
    }
    #[test]
    fn what_windows_cannot_draw_is_left_out() {
        let (a, b) = (emoji::which("😀").unwrap(), emoji::which("👍").unwrap());
        let mut s = Signs { missing: [a].into(), at: 5, ..Default::default() };
        s.fill([a, b]);
        assert_eq!((s.list.as_slice(), s.at), (&[b][..], 0));
    }
}
