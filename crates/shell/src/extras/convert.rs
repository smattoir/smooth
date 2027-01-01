//! The panel that makes other files of the chosen ones: of pictures, sounds, films and documents. How it is done is in
//! `smooth_extras::convert`.
#[path = "rename.rs"]
pub(super) mod rename;
use super::{Beat, Do, Extra, News};
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::state::{Act, IconRef, State, What};
use crate::ui::{bytes, g, Ctx, Kind, Ui};
use crate::views::topic;
use smooth_core::i18n::percent;
use smooth_core::stash::StashKind;
use smooth_core::toast::Click;
use smooth_core::{rect, Rect};
use smooth_extras::convert::{self, engine, kind_of, needs_office, offers, together, Outcome, To, SITE};
use smooth_extras::lang::{many, xt, xt1};
use smooth_platform::Post;
use std::path::Path;

const PAD: f32 = 18.0;
const WIDE: f32 = 460.0;
const HEAD: f32 = 40.0;
const GAP: f32 = 16.0;
/// A format, and what is between two of them.
const TILE: f32 = 52.0;
const BETWEEN: f32 = 8.0;
/// What is said below them, and how far it is.
const FOOT: f32 = 50.0;
/// Where there are no formats to choose from.
const EMPTY: f32 = 96.0;
/// The sign for it.
pub const SIGN: char = '\u{E8AB}';

#[derive(Clone, Debug)]
pub enum Step {
    Rename(Vec<String>),
    Page(usize),
    ApplyNames,
    /// Begin with nothing.
    Open,
    These(Vec<String>),
    Zip(Vec<String>),
    /// Ask for files.
    Choose,
    To(To),
    Stop,
}

/// What is going on. It goes on when the panel is closed.
struct Job {
    files: Vec<String>,
    kind: convert::Kind,
    to: To,
    part: f32,
    stopping: bool,
}
/// What there is to see. A part of the state.
#[derive(Default)]
pub struct Convert {
    /// The files, all of one kind, and which.
    files: Vec<String>,
    kind: Option<convert::Kind>,
    /// What there is to say about them.
    about: String,
    offers: Vec<To>,
    job: Option<Job>,
    zipping: bool,
    rename: Option<rename::Preview>,
    naming: bool,
    revision: u64,
    /// How it went with these files.
    done: Option<Outcome>,
}
impl Convert {
    /// `like`: the one that says which kind it is about.
    fn take(&mut self, like: Option<&str>, files: &[String]) {
        self.rename = None;
        let first = like.and_then(kind_of).map(|k| (k, files.iter().filter(|f| kind_of(f) == Some(k)).cloned().collect::<Vec<_>>()));
        let (kind, mine) = first.or_else(|| together(files)).map_or((None, vec![]), |(k, f)| (Some(k), f));
        let left = files.len() - mine.len();
        self.about = match mine.as_slice() {
            [] => String::new(),
            [one] => std::fs::metadata(one).map_or(String::new(), |m| bytes(m.len().max(1024))),
            more => many(more.len() - 1, "and {} more file", "and {} more files"),
        };
        if left > 0 && !mine.is_empty() {
            self.about = [&self.about, &many(left, "{} of another kind is left out", "{} of another kind are left out")].into_iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
        }
        self.offers = kind.map_or(vec![], |k| offers(k, &mine, engine(k)));
        (self.files, self.kind, self.done) = (mine, kind, None);
    }
    /// It is about the files on view.
    fn mine(&self) -> Option<&Job> {
        self.job.as_ref().filter(|j| j.files == self.files)
    }
}
/// There is nothing to clean up as long as nothing goes wrong, but no unfinished file is to stay when the program ends.
#[derive(Default)]
pub struct Own {
    /// The entries in the menu of Explorer are there or not, and in which language.
    menu: Option<(bool, &'static str)>,
}
impl Drop for Own {
    fn drop(&mut self) {
        convert::end();
    }
}

const PANEL: What = What::Extra(Extra::Convert);

pub fn title() -> String {
    xt("Convert files").into()
}
pub fn key(st: &State) -> (String, String) {
    let x = &st.extras.convert;
    (format!("convert{:?}{}", x.files.first(), x.files.len()), String::new())
}
/// How many formats are next to each other, so that no row is left half empty.
fn across(formats: usize) -> usize {
    if formats > 5 {
        3
    } else {
        formats.max(1)
    }
}
fn middle(x: &Convert) -> f32 {
    match x.offers.len() {
        0 => EMPTY,
        n => n.div_ceil(across(n)) as f32 * (TILE + BETWEEN) - BETWEEN,
    }
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let x = &st.extras.convert;
    if x.rename.is_some() {
        return (660.0_f32.min(ctx.w - 40.), 422.);
    }
    (WIDE.min(ctx.w - 40.0), PAD * 2.0 + HEAD + GAP + middle(x) + GAP + FOOT)
}

pub fn share_label() -> &'static str {
    xt("Share")
}

