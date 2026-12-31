//! The panel with what is in the file that is chosen in Explorer. What is found out about the file is in `smooth_extras::look`.
//!
//! The panel never has the keyboard: that stays with Explorer, where the arrow keys go on to the next file.
use super::{Bar, Beat, Do, Extra, News};
use crate::app::{App, Tick};
use crate::icons::{LIGHT, SIZE};
use crate::overlay::{Overlay, Panel, Slot};
use crate::state::{Act, Slide, State, What};
use crate::surface::px;
use crate::ui::{bytes, g, Ctx, Kind, Role, Ui};
use crate::views::topic;
use smooth_compose::painter::Shared;
use smooth_compose::Bitmap;
use smooth_core::color::Color;
use smooth_core::config::Calendar;
use smooth_core::date::{countdown, Date};
use smooth_core::i18n::together;
use smooth_core::{rect, Rect};
use smooth_extras::lang::{many, xt};
use smooth_extras::look::film::{Event, Film};
use smooth_extras::look::handler::Shown as Theirs;
use smooth_extras::look::{self, pages, wide, Body, Item, Look, Seen, TAB};
use smooth_platform::image::Pixels;
use smooth_platform::{apps, util, wins};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::ops::Range;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use windows::core::Result;
use windows::Win32::Foundation::RECT;
use windows::UI::Composition::{ContainerVisual, SpriteVisual};
use windows_numerics::{Vector2, Vector3};

const PAD: f32 = 16.0;
const HEAD: f32 = 40.0;
const GAP: f32 = 12.0;
/// The keys below a film.
const KEYS: f32 = 34.0;
/// Narrower than this there is no room for the name of the file.
const LEAST: f32 = 460.0;
/// Letters and lines of a text.
const LETTERS: f32 = 12.5;
const LINE: f32 = 18.0;
/// What is left free around it.
const MARGIN: f32 = 12.0;
/// One thing in a folder.
const ROW: f32 = 34.0;
/// Between two pages.
const BETWEEN: f32 = 12.0;
/// The picture of a song or of a program.
const FACE: f32 = 116.0;
/// So many pages are kept as pictures. Each of them takes several megabytes.
const PAGES: usize = 6;
/// The keys of our pictures begin with it.
pub const PICTURES: &str = "look:";

#[derive(Clone, Debug)]
pub enum Step {
    /// To look at something in the folder that is shown.
    Into(String),
    Back,
    /// Play, or stop.
    Play,
    Mute,
    /// Into another format, with whatever else is chosen.
    Convert,
}
/// What other threads tell.
pub enum Told {
    News(look::News),
    /// The film is there, unless Windows cannot play it. The number says for which file.
    Film(u64, Option<Film>),
    Went(u64, Event),
    /// Whether the other program has drawn.
    Drawn(u64, bool),
}

/// Where a film is.
#[derive(Clone, Copy, Debug)]
pub struct Reel {
    size: (u32, u32),
    length: f64,
    at: f64,
    plays: bool,
    over: bool,
    failed: bool,
    muted: bool,
}
/// The file on show.
pub struct Shown {
    seen: Seen,
    /// There is something to go back to.
    back: bool,
    /// Pixels to a unit of the interface.
    scale: f32,
    /// The picture, and whether it is only an icon.
    still: Option<(Rc<Bitmap>, bool)>,
    /// Something shows through the picture.
    clear: bool,
    /// Where each line of the text is in it.
    lines: Vec<Range<usize>>,
    reel: Option<Reel>,
    /// The pages that were painted last, the newest first.
    painted: RefCell<VecDeque<String>>,
}
impl Shown {
    pub fn new(mut seen: Seen, back: bool, scale: f32, ctx: Ctx, sh: &Shared) -> Shown {
        let still = seen.still.take().map(|(p, icon)| {
            let p = Arc::try_unwrap(p).unwrap_or_else(|p| Pixels { w: p.w, h: p.h, bgra: p.bgra.clone() });
            (Bitmap::new(p.w, p.h, p.bgra), icon)
        });
        let clear = matches!(seen.body, Body::Picture(..)) && still.as_ref().is_some_and(|(b, _)| b.bgra.as_chunks::<4>().0.iter().step_by(7).any(|p| p[3] < 250));
        let lines = match &seen.body {
            Body::Text(t, _) => look::lines(t, ((text_width(ctx) - MARGIN * 2.0) / sh.mono_wide(LETTERS)) as usize),
            _ => vec![],
        };
        let reel = match seen.body {
            Body::Film { size, length, .. } => Some(Reel { size, length, at: 0.0, plays: false, over: false, failed: false, muted: false }),
            _ => None,
        };
        Shown { seen, back, scale, still, clear, lines, reel, painted: Default::default() }
    }
    fn sound(&self) -> bool {
        matches!(self.seen.body, Body::Film { sound: true, .. })
    }
    /// What Windows shows of it, if that is more than an icon.
    fn page(&self) -> Option<&Rc<Bitmap>> {
        self.still.as_ref().filter(|s| !s.1).map(|s| &s.0)
    }
}

