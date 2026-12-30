//! The panel with wallpapers from the internet, and the one that changes every day. Where they come from and how they get onto
//! the desktop is in `smooth_extras::walls`.
use super::{Beat, Do, Extra, News};
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::state::{Act, State, What};
use crate::ui::{g, Ctx, Kind, Role, Ui};
use crate::views::topic;
use smooth_core::color::Color;
use smooth_core::extras::Daily;
use smooth_core::{rect, Rect};
use smooth_extras::lang::xt;
use smooth_extras::walls::{self, sources, Pick, Trouble};
use smooth_platform::image::{self, Pixels};
use smooth_platform::{util, Post};
use sources::Picture;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PAD: f32 = 18.0;
/// The line with the name, the sections, and the line below the pictures.
const TOP: f32 = 34.0;
const CHIPS: f32 = 34.0;
const FOOT: f32 = 32.0;
const GAP: f32 = 12.0;
/// Between two pictures.
const BETWEEN: f32 = 10.0;
const ROUND: f32 = 12.0;
/// About so wide is a picture.
const WIDE: f32 = 250.0;
/// The keys of our pictures begin with it.
pub const PICTURES: &str = "walls:";
/// What was found is asked for again after so long.
const FRESH: Duration = Duration::from_secs(2 * 3600);
/// The first picture of the day waits so long for the network after the program has begun, in seconds.
const CALM: i64 = 15;

#[derive(Clone, Debug)]
pub enum Step {
    Section(Daily),
    Choose(Pick),
    /// A new one every day from the section that is shown, or not any longer.
    EveryDay,
    Again,
}

/// What is known of a section.
#[derive(Default)]
struct Shelf {
    pictures: Vec<Picture>,
    /// Somebody is asking. It turns false when nobody looks at the section any more.
    asking: Option<Arc<AtomicBool>>,
    /// When it was asked last, on which day, and whether there was an answer.
    asked: Option<(Instant, i64, bool)>,
}
impl Shelf {
    fn old(&self, now: Instant, today: i64) -> bool {
        self.asking.is_none() && self.asked.is_none_or(|(at, day, ok)| ok && (day != today || now.duration_since(at) > FRESH))
    }
}

/// One change at a time. Of what is clicked in the meantime only the last one counts.
#[derive(Default)]
struct Changes {
    going: Option<Pick>,
    next: Option<Pick>,
}
impl Changes {
    /// The one to begin with now, unless another one is going on.
    fn click(&mut self, p: Pick) -> Option<Pick> {
        if self.going.is_none() {
            self.going = Some(p);
            return self.going.clone();
        }
        self.next = (self.going.as_ref() != Some(&p)).then_some(p);
        None
    }
    /// That one is done. Returns the one to go on with.
    fn done(&mut self) -> Option<Pick> {
        self.going = self.next.take();
        self.going.clone()
    }
    /// The one that will be on the desktop in the end.
    fn last(&self) -> Option<&Pick> {
        self.next.as_ref().or(self.going.as_ref())
    }
}

/// What there is to see. A part of the state.
#[derive(Default)]
pub struct Walls {
    /// The section somebody chose.
    at: Option<Daily>,
    shelves: HashMap<Daily, Shelf>,
    /// The files with the small pictures.
    small: HashMap<Pick, String>,
    /// What is on the desktop.
    now: Option<Pick>,
    changes: Changes,
    trouble: Option<Trouble>,
}
impl Walls {
    fn pictures(&self, of: Daily) -> &[Picture] {
        self.shelves.get(&of).map_or(&[], |s| &s.pictures)
    }
    fn picture(&self, id: &str) -> Option<&Picture> {
        self.shelves.values().flat_map(|s| &s.pictures).find(|p| p.id == id)
    }
}
/// The picture of the day, when it was looked for last.
#[derive(Clone, Copy)]
struct Last {
    of: Daily,
    day: i64,
    at: Instant,
    /// How often in a row there was no answer.
    failed: u32,
}
#[derive(Default)]
pub struct Own {
    /// When the program was started.
    began: Option<Instant>,
    open: bool,
    last: Option<Last>,
    /// Somebody is looking for the one of today.
    looking: bool,
}