fn act(s: Step) -> Act {
    Act::Extra(Do::Convert(s))
}
/// In the menu of files that were kept, if there is anything to do with them.
pub fn entry(files: &[String]) -> Option<(char, &'static str, Act)> {
    together(files).map(|_| (SIGN, xt("Convert"), act(Step::These(files.to_vec()))))
}
/// One choice per compatible group, in drop order. Unknown files still go into the ZIP.
pub fn drop_actions(files: &[String]) -> Vec<(char, String, Act)> {
    let mut groups: Vec<(convert::Kind, Vec<String>)> = vec![];
    for file in files {
        let Some(kind) = kind_of(file) else { continue };
        if let Some((_, group)) = groups.iter_mut().find(|(k, _)| *k == kind) {
            group.push(file.clone());
        } else {
            groups.push((kind, vec![file.clone()]));
        }
    }
    let mut actions = vec![];
    for (_, group) in groups {
        let first = name(&group[0]);
        let label = format!("{} ({}) · {first}", xt("Convert"), group.len());
        actions.push((SIGN, label, act(Step::These(group))));
    }
    actions.push(('\u{E8D5}', format!("ZIP ({})", files.len()), act(Step::Zip(files.to_vec()))));
    actions.push((g::EDIT, format!("Power Rename ({})", files.len()), act(Step::Rename(files.to_vec()))));
    actions
}
/// Next to files that were kept.
pub fn beside(ui: &mut Ui, kind: &StashKind, r: &mut Rect) {
    if let StashKind::Files(f) = kind {
        if let Some((glyph, name, act)) = entry(f) {
            ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), glyph, name, act);
        }
    }
}
/// Whether files that are let go there are to be converted.
pub fn takes(what: Option<&What>) -> bool {
    what == Some(&PANEL)
}
fn name(path: &str) -> String {
    Path::new(path).file_name().map_or(path.into(), |n| n.to_string_lossy().into_owned())
}
/// How it went, in a line and another one below it.
fn told(o: &Outcome) -> (String, String) {
    let saved = many(o.made.len(), "{} file saved", "{} files saved");
    let detail = || format!("{} · {}", name(&o.failed[0]), o.why);
    match (o.made.as_slice(), o.failed.as_slice()) {
        ([], []) => (xt("Stopped").into(), String::new()),
        ([], [one]) => (o.why.into(), name(one)),
        ([], _) => (xt("That did not work").into(), detail()),
        ([one], []) => (xt("Done").into(), xt1("Saved as {}", name(one))),
        (_, []) => (if o.stopped { xt("Stopped") } else { xt("Done") }.into(), saved),
        (_, bad) => (format!("{saved}, {}", many(bad.len(), "{} failure", "{} failures")), detail()),
    }
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let x = &st.extras.convert;
    if let Some(p) = &x.rename {
        return rename::draw(ui, p);
    }
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut top = a.cut_top(HEAD);
    ui.icon_button(top.cut_right(32.0).center(32.0, 32.0), g::CLOSE, xt("Close"), Act::Close);
    top.cut_right(4.0);
    a.cut_top(GAP);
    let foot = a.cut_bottom(FOOT);
    a.cut_bottom(GAP);
    let Some(first) = x.files.first() else {
        ui.text(xt("Convert files"), top, 18.0, 600, c.text);
        ui.empty(a, SIGN, xt("Pictures, sounds, films, PDF and Office files"), xt("Drop files here, or right-click them in Explorer"));
        return match x.job {
            Some(_) => state(ui, x, foot),
            None => wide_button(ui, foot, xt("Choose files"), act(Step::Choose)),
        };
    };
    ui.icon_button(top.cut_right(32.0).center(32.0, 32.0), g::FOLDER, xt("Choose other files"), act(Step::Choose));
    top.cut_right(10.0);
    ui.picture(&IconRef::File(first.clone()), top.cut_left(36.0).center(36.0, 36.0));
    top.cut_left(12.0);
    ui.text(&name(first), rect(top.x, top.y, top.w, 21.0), 14.5, 600, c.text);
    ui.text(&x.about, rect(top.x, top.y + 21.0, top.w, 18.0), 12.0, 400, c.dim);
    if x.offers.is_empty() {
        ui.empty(a, g::FILE, xt("This needs Microsoft Office or LibreOffice"), xt("LibreOffice is free"));
        return wide_button(ui, foot, xt("Get LibreOffice"), Act::Url(SITE.into()));
    }
    let across = across(x.offers.len());
    let one = (a.w - BETWEEN * (across - 1) as f32) / across as f32;
    for (i, to) in x.offers.iter().enumerate() {
        let r = rect(a.x + (i % across) as f32 * (one + BETWEEN), a.y + (i / across) as f32 * (TILE + BETWEEN), one, TILE);
        let coming = x.mine().is_some_and(|j| j.to == *to);
        if coming {
            ui.p.fill(r, 14.0, c.accent);
        } else {
            ui.plate(r, 14.0, c.card);
        }
        let ink = if coming { c.on_accent } else { [c.text, c.faint][x.job.is_some() as usize] };
        ui.center(to.name(), r.inset(4.0, 0.0), 14.0, 600, ink);
        // One after the other.
        if x.job.is_none() {
            ui.spot(r, to.name(), 14.0, act(Step::To(*to)));
        }
    }
    state(ui, x, foot);
}
fn wide_button(ui: &mut Ui, r: Rect, label: &str, a: Act) {
    let w = (ui.p.measure(label, 13.0, 600) + 48.0).min(r.w);
    ui.button(r.center(w, 36.0), None, label, Kind::Primary, a);
}
/// Below the formats: what is going on, how it went, or what will happen.
fn state(ui: &mut Ui, x: &Convert, mut a: Rect) {
    let c = ui.c;
    let line = a.cut_bottom(4.0);
    a.cut_bottom(6.0);
    let say = |ui: &mut Ui, a: Rect, title: &str, sub: &str| {
        if sub.is_empty() {
            return ui.text(title, a, 13.0, 600, c.text);
        }
        ui.text(title, rect(a.x, a.y + 1.0, a.w, 19.0), 13.0, 600, c.text);
        ui.text(sub, rect(a.x, a.y + 20.0, a.w, 18.0), 12.0, 400, c.dim);
    };
    if let Some(j) = &x.job {
        let stop = xt("Stop");
        let w = ui.p.measure(stop, 13.0, 600) + 32.0;
        if !j.stopping {
            ui.button(a.cut_right(w).center(w, 32.0), None, stop, Kind::Normal, act(Step::Stop));
            a.cut_right(12.0);
        }
        let what = match j.files.as_slice() {
            [one] => name(one),
            all => many(all.len(), "{} file", "{} files"),
        };
        // An office does not say how far it is.
        let far = if needs_office(j.kind) || j.kind == convert::Kind::Pdf { xt("This can take a moment").to_string() } else { percent((j.part * 100.0) as u8) };
        say(ui, a, &format!("{what} → {}", j.to.name()), if j.stopping { xt("Stopping…") } else { &far });
        ui.p.fill(line, 2.0, c.track);
        return ui.p.fill(rect(line.x, line.y, (line.w * j.part.clamp(0.0, 1.0)).max(4.0), line.h), 2.0, c.accent);
    }
    let Some(o) = &x.done else {
        let more = x.files.len() > 1 && x.offers.contains(&To::Pdf) && x.kind == Some(convert::Kind::Picture);
        return say(ui, a, xt("The originals stay as they are"), if more { xt("As a PDF all of them become one file") } else { xt("The new files come next to them") });
    };
    let (title, sub) = told(o);
    if let Some(first) = o.failed.first() {
        let (label, retry) = if o.failed.len() == 1 {
            (format!("{} · {}", xt("Try again"), name(first)), act(Step::These(vec![first.clone()])))
        } else {
            (xt("Try again").into(), Act::Open(What::Menu(crate::state::Menu::RetryFiles(o.failed.clone()))))
        };
        ui.icon_button(a.cut_right(32.0).center(32.0, 32.0), g::REFRESH, &label, retry);
        a.cut_right(4.0);
    }
    if let Some(one) = o.made.first() {
        ui.icon_button(a.cut_right(32.0).center(32.0, 32.0), g::FOLDER, xt("Show in folder"), Act::Reveal(one.clone()));
        a.cut_right(4.0);
        if o.made.len() == 1 {
            let open = xt("Open");
            let w = ui.p.measure(open, 13.0, 600) + 32.0;
            ui.button(a.cut_right(w).center(w, 32.0), None, open, Kind::Normal, Act::Url(one.clone()));
        }
        a.cut_right(12.0);
    }
    let (glyph, bg, ink) = if o.failed.is_empty() && !o.stopped { (g::CHECK, c.accent, c.on_accent) } else { (g::INFO, c.track, c.text) };
    let mark = a.cut_left(26.0).center(26.0, 26.0);
    ui.p.circle(mark.cx(), mark.cy(), 13.0, bg);
    ui.p.icon(glyph, mark, 13.0, ink);
    a.cut_left(12.0);
    say(ui, a, &title, &sub);
}