/// How large what is in a file can be on a screen, if there is something so high below it.
fn room(ctx: Ctx, below: f32) -> (f32, f32) {
    let (w, h) = ((ctx.w * 0.8).min(1120.0), (ctx.h * 0.82).min(920.0));
    (w - PAD * 2.0, (h - PAD * 2.0 - HEAD - GAP - below).max(120.0))
}
fn text_width(ctx: Ctx) -> f32 {
    room(ctx, 0.0).0.min(860.0).floor()
}
/// So many pixels in the room there is, and never larger than they are.
fn fit((w, h): (u32, u32), scale: f32, (most_w, most_h): (f32, f32)) -> (f32, f32) {
    let (w, h) = (w.max(1) as f32 / scale, h.max(1) as f32 / scale);
    let k = (most_w / w).min(most_h / h).min(1.0);
    (w * k, h * k)
}
/// How far down each page begins and how high it is, in a column of that width, and how high all of them are.
fn column(pages: &[(f32, f32)], w: f32) -> (Vec<(f32, f32)>, f32) {
    let mut y = 0.0;
    let all = pages.iter().map(|p| {
        let h = (w * p.1 / p.0).round();
        let at = (y, h);
        y += h + BETWEEN;
        at
    });
    let all: Vec<_> = all.collect();
    (all, (y - BETWEEN).max(0.0))
}
/// What is below the picture of a film.
fn below(s: &Shown) -> f32 {
    if s.reel.is_some() {
        KEYS + GAP
    } else {
        0.0
    }
}
/// How large the place for what is in the file is.
fn stage(s: &Shown, ctx: Ctx) -> (f32, f32) {
    let most = room(ctx, below(s));
    let film = |(w, h): (u32, u32)| {
        // A small film is made larger, as Windows does that well enough.
        let k = (640.0 * s.scale / w.max(1) as f32).max(1.0);
        fit(((w as f32 * k) as u32, (h as f32 * k) as u32), s.scale, most)
    };
    match &s.seen.body {
        Body::Picture(w, h) => fit((*w, *h), s.scale, most),
        Body::Text(..) => (text_width(ctx), (s.lines.len() as f32 * LINE + MARGIN * 2.0).clamp(80.0, most.1)),
        Body::Pages(p) => {
            let w = most.0.min(780.0);
            (w, column(p, w).1.min(most.1))
        }
        Body::List { items, .. } => (most.0.min(560.0), (items.len() as f32 * ROW).clamp(120.0, most.1.min(ROW * 18.0))),
        Body::Film { sound: true, .. } => (LEAST - PAD * 2.0, FACE),
        Body::Film { .. } => match (s.reel.map(|r| r.size).filter(|s| s.0 > 0 && s.1 > 0), s.page()) {
            (Some(size), _) => film(size),
            (None, Some(b)) => film((b.w, b.h)),
            (None, None) => film((640, 360)),
        },
        Body::Theirs(_) => (most.0.min(900.0), most.1),
        Body::Nothing | Body::Locked => match s.page() {
            Some(b) => fit((b.w, b.h), s.scale, (most.0.min(640.0), most.1.min(640.0))),
            None => (LEAST - PAD * 2.0, FACE),
        },
    }
}
/// The same as a place in a panel that is so large, on whole pixels: a picture that is shown as large as it is stays sharp.
fn place(s: &Shown, ctx: Ctx, (w, _): (f32, f32)) -> Rect {
    let (sw, sh) = stage(s, ctx);
    let q = |v: f32| (v * s.scale).round() / s.scale;
    rect(q((w - sw) / 2.0), q(PAD + HEAD + GAP), sw, sh)
}

pub fn title(st: &State) -> String {
    st.extras.look.as_ref().map_or_else(|| xt("Preview").into(), |s| s.seen.name.clone())
}
pub fn path(st: &State) -> &str {
    st.extras.look.as_ref().map_or("", |s| &s.seen.path)
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let Some(s) = &st.extras.look else { return (LEAST, HEAD + PAD * 2.0) };
    let (w, h) = stage(s, ctx);
    ((w + PAD * 2.0).max(LEAST).ceil(), (h + PAD * 2.0 + HEAD + GAP + below(s)).ceil())
}

/// In the calendar of the settings.
fn short_date(st: &State, day: Date) -> String {
    let of = st.cfg.general.calendar;
    let other = (of != Calendar::Gregorian).then(|| smooth_platform::calendars::day(of, day)).flatten();
    other.map_or_else(|| util::short_date(day), |d| d.digits.clone())
}
/// What there is to say about a file in a line.
fn facts(st: &State, s: &Shown) -> String {
    let seen = &s.seen;
    let measure = |w: u32, h: u32| (w > 0 && h > 0).then(|| together(format!("{w} × {h}")));
    let length = |secs: f64| (secs > 0.0).then(|| countdown(secs.round() as i64));
    let inside = match (&seen.body, &s.reel) {
        (Body::Picture(w, h), _) => vec![measure(*w, *h)],
        (Body::Pages(p), _) => vec![Some(many(p.len(), "{} page", "{} pages"))],
        (Body::List { count, .. }, _) => vec![Some(many(*count, "{} item", "{} items"))],
        (_, Some(r)) => vec![measure(r.size.0, r.size.1), length(r.length)],
        _ => vec![],
    };
    let kind = Some(seen.kind.clone()).filter(|k| !k.is_empty());
    let size = (!seen.folder && seen.size > 0).then(|| weight(seen.size));
    let changed = (seen.changed > 0).then(|| short_date(st, Date::of(util::to_local(seen.changed))));
    [kind].into_iter().chain(inside).chain([size, changed]).flatten().collect::<Vec<_>>().join(" · ")
}

/// As Explorer says it: nothing that is in a file weighs nothing.
fn weight(size: u64) -> String {
    bytes(size.max(1024))
}
/// A picture in a place of its shape, with round corners unless it is tiny.
fn round(ui: &Ui, b: &Bitmap, r: Rect) {
    ui.p.image(b, r, (r.w.min(r.h) / 10.0).min(8.0), 1.0);
}