const PANEL: What = What::Extra(Extra::Walls);

pub fn section(st: &State) -> Daily {
    st.extras.walls.at.unwrap_or(match st.cfg.extras.daily {
        Daily::Off => Daily::Bing,
        of => of,
    })
}
pub fn name(of: Daily) -> &'static str {
    match of {
        Daily::Off => xt("Off"),
        Daily::Bing => "Bing",
        Daily::Photos => xt("Photos"),
        Daily::Nature => xt("Nature"),
        Daily::Space => xt("Outer space"),
        Daily::City => xt("Cities"),
        Daily::Minimal => xt("Minimal"),
        Daily::Calm => xt("Calm"),
        Daily::Anime => xt("Anime"),
        Daily::Ghibli => "Ghibli",
    }
}
pub fn title() -> String {
    xt("Wallpapers").into()
}
pub fn key(st: &State) -> (String, String) {
    ("walls".into(), format!("{:?}", section(st)))
}
pub fn size(ctx: Ctx) -> (f32, f32) {
    ((WIDE * 3.0 + BETWEEN * 2.0 + PAD * 2.0).min(ctx.w - 40.0), 640.0f32.min(ctx.h - 90.0))
}

fn act(s: Step) -> Act {
    Act::Extra(Do::Walls(s))
}
/// Next to the button of Smooth in the panel of the wallpaper. Returns the room that is left for that one.
pub fn beside(ui: &mut Ui, mut r: Rect) -> Rect {
    let ours = r.cut_left((r.w - 8.0) / 2.0);
    r.cut_left(8.0);
    ui.button(ours, None, xt("From the internet"), Kind::Normal, Act::Open(PANEL));
    r
}
/// What is on a picture and who made it.
fn about(p: &Picture) -> String {
    match (p.title.is_empty(), p.by.is_empty()) {
        (false, false) => format!("{} (© {})", p.title, p.by),
        (true, false) => xt("Photo by {}").replace("{}", &p.by),
        _ => p.title.clone(),
    }
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let w = &st.extras.walls;
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut top = a.cut_top(TOP);
    ui.icon_button(top.cut_right(32.0).center(32.0, 32.0), g::CLOSE, xt("Close"), Act::Close);
    top.cut_right(10.0);
    let daily = xt("A new one every day");
    let of = section(st);
    let switch = top.cut_right(ui.p.measure(daily, 13.0, 400) + 42.0 + 12.0 + 20.0);
    ui.text(daily, rect(switch.x + 10.0, switch.y, switch.w - 64.0, switch.h), 13.0, 400, c.text);
    ui.toggle(switch, 10.0, 10.0, st.cfg.extras.daily == of, daily, act(Step::EveryDay));
    ui.text(xt("Wallpapers"), top, 18.0, 600, c.text);
    a.cut_top(GAP);
    let chips: Vec<_> = sources::ALL.iter().map(|s| (name(*s).to_string(), *s == of, act(Step::Section(*s)))).collect();
    ui.segments(a.cut_top(CHIPS), &chips);
    a.cut_top(GAP);
    foot(ui, w, of, a.cut_bottom(FOOT));
    a.cut_bottom(GAP);
    let n = w.pictures(of).len();
    if n > 0 {
        let (_, row, rows) = grid(a.w, n + 1);
        ui.out.body = Some((a, rows as f32 * row - BETWEEN));
    } else {
        match w.trouble.filter(|_| w.shelves.get(&of).is_none_or(|s| s.asking.is_none())) {
            Some(t) => ui.empty(a, g::GLOBE, t.say(), ""),
            None => ui.empty(a, g::PICTURE, xt("Looking for pictures…"), ""),
        }
    }
}
/// Below the pictures: what went wrong, or what is on the desktop.
fn foot(ui: &mut Ui, w: &Walls, of: Daily, mut a: Rect) {
    let c = ui.c;
    if let Some(t) = w.trouble {
        let again = xt("Try again");
        let wide = ui.p.measure(again, 13.0, 600) + 32.0;
        ui.button(a.cut_right(wide), None, again, Kind::Normal, act(Step::Again));
        a.cut_right(12.0);
        // Where there are no pictures it is said in their place.
        if !w.pictures(of).is_empty() {
            ui.text(t.say(), a, 12.5, 400, c.text);
        }
        return;
    }
    let Some(p) = w.now.as_ref().and_then(|p| if let Pick::Picture(id) = p { w.picture(id) } else { None }) else {
        return ui.text(&xt("From {}. Your own wallpaper is kept.").replace("{}", sources::service(of)), a, 12.5, 400, c.dim);
    };
    if !p.page.is_empty() {
        ui.icon_button(a.cut_right(FOOT), g::GLOBE, xt("Its page on the internet"), Act::Url(p.page.clone()));
        a.cut_right(10.0);
    }
    let about = about(p);
    ui.text(if about.is_empty() { sources::service(of) } else { &about }, a, 12.5, 400, c.dim);
}