impl App {
    fn post_convert(&self) -> Post<convert::News> {
        self.link.post(|n| Msg::Extra(News::Convert(n)))
    }
    /// See that the menu of Explorer is as it was chosen. Only by a copy that stays: one that is only tried out leaves nothing.
    pub fn mind_convert(&mut self) {
        if self.run.trial || self.run.hands_off {
            return;
        }
        let want = (self.st.cfg.extras.convert_menu, smooth_core::i18n::language_code());
        let first = self.extras.convert.menu.is_none();
        if self.extras.convert.menu.replace(want) != Some(want) {
            smooth_platform::util::thread("convert", move || {
                let stays = crate::install::installed() || crate::install::autostart();
                if let (Ok(exe), true) = (std::env::current_exe(), stays || !want.0) {
                    convert::menu::set(want.0, &exe);
                }
            });
        }
        if first {
            // It may have been started for them.
            self.files_called();
        }
    }
    /// Files were chosen in Explorer. All of them are there a moment later.
    pub fn files_called(&mut self) {
        self.later(Tick::Extra(Beat::Files), 300);
    }
    pub fn take_files(&mut self) {
        let files = convert::menu::collect();
        if !files.is_empty() {
            self.convert_these(None, &files);
        }
    }
    /// With these files. `like`: the one that says which kind it is about.
    pub fn convert_these(&mut self, like: Option<&str>, files: &[String]) {
        self.st.extras.convert.take(like, files);
        self.show_convert();
    }
    fn show_convert(&mut self) {
        if self.panel() != Some(&PANEL) {
            // Where somebody has been looking at the file.
            let monitor = self.shown.panel.as_ref().map(|p| p.monitor);
            self.open(PANEL, monitor, None);
        }
        self.dirty |= topic::VIEW;
    }
    pub fn convert_step(&mut self, s: Step) {
        let x = &mut self.st.extras.convert;
        match s {
            Step::Rename(files) => self.start_rename(files),
            Step::ApplyNames => self.apply_names(),
            Step::Page(page) => {
                if let Some(p) = &mut x.rename {
                    p.page = page;
                }
                self.dirty |= topic::VIEW;
            }
            Step::Open => {
                x.take(None, &[]);
                self.show_convert();
            }
            Step::These(files) => self.convert_these(None, &files),
            Step::Zip(_) if x.zipping => self.say("Smart Drop", xt("This can take a moment")),
            Step::Zip(files) => {
                x.zipping = true;
                self.say("Smart Drop", &format!("ZIP ({})", files.len()));
                convert::compress(self.post_convert(), files);
            }
            Step::Choose => {
                self.close(false);
                convert::choose(self.post_convert());
            }
            Step::To(to) => {
                let Some(kind) = x.kind.filter(|_| x.job.is_none()) else { return };
                let files = x.files.clone();
                x.done = None;
                if convert::start(self.post_convert(), files.clone(), kind, to) {
                    self.st.extras.convert.job = Some(Job { files, kind, to, part: 0.0, stopping: false });
                }
            }
            Step::Stop => {
                convert::stop();
                if let Some(j) = &mut x.job {
                    j.stopping = true;
                }
            }
        }
        self.dirty |= topic::VIEW;
    }
    pub fn convert_told(&mut self, n: convert::News) {
        let seen = self.panel() == Some(&PANEL);
        let x = &mut self.st.extras.convert;
        if matches!(n, convert::News::Archive(_)) {
            x.zipping = false;
        }
        match n {
            convert::News::Archive(result) => match result {
                Ok(path) => {
                    self.say(xt("Done"), &xt1("Saved as {}", name(&path)));
                    if let Some(t) = &mut self.st.toast {
                        t.note.click = Some(Click::Open(path));
                    }
                }
                Err(reason) => self.say(xt("That did not work"), &reason),
            },
            // Somebody thought better of it. Back to what there was.
            convert::News::Files(f) if f.is_empty() => {
                if !x.files.is_empty() {
                    self.show_convert();
                }
            }
            convert::News::Files(f) => self.convert_these(None, &f),
            convert::News::Part(p) => {
                if let Some(j) = &mut x.job {
                    j.part = p;
                }
                if seen {
                    self.dirty |= topic::VIEW;
                }
            }
            convert::News::Done(o) => {
                let Some(job) = x.job.take() else { return };
                let mine = x.files == job.files;
                if mine {
                    x.done = Some(o.clone());
                }
                self.dirty |= topic::VIEW;
                if !(seen && mine || o.stopped) {
                    let (title, sub) = told(&o);
                    self.say(&title, &sub);
                    // A click opens the file, or the folder in which all of them are.
                    let folder = || o.made.first().and_then(|f| Path::new(f).parent()).map(|d| d.to_string_lossy().into_owned());
                    let to = if o.made.len() == 1 { o.made.first().cloned() } else { folder() };
                    if let Some(t) = &mut self.st.toast {
                        t.note.click = to.map(Click::Open);
                    }
                }
            }
        }
    }
}