/// One of our pictures, or a sign in its place as long as it is not there.
fn thing(ui: &Ui, key: String, glyph: char, r: Rect) {
    if !ui.p.sees(r) {
        return;
    }
    match ui.st.icon(&key) {
        Some(b) => ui.p.image_fit(&b, r, 1.0),
        None => ui.p.icon(glyph, r, r.h * 0.7, ui.c.dim),
    }
}
fn icon_key(path: &str) -> String {
    format!("{PICTURES}icon:{path}")
}

fn head(ui: &mut Ui, s: &Shown, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    if s.back {
        ui.icon_button(a.cut_left(32.0).center(32.0, 32.0), g::BACK, xt("Back"), Act::Extra(Do::Look(Step::Back)));
        a.cut_left(8.0);
    }
    thing(ui, icon_key(&s.seen.path), if s.seen.folder { g::FOLDER } else { g::FILE }, a.cut_left(32.0).center(32.0, 32.0));
    a.cut_left(10.0);
    ui.icon_button(a.cut_right(32.0).center(32.0, 32.0), g::CLOSE, xt("Close"), Act::Close);
    a.cut_right(6.0);
    let open = xt("Open");
    let w = ui.p.measure(open, 13.0, 600) + 32.0;
    ui.button(a.cut_right(w).center(w, 32.0), None, open, Kind::Normal, Act::Url(s.seen.path.clone()));
    if !s.seen.folder && !s.seen.away && smooth_extras::convert::kind_of(&s.seen.path).is_some() {
        a.cut_right(8.0);
        let label = xt("Convert");
        let w = ui.p.measure(label, 13.0, 600) + 32.0;
        ui.button(a.cut_right(w).center(w, 32.0), None, label, Kind::Normal, Act::Extra(Do::Look(Step::Convert)));
    }
    a.cut_right(12.0);
    ui.text(&s.seen.name, rect(a.x, a.y, a.w, 21.0), 14.5, 600, c.text);
    ui.text(&facts(st, s), rect(a.x, a.y + 21.0, a.w, 18.0), 12.0, 400, c.dim);
}
/// The keys below a film.
fn keys(ui: &mut Ui, r: &Reel, mut a: Rect) {
    let c = ui.c;
    let (glyph, name) = if r.plays { (g::PAUSE, xt("Pause")) } else { (g::PLAY, xt("Play")) };
    let b = a.cut_left(KEYS);
    ui.plate(b, KEYS / 2.0, c.track);
    ui.p.icon(glyph, b, 14.0, c.text);
    ui.spot(b, name, KEYS / 2.0, Act::Extra(Do::Look(Step::Play)));
    a.cut_left(12.0);
    let (glyph, name) = if r.muted { (g::MUTE, xt("Unmute")) } else { (g::VOLUME[2], xt("Mute")) };
    ui.icon_button(a.cut_right(KEYS), glyph, name, Act::Extra(Do::Look(Step::Mute))).role = Role::Toggle(r.muted);
    a.cut_right(8.0);
    let (now, all) = (countdown(r.at as i64), countdown(r.length.round() as i64));
    let w = ui.p.measure(&all, 11.5, 400).max(ui.p.measure(&now, 11.5, 400)) + 10.0;
    ui.text(&now, a.cut_left(w), 11.5, 400, c.dim);
    ui.right(&all, a.cut_right(w), 11.5, 400, c.dim);
    let line = a.center(a.w, 20.0);
    let v = if r.length > 0.0 { (r.at / r.length).clamp(0.0, 1.0) as f32 } else { 0.0 };
    let bar = rect(line.x, line.cy() - 2.0, line.w, 4.0);
    ui.p.fill(bar, 2.0, c.track);
    ui.p.fill(rect(bar.x, bar.y, (bar.w * v).max(4.0), 4.0), 2.0, c.accent);
    ui.p.circle(bar.x + bar.w * v, bar.cy(), 5.5, c.accent);
    let s = ui.spot(line, xt("Position"), 0.0, Act::Slide(Slide::Extra(Bar::Film)));
    (s.role, s.glow, s.value, s.detail) = (Role::Slider, None, v, now);
}
/// A song or a program: its picture, and what it says about itself. Its name is above already.
fn card(ui: &Ui, s: &Shown, mut a: Rect, say: &str) {
    let c = ui.c;
    let (first, second) = &s.seen.about;
    let more = if say.is_empty() { second } else { say };
    let silent = first.is_empty() && more.is_empty();
    let face = if silent { a.center(FACE, FACE) } else { a.cut_left(FACE) };
    match &s.still {
        Some((b, true)) => ui.p.image_fit(b, face.center(96.0, 96.0), 1.0),
        Some((b, false)) => ui.p.image(b, face, 12.0, 1.0),
        None => ui.p.icon(if s.sound() { g::VOLUME[3] } else { g::FILE }, face, 40.0, c.dim),
    }
    if silent {
        return;
    }
    a.cut_left(16.0);
    let line = if first.is_empty() { 0.0 } else { 26.0 };
    let high = if more.is_empty() { 0.0 } else { ui.p.height(more, 12.5, 400, a.w).min(54.0) };
    let mut a = a.center(a.w, line + high);
    if !first.is_empty() {
        ui.text(first, a.cut_top(line).inset(0.0, 1.0), 15.0, 600, c.text);
    }
    if !more.is_empty() {
        ui.para(more, a, 12.5, c.dim);
    }
}

pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let Some(s) = &st.extras.look else { return };
    let all = ui.p.area();
    head(ui, s, rect(PAD, PAD, all.w - PAD * 2.0, HEAD));
    let r = place(s, ui.ctx, (all.w, all.h));
    if let Some(reel) = &s.reel {
        keys(ui, reel, rect(PAD, r.bottom() + GAP, all.w - PAD * 2.0, KEYS));
    }
    let c = ui.c;
    match &s.seen.body {
        Body::Picture(..) => {
            if s.clear {
                // Neither black nor white gets lost on it.
                ui.p.fill(r, 8.0, Color::WHITE.mix(Color::BLACK, 0.42));
            }
            if let Some((b, _)) = &s.still {
                round(ui, b, r);
            }
        }
        Body::Text(_, more) => {
            ui.plate(r, 12.0, c.well);
            let total = s.lines.len() as f32 * LINE + MARGIN * 2.0 + if *more { LINE * 2.0 } else { 0.0 };
            ui.out.body = Some((r.inset(MARGIN, 0.0), total.max(r.h)));
        }
        Body::Pages(p) => ui.out.body = Some((r, column(p, r.w).1.max(r.h))),
        Body::List { items, .. } if items.is_empty() => ui.empty(r, g::FOLDER, xt("Nothing in it"), ""),
        Body::List { items, .. } => ui.out.body = Some((r, (items.len() as f32 * ROW).max(r.h))),
        Body::Film { sound: true, .. } => card(ui, s, r, if s.reel.is_some_and(|r| r.failed) { xt("Windows cannot play this file") } else { "" }),
        Body::Film { .. } => {
            ui.p.fill(r, 10.0, Color::BLACK.alpha(0.6));
            if let Some(b) = s.page() {
                ui.p.image(b, r, 10.0, 1.0);
            }
            if s.reel.is_some_and(|r| r.failed) {
                ui.p.fill(r, 10.0, Color::BLACK.alpha(0.6));
                ui.center(xt("Windows cannot play this file"), r, 13.5, 600, Color::WHITE);
            }
        }
        Body::Theirs(_) => {
            ui.plate(r, 12.0, c.well);
            // Another program draws over it as soon as it can.
            match &s.still {
                Some((b, true)) => ui.p.image_fit(b, r.center(96.0, 96.0), 0.8),
                Some((b, false)) => ui.p.image_fit(b, r.inset(MARGIN, MARGIN), 0.5),
                None => {}
            }
        }
        Body::Nothing | Body::Locked => {
            let say = match s.seen.body {
                Body::Locked => xt("It opens only with a password"),
                _ if s.seen.away => xt("This file is only in the cloud. Opening it brings it to this computer."),
                _ => "",
            };
            match s.page().filter(|_| say.is_empty()) {
                Some(b) => round(ui, b, r),
                None => card(ui, s, r, say),
            }
        }
    }
}

/// A line of a text with spaces in the place of its tabs, so that what is below each other stays there.
fn spaced(line: &str) -> std::borrow::Cow<'_, str> {
    if !line.contains('\t') {
        return line.into();
    }
    let (mut out, mut at) = (String::with_capacity(line.len() + 16), 0);
    for c in line.chars() {
        if c == '\t' {
            let n = TAB - at % TAB;
            out.extend(std::iter::repeat_n(' ', n));
            at += n;
        } else {
            out.push(c);
            at += wide(c);
        }
    }
    out.into()
}

pub fn body(ui: &mut Ui) {
    let st = ui.st;
    let Some(s) = &st.extras.look else { return };
    let (all, c) = (ui.p.area(), ui.c);
    match &s.seen.body {
        Body::Text(t, more) => {
            // Only what can be seen, of what may be a hundred thousand lines.
            const BLOCK: usize = 32;
            for (i, block) in s.lines.chunks(BLOCK).enumerate() {
                let top = MARGIN + (i * BLOCK) as f32 * LINE;
                if !ui.p.sees(rect(0.0, top, all.w, block.len() as f32 * LINE)) {
                    continue;
                }
                for (n, line) in block.iter().enumerate() {
                    ui.p.mono(&spaced(&t[line.clone()]), rect(0.0, top + n as f32 * LINE, all.w, LINE), LETTERS, c.text);
                }
            }
            if *more {
                ui.center(xt("Only the beginning is shown"), rect(0.0, all.h - MARGIN - LINE * 1.5, all.w, LINE), 12.0, 400, c.dim);
            }
        }
        Body::Pages(p) => {
            for (n, (y, h)) in column(p, all.w).0.into_iter().enumerate() {
                let r = rect(0.0, y, all.w, h);
                if !ui.p.sees(r) {
                    continue;
                }
                // Paper is white in the dark too.
                ui.p.fill(r, 4.0, Color::WHITE);
                let key = format!("{PICTURES}page:{n}:{}:{}", (all.w * s.scale).round() as u32, s.seen.path);
                if let Some(b) = st.icon(&key) {
                    ui.p.image(&b, r, 4.0, 1.0);
                }
                let mut last = s.painted.borrow_mut();
                last.retain(|k| *k != key);
                last.push_front(key);
            }
        }
        Body::List { items, real, .. } => {
            for (i, item) in items.iter().enumerate() {
                line(ui, s, item, *real, rect(0.0, i as f32 * ROW, all.w, ROW));
            }
        }
        _ => {}
    }
}
fn line(ui: &mut Ui, s: &Shown, item: &Item, real: bool, r: Rect) {
    let c = ui.c;
    if ui.p.sees(r) {
        let mut a = r.inset(10.0, 0.0);
        let icon = a.cut_left(22.0).center(22.0, 22.0);
        a.cut_left(10.0);
        let glyph = if item.folder { g::FOLDER } else { g::FILE };
        if real {
            thing(ui, icon_key(&inside(&s.seen.path, &item.name)), glyph, icon);
        } else {
            ui.p.icon(glyph, icon, 15.0, c.dim);
        }
        if !item.folder && item.size > 0 {
            let size = weight(item.size);
            let w = ui.p.measure(&size, 12.0, 400) + 4.0;
            ui.right(&size, a.cut_right(w), 12.0, 400, c.dim);
            a.cut_right(10.0);
        }
        ui.text(&item.name, a, 13.0, 400, c.text);
    }
    if real {
        ui.spot(r, &item.name, 10.0, Act::Extra(Do::Look(Step::Into(inside(&s.seen.path, &item.name)))));
    }
}
fn inside(folder: &str, name: &str) -> String {
    format!("{}\\{name}", folder.trim_end_matches('\\'))
}