/// How many are next to each other, how high a row is with the space below it, and how many rows there are.
fn grid(w: f32, n: usize) -> (usize, f32, usize) {
    let across = ((w + BETWEEN) / (WIDE + BETWEEN)).round().max(1.0) as usize;
    let one = (w - BETWEEN * (across - 1) as f32) / across as f32;
    (across, (one * 9.0 / 16.0).round() + BETWEEN, n.div_ceil(across))
}
pub fn body(ui: &mut Ui) {
    let st = ui.st;
    let w = &st.extras.walls;
    let all = w.pictures(section(st));
    let a = ui.p.area();
    let (across, row, _) = grid(a.w, all.len() + 1);
    let one = (a.w - BETWEEN * (across - 1) as f32) / across as f32;
    let picks = std::iter::once((Pick::Yours, xt("Your own").to_string()));
    let picks = picks.chain(all.iter().map(|p| (Pick::Picture(p.id.clone()), about(p))));
    for (i, (pick, about)) in picks.enumerate() {
        let r = rect((i % across) as f32 * (one + BETWEEN), (i / across) as f32 * row, one, row - BETWEEN);
        card(ui, w, &pick, &about, i, r);
    }
}
fn card(ui: &mut Ui, w: &Walls, pick: &Pick, about: &str, i: usize, r: Rect) {
    let c = ui.c;
    let (on, coming) = (w.changes.last().or(w.now.as_ref()) == Some(pick), w.changes.last() == Some(pick));
    if ui.p.sees(r) {
        match w.small.get(pick).and_then(|f| ui.st.icon(&format!("{PICTURES}{f}"))) {
            Some(b) => ui.p.image(&b, r, ROUND, 1.0),
            None => {
                ui.plate(r, ROUND, c.card);
                ui.p.icon(g::PICTURE, r, 20.0, c.faint);
            }
        }
        if *pick == Pick::Yours {
            let shade = rect(r.x, r.bottom() - 44.0, r.w, 44.0);
            ui.p.fill_gradient(shade, ROUND, &[(0.0, Color::BLACK.alpha(0.0)), (1.0, Color::BLACK.alpha(0.65))], false);
            ui.text(about, rect(r.x + 12.0, r.bottom() - 28.0, r.w - 24.0, 20.0), 12.5, 600, Color::WHITE);
        }
        if coming {
            ui.p.fill(r, ROUND, Color::BLACK.alpha(0.5));
            ui.p.icon(g::DOWNLOAD, r, 22.0, Color::WHITE);
        }
        if on {
            ui.p.stroke(r, ROUND, 3.0, c.accent);
            if !coming {
                ui.p.circle(r.right() - 18.0, r.y + 18.0, 10.0, c.accent);
                ui.p.icon(g::CHECK, rect(r.right() - 28.0, r.y + 8.0, 20.0, 20.0), 11.0, c.on_accent);
            }
        }
    }
    let label = if about.is_empty() { format!("{} {i}", xt("Picture")) } else { about.to_string() };
    let s = ui.spot(r, &label, ROUND, act(Step::Choose(pick.clone())));
    s.role = Role::Radio(on);
    // What it is called is written on that one already.
    s.tip = (*pick != Pick::Yours && !about.is_empty()).then_some(label);
}
/// A small picture. Slow.
pub fn picture(file: &str) -> Option<Pixels> {
    image::load(file, sources::SMALL.0).ok()
}