/// For pictures of the interface: `convert`, `convert=C:\some\file`, or one of the states below.
pub fn show(st: &mut State, what: &str) {
    let x = &mut st.extras.convert;
    let files = |names: &[&str]| names.iter().map(|n| format!("C:\\Users\\Moi\\Images\\{n}")).collect::<Vec<_>>();
    let (one, more) = (files(&["Vacances à la mer.png"]), files(&["Vacances à la mer.png", "b.png", "c.webp", "d.jpg", "notes.txt"]));
    let job = |files: Vec<String>, kind, to, part| Some(Job { files, kind, to, part, stopping: false });
    let made = |n: usize| (0..n).map(|i| format!("C:\\Users\\Moi\\Images\\Vacances à la mer{}.jpg", if i == 0 { String::new() } else { format!(" ({i})") })).collect();
    match what {
        "rename" | "rename-conflict" => rename::sample(st, more, what == "rename-conflict"),
        "" => {}
        "one" | "goes" | "done" => {
            x.take(None, &one);
            x.about = bytes(2_400_000);
            if what == "goes" {
                x.job = job(one.clone(), convert::Kind::Picture, To::Jpg, 0.45);
            } else if what == "done" {
                x.done = Some(Outcome { made: made(1), ..Default::default() });
            }
        }
        "more" => x.take(None, &more),
        "failed" => {
            x.take(None, &more);
            x.done = Some(Outcome { made: made(3), failed: more[1..2].to_vec(), why: xt("Windows cannot read that picture"), stopped: false });
        }
        "poor" => {
            x.take(None, &files(&["Lettre.docx"]));
            x.offers.clear();
        }
        path => x.take(None, &[path.into()]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::{screen, state as empty_state, Easel};

    fn said(o: Outcome) -> (String, String) {
        told(&o)
    }
    #[test]
    fn it_says_how_it_went() {
        let f = |n: usize| (0..n).map(|i| format!(r"C:\x\{i}.png")).collect::<Vec<_>>();
        let s = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(said(Outcome { made: f(1), ..Default::default() }), s("Done", "Saved as 0.png"));
        assert_eq!(said(Outcome { made: f(3), ..Default::default() }), s("Done", "3 files saved"));
        assert_eq!(said(Outcome { failed: f(1), why: "Why", ..Default::default() }), s("Why", "0.png"));
        assert_eq!(said(Outcome { made: f(2), failed: f(1), why: "Why", ..Default::default() }), s("2 files saved, 1 failure", "0.png · Why"));
        assert_eq!(said(Outcome { stopped: true, ..Default::default() }), s("Stopped", ""));
        assert_eq!(said(Outcome { made: f(2), stopped: true, ..Default::default() }), s("Stopped", "2 files saved"));
    }
    #[test]
    fn smart_drop_groups_by_type_without_losing_unknown_files() {
        let files = ["a.png", "b.mp3", "c.jpg", "d.xyz"].map(String::from);
        let actions = drop_actions(&files);
        assert_eq!(actions.len(), 4);
        assert!(matches!(&actions[3].2, Act::Extra(Do::Convert(Step::Rename(v))) if v == &files));
        assert!(matches!(&actions[0].2, Act::Extra(Do::Convert(Step::These(v))) if v == &["a.png", "c.jpg"]));
        assert!(matches!(&actions[1].2, Act::Extra(Do::Convert(Step::These(v))) if v == &["b.mp3"]));
        assert!(matches!(&actions[2].2, Act::Extra(Do::Convert(Step::Zip(v))) if v == &files));
    }
    #[test]
    fn everything_in_the_panel_is_within_it() {
        let easel = Easel::new();
        let ctx = screen(800.0);
        for what in ["", "one", "goes", "done", "more", "failed", "poor"] {
            let mut st = empty_state();
            show(&mut st, what);
            let (w, h) = size(&st, ctx);
            let out = easel.draw(&st, ctx, (w, h), draw);
            assert!(out.spots.iter().all(|s| s.r.x >= PAD - 0.5 && s.r.right() <= w - PAD + 0.5 && s.r.y >= PAD - 0.5 && s.r.bottom() <= h - PAD + 0.5), "{what}");
            let tiles = out.spots.iter().filter(|s| matches!(s.act, Act::Extra(Do::Convert(Step::To(_))))).count();
            let x = &st.extras.convert;
            assert_eq!(tiles, if x.job.is_some() { 0 } else { x.offers.len() }, "{what}");
            if what == "failed" {
                assert!(out.spots.iter().any(|s| matches!(&s.act, Act::Extra(Do::Convert(Step::These(v))) if v == &x.done.as_ref().unwrap().failed)));
            }
            let has = |label: &str| out.spots.iter().any(|s| s.label == label);
            assert_eq!(
                [has("Stop"), has("Open"), has("Show in folder"), has("Get LibreOffice"), has("Choose files")],
                [what == "goes", what == "done", what == "done" || what == "failed", what == "poor", what.is_empty()],
                "{what}"
            );
        }
    }
    #[test]
    fn files_of_another_kind_are_left_out() {
        let files: Vec<String> = ["a.txt", "b.png", "c.png"].iter().map(|f| f.to_string()).collect();
        let mut x = Convert::default();
        // The one that was looked at says what it is about, or else the first.
        x.take(Some("c.png"), &files);
        assert_eq!((x.files.as_slice(), x.kind), (&files[1..], Some(convert::Kind::Picture)));
        assert_eq!(x.about, "and 1 more file · 1 of another kind is left out");
        x.take(None, &files);
        assert_eq!((x.files.as_slice(), x.kind), (&files[..1], Some(convert::Kind::Document)));
        x.take(None, &["a.exe".to_string()]);
        assert!(x.files.is_empty() && x.offers.is_empty() && x.about.is_empty());
        assert!(entry(&files).is_some() && entry(&["a.exe".to_string()]).is_none());
    }
}