/// Pictures are made although nothing is open: for those of the interface, see `render`.
pub static ALWAYS: AtomicBool = AtomicBool::new(false);

/// A page of a PDF, or what stands for a file in a list. Slow.
pub fn picture(key: &str) -> Option<Pixels> {
    // It may have been closed while this one waited for its turn.
    if !look::open() && !ALWAYS.load(Relaxed) {
        return None;
    }
    if let Some(path) = key.strip_prefix("icon:") {
        let ending = std::path::Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        // A small picture says more than a sign for pictures, where Windows has one.
        let small = matches!(ending.as_str(), "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "heic" | "mp4" | "mov" | "mkv" | "avi" | "webm");
        let px = SIZE.load(Relaxed);
        return small.then(|| apps::preview(path, px)).flatten().or_else(|| apps::icon(path, px, LIGHT.load(Relaxed)));
    }
    let mut p = key.strip_prefix("page:")?.splitn(3, ':');
    let (n, wide, path) = (p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?);
    pages::page(path, n, wide)
}

/// What belongs to the preview besides its look.
#[derive(Default)]
pub struct Own {
    /// Waits for Space. It is started once: where Windows does not allow it, it does not the next time either.
    eyes: Option<Look>,
    tried: bool,
    /// Which file it is about, so that what comes too late can be told.
    turn: u64,
    film: Option<Film>,
    /// Its picture in the panel, and where that is.
    screen: Option<(ContainerVisual, SpriteVisual, Rect)>,
    /// One that was closed goes on being seen until its panel is gone.
    leaving: Option<Film>,
    /// The window of another program, over the panel.
    theirs: Option<Theirs>,
    muted: bool,
}
impl Own {
    pub fn raise(&self) {
        if let Some(t) = &self.theirs {
            t.raise();
        }
    }
    /// Another file, or none. What still comes about the one before no longer counts.
    fn next(&mut self) {
        self.turn += 1;
        self.theirs = None;
        if let Some(f) = self.film.take() {
            f.play(false);
            self.leaving = Some(f);
        }
    }
    fn take_down(&mut self) {
        if let Some((frame, ..)) = self.screen.take() {
            let _ = frame.Parent().and_then(|p| p.Children()).and_then(|c| c.Remove(&frame));
        }
    }
}

const PANEL: What = What::Extra(Extra::Look);

impl App {
    fn look_panel(&self) -> Option<&Overlay> {
        let p = self.shown.panel.as_ref().filter(|p| p.what == PANEL)?;
        self.screen(p.monitor)
    }
    /// After every painting: see that there is what the panel needs, and nothing else.
    pub fn mind_look(&mut self) {
        let on = self.st.cfg.extras.look && !self.run.hands_off;
        let own = &mut self.extras.look;
        if !on {
            (own.eyes, own.tried) = (None, false);
        } else if !std::mem::replace(&mut own.tried, true) {
            own.eyes = Look::start(self.link.post(|n| crate::jobs::Msg::Extra(News::Look(Told::News(n)))));
        }
        if self.look_panel().is_none() {
            if self.st.extras.look.take().is_some() {
                look::close();
                self.extras.look.next();
                self.cancel(Tick::Extra(Beat::Film));
                // By then it has faded away.
                self.later(Tick::Extra(Beat::Gone), 300);
            }
            return;
        }
        self.trim_pages();
        self.place_film();
        self.place_theirs();
        if self.st.extras.look.as_ref().and_then(|s| s.reel).is_some_and(|r| r.plays) {
            self.after(Tick::Extra(Beat::Film), 500);
        }
    }
    /// The panel is out of sight.
    pub fn look_gone(&mut self) {
        if self.st.extras.look.is_some() {
            return;
        }
        self.extras.look.take_down();
        self.extras.look.leaving = None;
        self.st.icons.borrow_mut().retain(|k, _| !k.starts_with(PICTURES));
        // So that the file can be moved or deleted.
        pages::forget();
    }
    pub fn look_told(&mut self, t: Told) {
        let turn = self.extras.look.turn;
        match t {
            Told::News(look::News::Here(seen, back)) => self.show_look(*seen, back),
            Told::News(look::News::Chosen(path, all)) => self.convert_these(Some(&path), &all),
            Told::News(look::News::Gone) => {
                if self.panel() == Some(&PANEL) {
                    self.close(false);
                }
            }
            Told::Film(n, film) if n == turn => {
                if let Some(f) = &film {
                    f.mute(self.extras.look.muted);
                } else {
                    self.film_is(|r| r.failed = true);
                }
                self.extras.look.film = film;
                self.dirty |= topic::VIEW;
            }
            Told::Went(n, e) if n == turn => {
                let at = self.extras.look.film.as_ref().map(Film::at);
                self.film_is(|r| match e {
                    Event::Ready { size, length } => (r.size, r.length) = (size, length),
                    Event::Plays(on) => {
                        (r.plays, r.over) = (on, r.over && !on);
                        r.at = at.unwrap_or(r.at);
                    }
                    Event::Ended => (r.plays, r.over, r.at) = (false, true, r.length),
                    Event::Failed => (r.plays, r.failed) = (false, true),
                });
            }
            Told::Drawn(n, false) if n == turn => {
                self.extras.look.theirs = None;
                if let Some(l) = &self.extras.look.eyes {
                    l.plain();
                }
            }
            _ => {}
        }
    }
    fn film_is(&mut self, change: impl FnOnce(&mut Reel)) {
        if let Some(r) = self.st.extras.look.as_mut().and_then(|s| s.reel.as_mut()) {
            change(r);
            self.dirty |= topic::VIEW;
        }
    }

    fn show_look(&mut self, seen: Seen, back: bool) {
        if self.panel().is_some_and(|w| *w != PANEL) {
            self.close(false);
        }
        let monitor = self.shown.panel.as_ref().map(|p| p.monitor).unwrap_or_else(|| {
            let w = look::window();
            // The desktop is one window on all screens.
            let files = wins::class(util::hwnd(w)) == "CabinetWClass";
            Some(wins::monitor_of(w)).filter(|m| files && self.screen(*m).is_some()).unwrap_or_else(|| self.here())
        });
        let Some((scale, ctx)) = self.screen(monitor).map(|s| (s.scale, s.ctx)) else { return look::close() };
        self.extras.look.next();
        self.extras.look.take_down();
        self.cancel(Tick::Extra(Beat::Gone));
        // What was there before is no longer needed, and pages are large.
        self.st.icons.borrow_mut().retain(|k, _| !k.starts_with(PICTURES));
        let mut s = Shown::new(seen, back, scale, ctx, &self.gfx.shared);
        if let Some(r) = &mut s.reel {
            r.muted = self.extras.look.muted;
            self.start_film(s.seen.path.clone());
        }
        self.st.extras.look = Some(s);
        self.close_menu();
        // Without the keyboard, unlike any other panel.
        self.shown.panel = Some(Panel { what: PANEL, monitor, from: Rect::default() });
        (self.shown.tip, self.soft, self.before) = (None, false, 0);
        self.dirty |= topic::VIEW;
    }
    fn start_film(&self, path: String) {
        let (turn, plays, link) = (self.extras.look.turn, self.st.cfg.extras.look_plays, self.link.clone());
        util::thread("film", move || {
            let to = std::sync::Mutex::new(link.clone());
            let went = move |e| to.lock().unwrap_or_else(|e| e.into_inner()).send(crate::jobs::Msg::Extra(News::Look(Told::Went(turn, e))));
            let film = Film::open(&path, plays, Arc::new(went)).ok();
            link.send(crate::jobs::Msg::Extra(News::Look(Told::Film(turn, film))));
        });
    }

    /// Put the picture of the film where the panel has left room for it.
    fn place_film(&mut self) {
        let Some(size) = self.st.extras.look.as_ref().and_then(|s| s.reel).filter(|r| !r.failed && r.size.0 > 0).map(|r| r.size) else { return };
        let Some((s, rect_in, page)) = self.look_stage() else { return };
        let k = s.scale;
        let (at, whole) = (px(rect_in, k), px(rect(0.0, 0.0, page.0, page.1), k));
        let own = &self.extras.look;
        let Some(film) = own.film.as_ref().filter(|_| own.screen.as_ref().is_none_or(|x| x.2 != at)) else { return };
        let Some(glass) = s.surface(Slot::Sheet).map(|x| &x.glass) else { return };
        let gfx = self.gfx.clone();
        let made = (|| -> Result<_> {
            let c = &gfx.compositor;
            let (frame, screen) = match &own.screen {
                Some((f, s, _)) => (f.clone(), s.clone()),
                None => {
                    let (f, s) = (c.CreateContainerVisual()?, c.CreateSpriteVisual()?);
                    s.SetBrush(&c.CreateSurfaceBrushWithSurface(&film.picture(c, (size.0 as f32, size.1 as f32))?)?)?;
                    f.Children()?.InsertAtTop(&s)?;
                    glass.content.Children()?.InsertAtTop(&f)?;
                    (f, s)
                }
            };
            glass.pin(&frame, whole.w, whole.h)?;
            screen.SetOffset(Vector3 { X: at.x, Y: at.y, Z: 0.0 })?;
            screen.SetSize(Vector2 { X: at.w, Y: at.h })?;
            let shape = c.CreateRoundedRectangleGeometry()?;
            shape.SetSize(Vector2 { X: at.w, Y: at.h })?;
            shape.SetCornerRadius(Vector2 { X: 10.0 * k, Y: 10.0 * k })?;
            screen.SetClip(&c.CreateGeometricClipWithGeometry(&shape)?)?;
            Ok((frame, screen, at))
        })();
        match made {
            Ok(m) => self.extras.look.screen = Some(m),
            Err(_) => self.film_is(|r| r.failed = true),
        }
    }
    /// Have the program that knows such files draw this one over the panel.
    fn place_theirs(&mut self) {
        let Some((id, path)) = self.st.extras.look.as_ref().and_then(|s| match s.seen.body {
            Body::Theirs(id) => Some((id, s.seen.path.clone())),
            _ => None,
        }) else {
            return;
        };
        if self.extras.look.theirs.is_some() {
            return;
        }
        let Some((s, r, _)) = self.look_stage() else { return };
        let Some(at) = s.surface(Slot::Sheet).map(|x| x.rect) else { return };
        let r = px(r.offset(at.x, at.y), s.scale);
        let (x, y) = (s.m.x + r.x as i32, s.m.y + r.y as i32);
        let place = RECT { left: x, top: y, right: x + r.w as i32, bottom: y + r.h as i32 };
        let (turn, to) = (self.extras.look.turn, std::sync::Mutex::new(self.link.clone()));
        let ready = move |ok| to.lock().unwrap_or_else(|e| e.into_inner()).send(crate::jobs::Msg::Extra(News::Look(Told::Drawn(turn, ok))));
        self.extras.look.theirs = Some(Theirs::open(id, path, place, Arc::new(ready)));
    }
    /// The screen the panel is on, where in it what is in the file goes, and how large the panel is. Only once it is there.
    fn look_stage(&self) -> Option<(&Overlay, Rect, (f32, f32))> {
        let s = self.look_panel()?;
        let sheet = s.surface(Slot::Sheet).filter(|x| x.what == PANEL)?;
        let all = (sheet.rect.w, sheet.rect.h);
        let r = place(self.st.extras.look.as_ref()?, s.ctx, all);
        Some((s, if self.st.rtl { r.mirror(all.0) } else { r }, all))
    }
    /// Of a long document only the pages looked at last stay in memory.
    fn trim_pages(&mut self) {
        let Some(s) = &self.st.extras.look else { return };
        let mut last = s.painted.borrow_mut();
        while last.len() > PAGES {
            if let Some(k) = last.pop_back() {
                self.st.icons.borrow_mut().remove(&k);
            }
        }
    }

    pub fn look_step(&mut self, s: Step) {
        let own = &mut self.extras.look;
        match s {
            Step::Into(p) => {
                if let Some(l) = &own.eyes {
                    l.into(p);
                }
            }
            Step::Back => {
                if let Some(l) = &own.eyes {
                    l.back();
                }
            }
            Step::Convert => {
                if let Some(l) = &own.eyes {
                    l.chosen();
                }
            }
            Step::Mute => {
                own.muted = !own.muted;
                let on = own.muted;
                if let Some(f) = &own.film {
                    f.mute(on);
                }
                self.film_is(|r| r.muted = on);
            }
            Step::Play => {
                let Some((f, r)) = own.film.as_ref().zip(self.st.extras.look.as_ref().and_then(|s| s.reel)) else { return };
                if r.over {
                    f.go(0.0);
                }
                f.play(!r.plays);
            }
        }
    }
    pub fn film_went_on(&mut self) {
        let Some(at) = self.extras.look.film.as_ref().map(Film::at) else { return };
        // Not while somebody is taking it elsewhere.
        if !matches!(&self.grab, crate::input::Grab::Slide(Slide::Extra(Bar::Film), ..)) {
            self.film_is(|r| r.at = at);
        }
    }
    pub fn film_to(&mut self, v: f32) {
        let Some(length) = self.st.extras.look.as_ref().and_then(|s| s.reel).map(|r| r.length) else { return };
        let at = length * v as f64;
        if let Some(f) = &self.extras.look.film {
            f.go(at);
        }
        self.film_is(|r| (r.at, r.over) = (at, false));
    }
}

/// For pictures of the interface.
pub fn show(st: &mut State, path: &str) {
    let arg = |f: &str| std::env::args().find_map(|a| a.strip_prefix(f).map(String::from));
    let scale = arg("scale=").and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let (w, h) = arg("screen=").and_then(|s| s.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))).unwrap_or((1920.0, 1080.0));
    let Ok(sh) = smooth_compose::Gfx::fonts() else { return };
    ALWAYS.store(true, Relaxed);
    st.extras.look = Some(Shown::new(look::look_at(path, false), false, scale, Ctx { apps: 0, monitor: 0, w, h }, &sh));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::{state, Easel};

    fn seen(name: &str, body: Body) -> Seen {
        Seen { path: format!("C:\\files\\{name}"), name: name.into(), kind: "File".into(), size: 300, changed: 1_800_000_000, folder: false, away: false, body, about: Default::default(), still: None }
    }
    fn pixels(w: u32, h: u32) -> Arc<Pixels> {
        Arc::new(Pixels { w, h, bgra: vec![255; (w * h * 4) as usize] })
    }
    /// A large screen, one of a small laptop, and one that stands upright.
    const SCREENS: [(f32, f32, f32); 3] = [(1.0, 1920.0, 1080.0), (1.5, 910.0, 512.0), (1.0, 1080.0, 1920.0)];

    #[test]
    fn whatever_is_in_a_file_fits_on_every_screen() {
        let sh = smooth_compose::Gfx::fonts().unwrap();
        let easel = Easel::new();
        let item = |i: i32| Item { name: format!("{i}.txt"), folder: i == 0, size: i as u64 };
        let film = |sound, size| Body::Film { sound, size, length: 75.0 };
        for (scale, w, h) in SCREENS {
            let ctx = Ctx { apps: 0, monitor: 0, w, h };
            let bodies = [
                Body::Picture(6000, 4000),
                Body::Picture(40, 9000),
                Body::Picture(16, 16),
                Body::Text("a line\n".repeat(5000), true),
                Body::Text(String::new(), false),
                Body::Pages(vec![(794.0, 1123.0); 40]),
                Body::Pages(vec![(1123.0, 794.0)]),
                Body::Locked,
                film(false, (1080, 1920)),
                film(false, (3840, 1600)),
                film(false, (0, 0)),
                film(true, (0, 0)),
                Body::List { items: (0..300).map(item).collect(), count: 300, real: true },
                Body::List { items: vec![], count: 0, real: true },
                Body::Nothing,
            ];
            for body in bodies {
                let mut file = seen("a file with a name that is quite long and goes on and on, up to here.txt", body.clone());
                if let Body::Picture(w, h) = body {
                    file.still = Some((pixels(w.min(64), h.min(64)), false));
                }
                let mut st = state();
                st.extras.look = Some(Shown::new(file, true, scale, ctx, &sh));
                let (pw, ph) = size(&st, ctx);
                assert!(pw <= w - 40.0 && ph <= h - 40.0, "{body:?} takes {pw} × {ph} of {w} × {h}");
                let s = st.extras.look.as_ref().unwrap();
                let r = place(s, ctx, (pw, ph));
                assert!(r.x >= PAD - 0.5 && r.right() <= pw - PAD + 0.5 && r.y >= PAD + HEAD && r.bottom() + below(s) <= ph - PAD + 1.5, "{body:?}: {r:?} in {pw} × {ph}");
                assert!(r.w > 0.0 && r.h > 0.0);
                let out = easel.draw(&st, ctx, (pw, ph), draw);
                for name in ["Back", "Open", "Close"] {
                    assert!(out.spots.iter().any(|s| s.label == name), "{name} for {body:?}");
                }
            }
        }
    }
    #[test]
    fn a_picture_keeps_its_shape_and_is_never_made_larger() {
        assert_eq!(fit((800, 600), 1.0, (1000.0, 1000.0)), (800.0, 600.0));
        assert_eq!(fit((800, 600), 2.0, (1000.0, 1000.0)), (400.0, 300.0));
        assert_eq!(fit((4000, 1000), 1.0, (1000.0, 1000.0)), (1000.0, 250.0));
        assert_eq!(fit((0, 0), 1.0, (10.0, 10.0)), (1.0, 1.0));
        let (all, h) = column(&[(100.0, 200.0), (200.0, 100.0)], 400.0);
        assert_eq!((all, h), (vec![(0.0, 800.0), (800.0 + BETWEEN, 200.0)], 1000.0 + BETWEEN));
        assert_eq!(column(&[], 400.0).1, 0.0);
    }
    #[test]
    fn what_is_in_a_folder_can_be_looked_at_and_what_is_in_an_archive_not() {
        let sh = smooth_compose::Gfx::fonts().unwrap();
        let (easel, ctx) = (Easel::new(), crate::ui::tests::screen(1080.0));
        let items = vec![Item { name: "sub".into(), folder: true, size: 0 }, Item { name: "a.txt".into(), folder: false, size: 5 }];
        let into = |real| {
            let mut st = state();
            st.extras.look = Some(Shown::new(seen("folder", Body::List { items: items.clone(), count: 2, real }), false, 1.0, ctx, &sh));
            let ways = easel.draw(&st, ctx, (500.0, 300.0), body).spots.into_iter().filter_map(|s| match s.act {
                Act::Extra(Do::Look(Step::Into(p))) => Some(p),
                _ => None,
            });
            ways.collect::<Vec<_>>()
        };
        assert_eq!(into(true), ["C:\\files\\folder\\sub", "C:\\files\\folder\\a.txt"]);
        assert!(into(false).is_empty());
        assert_eq!(inside("C:\\", "a"), "C:\\a");
    }
    #[test]
    fn tabs_end_where_they_would() {
        assert_eq!(spaced("a\tb"), format!("a{}b", " ".repeat(TAB - 1)));
        assert_eq!(spaced("\t\tb"), format!("{}b", " ".repeat(TAB * 2)));
        assert_eq!(spaced("no tab"), "no tab");
    }
    #[test]
    fn a_film_shows_where_it_is() {
        let sh = smooth_compose::Gfx::fonts().unwrap();
        let (easel, ctx) = (Easel::new(), crate::ui::tests::screen(1080.0));
        let mut st = state();
        st.extras.look = Some(Shown::new(seen("song.mp3", Body::Film { sound: true, size: (0, 0), length: 200.0 }), false, 1.0, ctx, &sh));
        let (w, h) = size(&st, ctx);
        let slider = |st: &State| easel.draw(st, ctx, (w, h), draw).spots.into_iter().find(|s| s.role == Role::Slider).unwrap();
        assert_eq!(slider(&st).value, 0.0);
        st.extras.look.as_mut().unwrap().reel.as_mut().unwrap().at = 50.0;
        assert_eq!((slider(&st).value, slider(&st).detail.as_str()), (0.25, "0:50"));
        assert!(facts(&st, st.extras.look.as_ref().unwrap()).contains("3:20 · 1 KB"), "{}", facts(&st, st.extras.look.as_ref().unwrap()));
    }
}