/// In how many seconds the picture of the day is to be looked for, `now` seconds after midnight. `last`: when that was done for
/// the same section, how many days ago, how many seconds ago, and how often in a row it did not work.
fn due(of: Daily, now: i64, last: Option<(i64, i64, u32)>) -> i64 {
    let midnight = 86_400 - now + 5;
    let wait = match last {
        None => 0,
        // It may only be that the network is not there yet. After that, less and less often.
        Some((_, ago, failed)) if failed > 0 => (30i64 << failed.min(7)).min(3600) - ago,
        Some((days, ..)) if days != 0 => 0,
        // The new one of Bing comes at any time.
        Some((_, ago, _)) if of == Daily::Bing => 2 * 3600 - ago,
        Some(_) => midnight,
    };
    wait.clamp(0, midnight)
}

impl App {
    fn post_walls(&self) -> Post<walls::News> {
        self.link.post(|n| Msg::Extra(News::Walls(n)))
    }
    /// After every painting.
    pub fn mind_walls(&mut self) {
        self.extras.walls.began.get_or_insert_with(Instant::now);
        let open = self.panel() == Some(&PANEL);
        let was = std::mem::replace(&mut self.extras.walls.open, open);
        let of = section(&self.st);
        let w = &mut self.st.extras.walls;
        for (s, shelf) in &w.shelves {
            if let Some(asking) = &shelf.asking {
                asking.store(open && *s == of, Relaxed);
            }
        }
        if open {
            if !was {
                self.cancel(Tick::Extra(Beat::Walls));
                // What did not work before may work now.
                let w = &mut self.st.extras.walls;
                w.trouble = None;
                w.shelves.values_mut().filter(|s| s.asked.is_some_and(|a| !a.2)).for_each(|s| s.asked = None);
            }
            self.ask_section(of);
        } else if was {
            // By then it has faded away.
            self.later(Tick::Extra(Beat::Walls), 300);
        }
        self.mind_daily();
    }
    fn ask_section(&mut self, of: Daily) {
        let post = self.post_walls();
        let shelf = self.st.extras.walls.shelves.entry(of).or_default();
        if shelf.old(Instant::now(), walls::today()) {
            let asking = Arc::new(AtomicBool::new(true));
            shelf.asking = Some(asking.clone());
            walls::look(post, of, asking);
        }
    }
    /// The panel is out of sight.
    pub fn walls_gone(&mut self) {
        self.st.icons.borrow_mut().retain(|k, _| !k.starts_with(PICTURES));
    }

    /// See that somebody looks for the picture of the day when it is time.
    fn mind_daily(&mut self) {
        let (of, beat) = (self.st.cfg.extras.daily, Tick::Extra(Beat::Daily));
        if of == Daily::Off || self.run.trial || self.run.hands_off {
            return self.cancel(beat);
        }
        let own = &self.extras.walls;
        if own.looking || self.waiting(beat) && own.last.is_none_or(|l| l.of == of) {
            return;
        }
        let last = own.last.filter(|l| l.of == of).map(|l| (walls::today() - l.day, l.at.elapsed().as_secs() as i64, l.failed));
        // Not in the first moments after the computer was switched on.
        let calm = if own.began.is_some_and(|b| b.elapsed().as_secs() < 60) && own.last.is_none() { CALM } else { 0 };
        let wait = due(of, util::local_now().rem_euclid(86_400), last).max(calm);
        self.later(beat, wait as u64 * 1000);
    }
    pub fn daily_wall(&mut self) {
        let of = self.st.cfg.extras.daily;
        if of != Daily::Off {
            self.extras.walls.looking = true;
            walls::daily(self.post_walls(), of);
        }
    }

    pub fn walls_step(&mut self, s: Step) {
        let of = section(&self.st);
        let w = &mut self.st.extras.walls;
        match s {
            Step::Section(s) => (w.at, w.trouble) = (Some(s), None),
            Step::EveryDay => {
                // It stays with the section on view.
                w.at = Some(of);
                self.set(move |c| c.extras.daily = if c.extras.daily == of { Daily::Off } else { of });
            }
            Step::Again => {
                w.trouble = None;
                if let Some(s) = w.shelves.get_mut(&of).filter(|s| s.asked.is_some_and(|a| !a.2)) {
                    s.asked = None;
                }
            }
            Step::Choose(p) => {
                w.trouble = None;
                if let Some(p) = w.changes.click(p) {
                    walls::choose(self.post_walls(), p);
                }
            }
        }
        self.dirty |= topic::VIEW;
    }
    pub fn walls_told(&mut self, n: walls::News) {
        let of = section(&self.st);
        let w = &mut self.st.extras.walls;
        match n {
            walls::News::Pictures(s, v) => w.shelves.entry(s).or_default().pictures = v,
            walls::News::Now(p) => w.now = Some(p),
            walls::News::Small(p, file) => {
                // The same name can stand for another picture now.
                self.st.icons.borrow_mut().remove(&format!("{PICTURES}{file}"));
                w.small.insert(p, file);
            }
            walls::News::Looked(s, done) => {
                let shelf = w.shelves.entry(s).or_default();
                // Where somebody turned away in the middle of it, there is still something to do.
                let whole = shelf.asking.take().is_none_or(|a| a.load(Relaxed));
                shelf.asked = whole.then(|| (Instant::now(), walls::today(), done.is_ok()));
                if s == of && whole {
                    w.trouble = done.err();
                }
            }
            walls::News::Changed(done) => {
                w.trouble = done.err();
                if let Some(p) = w.changes.done() {
                    walls::choose(self.post_walls(), p);
                }
            }
            walls::News::Day(done) => {
                let own = &mut self.extras.walls;
                let day = self.st.cfg.extras.daily;
                let failed = own.last.filter(|l| l.of == day).map_or(0, |l| l.failed);
                own.looking = false;
                own.last = Some(Last { of: day, day: walls::today(), at: Instant::now(), failed: if done.is_ok() { 0 } else { failed + 1 } });
                self.cancel(Tick::Extra(Beat::Daily));
            }
        }
        self.dirty |= topic::VIEW;
    }
}

/// For pictures of the interface: `walls`, or `walls=nature`.
pub fn show(st: &mut State, what: &str) {
    let of = sources::ALL.into_iter().find(|s| sources::name(*s) == what).unwrap_or(Daily::Bing);
    let files = smooth_platform::wallpaper::choices(12);
    let w = &mut st.extras.walls;
    w.at = Some(of);
    let pictures: Vec<Picture> =
        (0..files.len().max(6)).map(|i| Picture { id: format!("ps-{i}"), title: "Un lac au matin, quelque part".into(), by: "Quelqu'un".into(), page: "https://unsplash.com/".into() }).collect();
    for (p, f) in pictures.iter().zip(&files) {
        w.small.insert(Pick::Picture(p.id.clone()), f.clone());
    }
    if let Some(f) = files.last() {
        w.small.insert(Pick::Yours, f.clone());
    }
    w.now = Some(Pick::Picture("ps-1".into()));
    w.shelves.insert(of, Shelf { pictures, ..Default::default() });
    if what == "off" {
        (w.shelves, w.trouble, w.now) = (HashMap::new(), Some(Trouble::Offline), Some(Pick::Yours));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::{screen, state, Easel};

    #[test]
    fn of_several_clicks_the_last_one_counts() {
        let p = |n: &str| Pick::Picture(n.into());
        let mut c = Changes::default();
        assert_eq!(c.click(p("a")), Some(p("a")));
        assert_eq!((c.click(p("b")), c.click(Pick::Yours)), (None, None));
        assert_eq!(c.last(), Some(&Pick::Yours));
        assert_eq!((c.done(), c.done()), (Some(Pick::Yours), None));
        // Back to the one that is on its way anyway.
        assert_eq!((c.click(p("a")), c.click(p("b")), c.click(p("a")), c.done()), (Some(p("a")), None, None, None));
        assert_eq!(c.last(), None);
    }
    #[test]
    fn the_picture_of_the_day_is_looked_for_once_a_day_and_again_when_that_failed() {
        let noon = 43_200;
        assert_eq!(due(Daily::Nature, noon, None), 0);
        assert_eq!(due(Daily::Nature, noon, Some((0, 100, 0))), 43_205);
        assert_eq!(due(Daily::Nature, noon, Some((1, 100, 0))), 0);
        assert_eq!(due(Daily::Bing, noon, Some((0, 100, 0))), 7100);
        assert_eq!(due(Daily::Bing, 86_000, Some((0, 100, 0))), 405, "a new day comes first");
        let waits: Vec<i64> = (1..9).map(|n| due(Daily::Nature, noon, Some((0, 0, n)))).collect();
        assert_eq!(waits, [60, 120, 240, 480, 960, 1920, 3600, 3600]);
        assert_eq!(due(Daily::Nature, noon, Some((0, 500, 1))), 0);
    }
    #[test]
    fn everything_can_be_chosen_and_what_is_there_is_marked() {
        let easel = Easel::new();
        let (ctx, mut st) = (screen(1080.0), state());
        show(&mut st, "nature");
        let n = st.extras.walls.pictures(Daily::Nature).len();
        let out = easel.draw(&st, ctx, size(ctx), draw);
        let (area, high) = out.body.unwrap();
        assert!(out.spots.iter().any(|s| matches!(&s.act, Act::Extra(Do::Walls(Step::EveryDay))) && s.role == Role::Toggle(false)));
        assert_eq!(out.spots.iter().filter(|s| matches!(&s.act, Act::Extra(Do::Walls(Step::Section(_))))).count(), 9);
        let out = easel.draw(&st, ctx, (area.w, high), body);
        assert_eq!(out.spots.len(), n + 1);
        assert!(out.spots.iter().all(|s| s.r.right() <= area.w + 0.5 && s.r.bottom() <= high + 0.5));
        let on: Vec<usize> = out.spots.iter().enumerate().filter(|(_, s)| s.role == Role::Radio(true)).map(|(i, _)| i).collect();
        assert_eq!(on, [2]);
        // Without a network it says so, and offers to try again.
        show(&mut st, "off");
        let out = easel.draw(&st, ctx, size(ctx), draw);
        assert!(out.body.is_none() && out.spots.iter().any(|s| matches!(&s.act, Act::Extra(Do::Walls(Step::Again)))));
    }
    #[test]
    fn narrow_screens_get_fewer_in_a_row() {
        assert_eq!(grid(770.0, 25), (3, 151.0, 9));
        assert_eq!(grid(500.0, 25).0, 2);
        assert_eq!(grid(120.0, 3), (1, 78.0, 3));
    }
}
