//! The panel with wallpapers from the internet, and the one that changes every day. Where they come from and how they get onto
//! the desktop is in `smooth_extras::walls`.
use super::{Beat, Do, Extra, News, Text};
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::state::{Act, Field, State, What};
use crate::ui::{g, Ctx, Kind, Role, Ui};
use crate::views::topic;
use smooth_core::color::Color;
use smooth_core::edit::TextBox;
use smooth_core::extras::Daily;
use smooth_core::{rect, Rect};
use smooth_extras::lang::xt;
use smooth_extras::walls::{self, gallery, sources, words, Pick, Place, Trouble, PAGES};
use smooth_platform::image::{self, Pixels};
use smooth_platform::{util, Post};
use sources::Picture;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[path = "walls/rest.rs"]
pub mod rest;

const PAD: f32 = 18.0;
/// The line with the name, the sections, and the line below the pictures.
const TOP: f32 = 34.0;
const CHIPS: f32 = 34.0;
const SEARCH: Field = Field::Extra(Text::WallSearch);
const LINE: f32 = 42.0;
/// Whoever stops typing for so long has finished, in milliseconds.
const THINKS: u64 = 600;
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
    Rest(rest::Step),
    Section(Daily),
    Star(String),
    Scene(String),
    Favorites,
    Sources,
    Filter(usize),
    Toggle(usize),
    Key(usize),
    Choose(Pick),
    /// A new one every day from the section that is shown, or not any longer.
    EveryDay,
    Again,
    More,
    /// Any of those that are shown.
    Surprise,
}

/// What is known of a section.
#[derive(Default)]
struct Shelf {
    pictures: Vec<Picture>,
    /// Somebody is asking. It turns false when nobody looks at the section any more.
    asking: Option<Arc<AtomicBool>>,
    /// When it was asked last, on which day, and whether there was an answer.
    asked: Option<(Instant, i64, bool)>,
    /// How often more was asked for, and whether that was all.
    pages: i64,
    whole: bool,
    shapes: [i64; 4],
    orientation: Option<Arc<AtomicBool>>,
}
impl Shelf {
    fn old(&self, now: Instant, today: i64) -> bool {
        self.asking.is_none() && self.asked.is_none_or(|(at, day, ok)| ok && (day != today || now.duration_since(at) > FRESH))
    }
}

/// One change at a time. Of what is clicked in the meantime only the last one counts.
#[derive(Default)]
struct Changes {
    scene: Option<smooth_extras::kept::Yours>,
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
    /// Only the final successful pick may change the theme.
    fn completed_scene(&mut self, success: bool) -> Option<smooth_extras::kept::Yours> {
        if self.going.is_some() {
            return None;
        }
        self.scene.take().filter(|_| success)
    }
    /// The one that will be on the desktop in the end.
    fn last(&self) -> Option<&Pick> {
        self.next.as_ref().or(self.going.as_ref())
    }
}

struct Pending {
    scene: smooth_extras::kept::Scene,
    workspace: Option<u8>,
    /// Only automatic choices expire when the trigger stops matching.
    slot: Option<u8>,
}

/// What there is to see. A part of the state.
#[derive(Default)]
pub struct Walls {
    pub(super) rest: rest::Editor,
    pending: Option<Pending>,
    /// The section somebody chose.
    at: Option<Daily>,
    /// What is looked for instead, as `words::plain` leaves it.
    words: String,
    /// Wallpaper Engine is on this computer.
    engine: bool,
    stars: Vec<Picture>,
    favorites: bool,
    manager: bool,
    filters: [usize; 4],
    meta: HashMap<String, ([u32; 2], u8)>,
    failed: u8,
    keys: [bool; 2],
    mask: u8,
    notice: Option<&'static str>,
    shelves: HashMap<Place, Shelf>,
    /// The files with the small pictures.
    pub(super) small: HashMap<Pick, String>,
    /// What is on the desktop.
    now: Option<Pick>,
    changes: Changes,
    trouble: Option<Trouble>,
}
impl Walls {
    /// Windows may already be setting the picture. Discard its associated style
    /// and any queued scene, leaving independent wallpaper clicks alone.
    pub(crate) fn cancel_pending_scene(&mut self) {
        let pending = self.pending.take();
        let favorite = self.changes.scene.take();
        if pending.is_some() || favorite.is_some() {
            self.changes.next = None;
        }
    }
    fn expire_trigger(&mut self, due: Option<u8>) -> bool {
        if self.pending.as_ref().is_some_and(|p| p.slot.is_some() && p.slot != due) {
            self.cancel_pending_scene();
            return true;
        }
        false
    }
    fn pictures(&self, at: &Place) -> &[Picture] {
        self.shelves.get(at).map_or(&[], |s| &s.pictures)
    }
    fn picture(&self, id: &str) -> Option<&Picture> {
        self.shelves.values().flat_map(|s| &s.pictures).chain(&self.stars).find(|p| p.id == id)
    }
}
fn local(en: &'static str, fr: &'static str) -> &'static str {
    if smooth_core::i18n::language_code() == "fr" {
        fr
    } else {
        en
    }
}
fn animated(id: &str) -> bool {
    gallery::remote(id) || id.starts_with("we-")
}
fn selector_navigation(s: &Step) -> bool {
    matches!(s, Step::Section(_) | Step::Favorites | Step::Filter(_) | Step::Again | Step::More)
}
impl Walls {
    fn visible<'a>(&'a self, at: &Place) -> Vec<&'a Picture> {
        let all = if self.favorites { &self.stars[..] } else { self.pictures(at) };
        all.iter()
            .filter(|p| {
                let [kind, shape, res, color] = self.filters;
                let (preview, tone) = self.meta.get(&p.id).copied().unwrap_or_default();
                let [x, y] = if p.size.contains(&0) { preview } else { p.size };
                let [a, b] = p.size;
                let min = [0, 1080, 1440, 2160][res];
                (kind == 0 || animated(&p.id) == (kind == 2))
                    && (shape == 0
                        || x > 0
                            && y > 0
                            && match shape {
                                1 => x > y,
                                2 => y > x,
                                _ => u64::from(x) * 10 >= u64::from(y) * 21,
                            })
                    && (res == 0 || a.min(b) >= min && a.max(b) >= min * 16 / 9)
                    && (color == 0 || tone as usize == color)
                    && (!self.favorites || at.words.is_empty() || words::plain(&format!("{} {} {} {}", p.title, p.by, p.query, sources::bank(&p.id))).contains(&at.words))
            })
            .collect()
    }
}
fn manager(ui: &mut Ui, w: &Walls, mut a: Rect) {
    let h = ((a.h - 50.) / 7.).min(54.);
    for (i, name) in gallery::NAMES.iter().enumerate() {
        let mut line = a.cut_top(h).inset(0., 3.);
        let on = w.mask & (1 << i) != 0;
        let has = i < 5 || w.keys[i - 5];
        let toggle = line.cut_right(68.);
        if has {
            ui.toggle(toggle, 10., 10., on, name, act(Step::Toggle(i)));
        }
        if i >= 5 {
            let label = if has { local("Forget key", "Oublier la clé") } else { local("Paste API key", "Coller la clé API") };
            ui.button(line.cut_right(144.), None, label, Kind::Normal, act(Step::Key(i)));
            line.cut_right(8.);
            ui.button(line.cut_right(112.), None, local("Get a key", "Obtenir la clé"), Kind::Quiet, Act::Url(gallery::bank(i).signup().into()));
        }
        let details = [
            local("Photos and illustrations", "Photos et illustrations"),
            local("Space and astronomy", "Espace et astronomie"),
            local("Recent daily photos", "Photos récentes du jour"),
            local("Open access paintings", "Peintures en accès libre"),
            local("Installed collection", "Collection installée"),
        ];
        let note = if w.failed & (1 << i) != 0 {
            local("Unavailable", "Indisponible")
        } else if i == 6 {
            "Videos by Coverr · Wallpaper Engine"
        } else if i == 5 {
            local("Open in Steam", "Ouvrir dans Steam")
        } else {
            details[i]
        };
        ui.text(name, line.cut_left(158.), 14., 600, ui.c.text);
        ui.text(note, line, 12., 400, ui.c.dim);
    }
    ui.text(
        w.notice.unwrap_or(local("Personal keys are stored in Windows Credential Manager.", "Les clés personnelles sont enregistrées dans le Gestionnaire d’identification Windows.")),
        a,
        12.5,
        400,
        ui.c.dim,
    );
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

fn section(st: &State) -> Daily {
    st.extras.walls.at.unwrap_or(match st.cfg.extras.daily {
        Daily::Off | Daily::Words => Daily::All,
        of => of,
    })
}
/// What is on view: what was found, or a section.
pub fn place(st: &State) -> Place {
    match st.extras.walls.words.as_str() {
        "" => Place::new(section(st), ""),
        w => Place { of: Daily::Words, words: w.into() },
    }
}
/// Where the wallpaper of each day comes from.
fn daily_place(st: &State) -> Place {
    Place::new(st.cfg.extras.daily, &st.cfg.extras.daily_words)
}
pub fn daily_name(cfg: &smooth_core::config::Config) -> String {
    match cfg.extras.daily {
        Daily::Words => format!("“{}”", cfg.extras.daily_words),
        of => name(of).into(),
    }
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
        Daily::All => xt("Everything"),
        Daily::Art => xt("Paintings"),
        Daily::Engine => sources::ENGINE_NAME,
        Daily::Words => "",
    }
}
pub fn title() -> String {
    xt("Wallpapers").into()
}
pub fn key(st: &State) -> (String, String) {
    ("walls".into(), format!("{:?}-{:?}-{}-{:?}", place(st), st.extras.walls.filters, st.extras.walls.favorites, st.extras.walls.rest.mode()))
}
pub fn size(ctx: Ctx) -> (f32, f32) {
    ((WIDE * 3.0 + BETWEEN * 2.0 + PAD * 2.0).min(ctx.w - 40.0), 720.0f32.min(ctx.h - 90.0))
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
/// The same with who has it.
fn whole_about(p: &Picture) -> String {
    [about(p), sources::bank(&p.id).into()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ")
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let w = &st.extras.walls;
    if w.rest.editing() {
        return rest::draw(ui);
    }
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut top = a.cut_top(TOP);
    ui.icon_button(top.cut_right(32.0).center(32.0, 32.0), g::CLOSE, xt("Close"), Act::Close);
    top.cut_right(10.0);
    if !w.manager && !w.favorites && !w.rest.selecting() {
        let daily = xt("A new one every day");
        let at = place(st);
        let on = daily_place(st) == at;
        let switch = top.cut_right(ui.p.measure(daily, 13.0, 400) + 42.0 + 12.0 + 20.0);
        ui.text(daily, rect(switch.x + 10.0, switch.y, switch.w - 64.0, switch.h), 13.0, 400, c.text);
        ui.toggle(switch, 10.0, 10.0, on, daily, act(Step::EveryDay));
    }
    let at = place(st);
    ui.text(xt("Wallpapers"), top, 18.0, 600, c.text);
    a.cut_top(GAP);
    let mut line = a.cut_top(LINE);
    if w.rest.selecting() {
        ui.button(line.cut_left(112.), None, local("Back to editor", "Retour éditeur"), Kind::Normal, act(Step::Rest(rest::Step::Back)));
        line.cut_left(8.);
    } else {
        ui.button(line.cut_left(112.), None, local("Rest & lock", "Veille et verrou"), Kind::Primary, act(Step::Rest(rest::Step::Open)));
        line.cut_left(8.);
    }
    if !w.rest.selecting() {
        ui.button(line.cut_right(92.), None, "Sources", if w.manager { Kind::Primary } else { Kind::Normal }, act(Step::Sources));
        line.cut_right(8.);
    }
    ui.button(line.cut_right(92.), None, local("Favorites", "Favoris"), if w.favorites { Kind::Primary } else { Kind::Normal }, act(Step::Favorites));
    line.cut_right(8.);
    if w.manager {
        ui.text(local("Wallpaper sources", "Banques de fonds d’écran"), line, 15., 600, c.dim);
        a.cut_top(GAP);
        return manager(ui, w, a);
    }
    if !w.rest.selecting() {
        let any = ui.icon_button(line.cut_right(LINE).center(36.0, 36.0), SURPRISE, xt("Surprise me"), act(Step::Surprise));
        any.tip = Some(xt("Surprise me").into());
        line.cut_right(8.0);
    }
    ui.field(line, SEARCH, xt("A place, an animal, a game, a series…"), Some(g::SEARCH), 14.5);
    a.cut_top(GAP);

    let offered = |s: &Daily| match s{
 Daily::All|Daily::Photos=>true,Daily::Space=>w.mask&3!=0,Daily::Bing=>w.mask&4!=0,Daily::Art=>w.mask&8!=0,Daily::Engine=>w.mask&16!=0,_=>w.mask&1!=0
 } && (!sources::PAST.contains(s) || st.cfg.extras.daily == *s) && (*s != Daily::Engine || w.engine);
    let chips: Vec<_> = sources::ALL.into_iter().filter(offered).map(|s| (name(s).to_string(), s == at.of, act(Step::Section(s)))).collect();
    if !w.favorites {
        ui.segments(a.cut_top(CHIPS), &chips);
        a.cut_top(8.);
    }
    let mut bar = a.cut_top(31.);
    let width = (bar.w - 24.) / 4.;
    let labels = [
        [local("All types", "Tous les types"), local("Still", "Images fixes"), local("Animated", "Animés")][w.filters[0]],
        [local("Orientation", "Orientation"), local("Landscape", "Paysage"), local("Portrait", "Portrait"), "21:9 +"][w.filters[1]],
        [local("Resolution", "Résolution"), "1080p +", "1440p +", "4K +"][w.filters[2]],
        [local("Palette", "Palette"), local("Warm", "Chaud"), local("Green", "Vert"), local("Blue", "Bleu"), local("Neutral", "Neutre")][w.filters[3]],
    ];
    for (i, label) in labels.iter().enumerate() {
        ui.button(bar.cut_left(width), None, label, if w.filters[i] > 0 { Kind::Primary } else { Kind::Normal }, act(Step::Filter(i)));
        bar.cut_left(8.);
    }
    a.cut_top(GAP);
    foot(ui, w, &at, a.cut_bottom(FOOT));
    a.cut_bottom(GAP);
    let shelf = w.shelves.get(&at);
    if !w.favorites && w.mask == 0 {
        ui.empty(a, g::GLOBE, local("No active sources", "Aucune source active"), local("Choose a bank in Sources", "Active une banque dans Sources"));
    } else if !cells(w, &at).is_empty() {
        let (_, row, rows) = grid(a.w, cells(w, &at).len());
        ui.out.body = Some((a, rows as f32 * row - BETWEEN));
    } else if !w.favorites && shelf.is_none_or(|s| s.asking.is_some() || s.asked.is_none()) && w.trouble.is_none() {
        ui.empty(a, g::PICTURE, xt("Looking for pictures…"), "");
    } else {
        match w.trouble {
            Some(t) => ui.empty(a, g::GLOBE, t.say(), ""),
            None => ui.empty(a, g::SEARCH, xt("Nothing found"), ""),
        }
    }
}
/// Any of them.
const SURPRISE: char = '\u{E8B1}';
/// Below the pictures: what went wrong, or what is on the desktop.
fn foot(ui: &mut Ui, w: &Walls, at: &Place, mut a: Rect) {
    let c = ui.c;
    if w.rest.selecting() {
        return ui.text(
            w.rest.selector_notice().unwrap_or(local("Still image or animated item's still thumbnail · desktop unchanged", "Image fixe ou vignette fixe d’un élément animé · bureau inchangé")),
            a,
            12.5,
            400,
            c.dim,
        );
    }
    if w.favorites && w.trouble.is_none() && w.notice.is_none() {
        return ui.text(&format!("{} · {}", local("Favorites", "Favoris"), w.visible(at).len()), a, 12.5, 400, c.dim);
    }
    if let Some(t) = w.notice {
        return ui.text(t, a, 12.5, 400, c.dim);
    }
    if w.failed != 0 {
        return ui.text(local("Some sources could not be reached. Check Sources.", "Certaines banques sont indisponibles. Voir Sources."), a, 12.5, 400, c.dim);
    }
    if let Some(t) = w.trouble {
        let again = xt("Try again");
        let wide = ui.p.measure(again, 13.0, 600) + 32.0;
        ui.button(a.cut_right(wide), None, again, Kind::Normal, act(Step::Again));
        a.cut_right(12.0);
        // Where there are no pictures it is said in their place.
        if !w.pictures(at).is_empty() {
            ui.text(t.say(), a, 12.5, 400, c.text);
        }
        return;
    }
    let Some(p) = w.now.as_ref().and_then(|p| if let Pick::Picture(id) = p { w.picture(id) } else { None }) else {
        if matches!(at.of, Daily::All | Daily::Words) {
            let names = gallery::NAMES.iter().enumerate().filter(|(i, _)| w.mask & (1 << i) != 0 && (*i != 4 || w.engine)).map(|(_, n)| *n).collect::<Vec<_>>().join("  ·  ");
            return ui.text(&names, a, 12.5, 400, c.dim);
        }
        let from = if at.of == Daily::Engine { sources::ENGINE_NAME } else { sources::service(at.of) };
        return ui.text(&xt("From {}. Your own wallpaper is kept.").replace("{}", from), a, 12.5, 400, c.dim);
    };
    if !p.page.is_empty() {
        ui.icon_button(a.cut_right(FOOT), g::GLOBE, xt("Its page on the internet"), Act::Url(p.page.clone()));
        a.cut_right(10.0);
    }
    ui.text(&whole_about(p), a, 12.5, 400, c.dim);
}

/// How many are next to each other, how high a row is with the space below it, and how many rows there are.
fn grid(w: f32, n: usize) -> (usize, f32, usize) {
    let across = ((w + BETWEEN) / (WIDE + BETWEEN)).round().max(1.0) as usize;
    let one = (w - BETWEEN * (across - 1) as f32) / across as f32;
    (across, (one * 9.0 / 16.0).round() + BETWEEN, n.div_ceil(across))
}
/// What is in the list.
enum Cell<'a> {
    Yours,
    One(&'a Picture),
    More,
}
fn cells<'a>(w: &'a Walls, at: &Place) -> Vec<Cell<'a>> {
    let all = w.visible(at);
    let more = !w.favorites && !matches!(at.of, Daily::Bing | Daily::Engine) && w.shelves.get(at).is_some_and(|s| !s.whole && s.pages < PAGES);
    let own = (!w.favorites && !all.is_empty() && at.of != Daily::Words).then_some(Cell::Yours);
    own.into_iter().chain(all.iter().copied().map(Cell::One)).chain((more && !w.pictures(at).is_empty()).then_some(Cell::More)).collect()
}
pub fn body(ui: &mut Ui) {
    if ui.st.extras.walls.rest.editing() {
        return rest::body(ui);
    }
    let st = ui.st;
    let w = &st.extras.walls;
    let at = place(st);
    let all = cells(w, &at);
    let a = ui.p.area();
    let (across, row, _) = grid(a.w, all.len());
    let one = (a.w - BETWEEN * (across - 1) as f32) / across as f32;
    for (i, cell) in all.iter().enumerate() {
        let r = rect((i % across) as f32 * (one + BETWEEN), (i / across) as f32 * row, one, row - BETWEEN);
        match cell {
            Cell::Yours => card(ui, w, &Pick::Yours, xt("Your own"), i, r),
            Cell::One(p) => card(ui, w, &Pick::Picture(p.id.clone()), &whole_about(p), i, r),
            Cell::More => more(ui, w.shelves.get(&at).is_some_and(|s| s.asking.is_some()), r),
        }
    }
}
fn more(ui: &mut Ui, asking: bool, r: Rect) {
    let c = ui.c;
    ui.plate(r, ROUND, c.card);
    let label = if asking { xt("Looking for pictures…") } else { xt("More pictures") };
    ui.p.icon(if asking { g::PICTURE } else { g::ADD }, rect(r.x, r.cy() - 26.0, r.w, 24.0), 18.0, c.dim);
    ui.center(label, rect(r.x + 8.0, r.cy() + 4.0, r.w - 16.0, 20.0), 13.0, 600, c.text);
    if !asking {
        ui.spot(r, label, ROUND, act(Step::More));
    }
}
fn card(ui: &mut Ui, w: &Walls, pick: &Pick, about: &str, i: usize, r: Rect) {
    let c = ui.c;
    let (on, coming) = (!w.rest.selecting() && w.changes.last().or(w.now.as_ref()) == Some(pick), !w.rest.selecting() && w.changes.last() == Some(pick));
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
        // Those move, and another program shows them.
        if matches!(pick, Pick::Picture(id) if animated(id)) {
            ui.p.circle(r.x + 20.0, r.bottom() - 20.0, 11.0, Color::BLACK.alpha(0.55));
            ui.p.icon(g::PLAY, rect(r.x + 10.0, r.bottom() - 30.0, 20.0, 20.0), 9.5, Color::WHITE);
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
    if let Pick::Picture(id) = pick {
        if w.rest.selecting() {
            return;
        }
        let favorite = w.stars.iter().any(|p| p.id == *id);
        let heart = rect(r.x + 6., r.y + 6., 30., 30.);
        ui.p.circle(heart.cx(), heart.cy(), 15., Color::BLACK.alpha(0.55));
        ui.p.icon(if favorite { '\u{EB52}' } else { '\u{EB51}' }, heart, 15., Color::WHITE);
        let title = if favorite { local("Remove from favorites", "Retirer des favoris") } else { local("Add to favorites", "Ajouter aux favoris") };
        ui.spot(heart, title, 15., act(Step::Star(id.clone()))).tip = Some(title.into());
        if w.favorites && favorite && !id.starts_with("sw-") {
            let saved = ui.st.extras.kept.scenes.contains_key(id);
            let button = rect(heart.right() + 4., heart.y, 30., 30.);
            ui.p.circle(button.cx(), button.cy(), 15., if saved { c.accent } else { Color::BLACK.alpha(0.65) });
            ui.p.icon(g::BRUSH, button, 14., if saved { c.on_accent } else { Color::WHITE });
            let title = if saved { local("Unlink theme", "Dissocier le thème") } else { local("Save current theme with this wallpaper", "Associer le thème actuel à ce fond") };
            ui.spot(button, title, 15., act(Step::Scene(id.clone()))).tip = Some(title.into());
        }
        if gallery::remote(id) {
            let label = if id.starts_with("sw-") { "Steam ↗" } else { "Videos by Coverr" };
            let badge = rect(r.x + 36., r.bottom() - 32., 126., 24.);
            ui.p.fill(badge, 10., Color::BLACK.alpha(0.65));
            ui.center(label, badge, 12., 600, Color::WHITE);
        }
    }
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
    pub(super) fn queue_scene(&mut self, p: Pick, s: smooth_extras::kept::Scene, slot: Option<u8>, workspace: Option<u8>) {
        self.st.extras.scenes.notice = super::workspace::local("Loading wallpaper…", "Chargement du fond…");
        let w = &mut self.st.extras.walls;
        w.pending = Some(Pending { scene: s, slot, workspace });
        w.changes.scene = None;
        w.trouble = None;
        if let Some(p) = w.changes.click(p) {
            walls::choose(self.post_walls(), p);
        }
    }
    pub(super) fn post_walls(&self) -> Post<walls::News> {
        self.link.post(|n| Msg::Extra(News::Walls(n)))
    }
    /// After every painting.
    pub fn mind_walls(&mut self) {
        self.extras.walls.began.get_or_insert_with(Instant::now);
        let open = self.panel() == Some(&PANEL);
        let was = std::mem::replace(&mut self.extras.walls.open, open);
        if open && !was {
            let w = &mut self.st.extras.walls;
            w.mask = gallery::settings().mask;
            w.stars = gallery::stars();
            w.keys = [5, 6].map(gallery::has_key);
            // The search is where it was left, or what every day is about.
            if self.st.cfg.extras.daily == Daily::Words && self.st.extras.walls.at.is_none() && self.st.draft(SEARCH).is_empty() {
                let words = self.st.cfg.extras.daily_words.clone();
                self.st.drafts.insert(SEARCH, TextBox::new(&words));
            }
            self.st.extras.walls.words = words::plain(self.st.draft(SEARCH));
            self.set_field(Some(SEARCH));
        }
        let at = place(&self.st);
        let w = &mut self.st.extras.walls;
        for (p, shelf) in &mut w.shelves {
            if !open || *p != at {
                if let Some(job) = shelf.orientation.take() {
                    job.store(false, Relaxed);
                    shelf.shapes = [0; 4];
                }
            }
            if let Some(asking) = &shelf.asking {
                asking.store(open && *p == at, Relaxed);
            }
        }
        // Of what was looked for only the last is kept.
        w.shelves.retain(|p, _| p.of != Daily::Words || *p == at);
        if open {
            if !was {
                self.cancel(Tick::Extra(Beat::Walls));
                // What did not work before may work now.
                let w = &mut self.st.extras.walls;
                w.trouble = None;
                w.shelves.values_mut().filter(|s| s.asked.is_some_and(|a| !a.2)).for_each(|s| s.asked = None);
            }
            if self.st.extras.walls.favorites {
                if !was {
                    gallery::favorites(self.post_walls(), self.st.extras.walls.stars.clone());
                }
            } else if !self.st.extras.walls.manager {
                self.ask_place(at);
            }
        } else if was {
            // By then it has faded away.
            self.later(Tick::Extra(Beat::Walls), 300);
        }
        self.mind_daily();
    }
    fn ask_place(&mut self, at: Place) {
        let post = self.post_walls();
        let shelf = self.st.extras.walls.shelves.entry(at.clone()).or_default();
        let shape = self.st.extras.walls.filters[1];
        if shape > 0
            && self.st.extras.walls.mask & 1 != 0
            && !matches!(at.of, Daily::Art | Daily::Engine | Daily::Bing | Daily::Photos)
            && shelf.asking.is_none()
            && shelf.asked.is_some()
            && shelf.shapes[shape] <= shelf.pages
        {
            let job = Arc::new(AtomicBool::new(true));
            shelf.orientation = Some(job.clone());
            shelf.shapes[shape] = shelf.pages + 1;
            walls::oriented(post.clone(), at.clone(), shape, shelf.pages + 1, job);
        }
        if shelf.old(Instant::now(), walls::today()) {
            shelf.shapes = [0; 4];
            let asking = Arc::new(AtomicBool::new(true));
            shelf.asking = Some(asking.clone());
            (shelf.pages, shelf.whole) = (0, false);
            walls::look(post, at, asking);
        }
    }
    /// Something else is in the field. It is looked for when nobody types for a moment.
    pub fn walls_typed(&mut self) {
        if words::plain(self.st.draft(SEARCH)).is_empty() {
            self.seek_walls();
        } else {
            self.later(Tick::Extra(Beat::Seek), THINKS);
        }
    }
    pub fn seek_walls(&mut self) {
        self.cancel(Tick::Extra(Beat::Seek));
        let words = words::plain(self.st.draft(SEARCH));
        let w = &mut self.st.extras.walls;
        if w.words != words {
            w.failed = 0;
            (w.words, w.trouble) = (words, None);
            self.dirty |= topic::VIEW;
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
            walls::daily(self.post_walls(), daily_place(&self.st));
        }
    }

    pub fn walls_step(&mut self, s: Step) {
        if let Step::Rest(step) = s {
            self.rest_step(step);
            self.dirty |= topic::VIEW;
            return;
        }
        if self.st.extras.walls.rest.selecting() {
            if let Step::Choose(pick) = s {
                self.rest_select(pick);
                self.dirty |= topic::VIEW;
                return;
            }
            if !selector_navigation(&s) {
                return;
            }
        }
        let at = place(&self.st);
        let w = &mut self.st.extras.walls;
        match s {
            Step::Rest(_) => unreachable!("handled above"),
            Step::Filter(i) => {
                w.filters[i] = (w.filters[i] + 1) % [3, 4, 4, 5][i];
            }
            Step::Scene(id) => {
                if !w.stars.iter().any(|p| p.id == id) || id.starts_with("sw-") {
                    return;
                }
                let scenes = &mut self.st.extras.kept.scenes;
                w.notice = Some(if scenes.remove(&id).is_some() {
                    local("Theme unlinked", "Thème dissocié")
                } else {
                    scenes.insert(id, smooth_extras::kept::Yours::of(&self.st.cfg));
                    local("Theme saved with wallpaper", "Thème associé au fond")
                });
                self.keep_extras();
            }
            Step::Star(id) => {
                let mut stars = w.stars.clone();
                if let Some(i) = stars.iter().position(|p| p.id == id) {
                    stars.remove(i);
                } else if let Some(p) = w.picture(&id) {
                    let mut p = p.clone();
                    if p.query.is_empty() {
                        p.query = at.words.clone()
                    }
                    stars.insert(0, p);
                }
                if gallery::save(&stars) {
                    w.stars = stars;
                    w.notice = None;
                    if !w.stars.iter().any(|p| p.id == id) && self.st.extras.kept.scenes.remove(&id).is_some() {
                        self.keep_extras();
                    }
                } else {
                    w.notice = Some(local("Cannot save favorites", "Enregistrement des favoris impossible"))
                }
            }
            Step::Favorites => {
                w.manager = false;
                w.favorites = !w.favorites;
                w.notice = None;
                if w.favorites {
                    let v = w.stars.clone();
                    gallery::favorites(self.post_walls(), v);
                }
            }
            Step::Sources => {
                w.manager = !w.manager;
                w.notice = None;
            }
            Step::Toggle(i) | Step::Key(i) => {
                let mut on = w.mask & (1 << i) == 0;
                let mut ok = true;
                if matches!(s, Step::Key(_)) {
                    on = !w.keys[i - 5];
                    ok = if on { smooth_platform::clipboard::read_text(0).is_some_and(|key| gallery::store(i, &key)) } else { gallery::forget(i) };
                    w.keys[i - 5] = gallery::has_key(i);
                }
                if ok && gallery::set(i, on) {
                    w.mask = gallery::settings().mask;
                    w.engine = false;
                    w.failed = 0;
                    w.notice = None;
                    w.trouble = None;
                    for shelf in w.shelves.values() {
                        if let Some(a) = &shelf.asking {
                            a.store(false, Relaxed);
                        }
                    }
                    w.shelves.clear();
                    w.at = Some(Daily::All);
                } else {
                    w.notice = Some(local("Check the API key or Windows settings.", "Vérifie la clé API ou les paramètres Windows."))
                }
            }
            Step::Section(s) => {
                (w.at, w.trouble, w.words) = (Some(s), None, String::new());
                self.cancel(Tick::Extra(Beat::Seek));
                self.st.drafts.insert(SEARCH, TextBox::default());
                self.dirty |= topic::EDIT;
            }
            Step::EveryDay => {
                let off = daily_place(&self.st) == at;
                if at.of != Daily::Words {
                    // It stays with the section on view.
                    self.st.extras.walls.at = Some(at.of);
                }
                self.set(move |c| {
                    c.extras.daily = if off { Daily::Off } else { at.of };
                    c.extras.daily_words = if off { String::new() } else { at.words.clone() };
                });
            }
            Step::Again => {
                w.trouble = None;
                if let Some(s) = w.shelves.get_mut(&at).filter(|s| s.asked.is_some_and(|a| !a.2)) {
                    s.asked = None;
                }
            }
            Step::More => {
                w.trouble = None;
                let Some(s) = w.shelves.get_mut(&at).filter(|s| s.asking.is_none() && s.pages < PAGES) else { return };
                let asking = Arc::new(AtomicBool::new(true));
                (s.asking, s.pages) = (Some(asking.clone()), s.pages + 1);
                let page = s.pages;
                walls::more(self.post_walls(), at, page, asking);
            }
            Step::Surprise => {
                let there: Vec<&Picture> = w.visible(&at).into_iter().filter(|p| !p.id.starts_with("sw-") && w.now != Some(Pick::Picture(p.id.clone()))).collect();
                let any = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.subsec_nanos() as usize / 100);
                if let Some(p) = there.get(any % there.len().max(1)) {
                    let pick = Pick::Picture(p.id.clone());
                    return self.walls_step(Step::Choose(pick));
                }
            }
            Step::Choose(p) => {
                if let Pick::Picture(id) = &p {
                    if let Some(url) = gallery::workshop(id) {
                        util::open(&url);
                        return;
                    }
                    if id.starts_with("cv-") && !w.engine {
                        if w.picture(id).is_some() {
                            if let Some(slug) = id.strip_prefix("cv-").filter(|slug| gallery::bank(6).valid(slug)) {
                                util::open(&gallery::bank(6).page(slug));
                            }
                        }
                        return;
                    }
                }
                w.trouble = None;
                w.notice = None;
                w.pending = None;
                w.changes.scene = match &p {
                    Pick::Picture(id) if w.favorites => self.st.extras.kept.scenes.get(id).cloned(),
                    _ => None,
                };
                if let Some(p) = w.changes.click(p) {
                    walls::choose(self.post_walls(), p);
                }
            }
        }
        self.dirty |= topic::VIEW;
    }
    pub fn walls_told(&mut self, n: walls::News) {
        if matches!(n, walls::News::Changed(_)) {
            let due = super::scenes::scheduled(&self.st);
            if self.st.extras.walls.expire_trigger(due) {
                self.st.extras.scenes.notice = "";
            }
        }
        let at = place(&self.st);
        let w = &mut self.st.extras.walls;
        match n {
            // What nobody looks for any more has no shelf.
            walls::News::FailedBank(i) => w.failed |= 1 << i,
            walls::News::Metadata(id, size, tone) => {
                w.meta.insert(id, (size, tone));
            }
            walls::News::Pictures(p, v) => _ = w.shelves.get_mut(&p).map(|s| s.pictures = v),
            walls::News::Oriented(p, v) => {
                if let Some(s) = w.shelves.get_mut(&p) {
                    for pic in v {
                        if !s.pictures.iter().any(|a| a.id == pic.id) {
                            s.pictures.push(pic)
                        }
                    }
                }
            }
            walls::News::More(p, v) => {
                if let Some(s) = w.shelves.get_mut(&p) {
                    s.whole = v.is_empty();
                    for pic in v {
                        if !s.pictures.iter().any(|a| a.id == pic.id) {
                            s.pictures.push(pic)
                        }
                    }
                }
            }
            walls::News::Engine => w.engine = true,
            walls::News::Now(p) => w.now = Some(p),
            walls::News::Small(p, file) => {
                // The same name can stand for another picture now.
                self.st.icons.borrow_mut().remove(&format!("{PICTURES}{file}"));
                w.small.insert(p, file);
            }
            walls::News::Looked(p, done) => {
                let Some(shelf) = w.shelves.get_mut(&p) else { return };
                // Where somebody turned away in the middle of it, there is still something to do.
                let whole = shelf.asking.take().is_none_or(|a| a.load(Relaxed));
                shelf.asked = whole.then(|| (Instant::now(), walls::today(), done.is_ok()));
                if p == at && whole {
                    w.trouble = done.err();
                }
            }
            walls::News::Changed(done) => {
                w.trouble = done.err();
                if let Some(p) = w.changes.done() {
                    walls::choose(self.post_walls(), p);
                } else if let Some(Pending { scene, workspace, .. }) = w.pending.take() {
                    if w.trouble.is_none() {
                        self.commit_scene(scene, workspace);
                    } else {
                        self.st.extras.scenes.notice = super::workspace::local("Wallpaper unavailable · style unchanged", "Fond indisponible · style inchangé");
                    }
                } else if let Some(scene) = w.changes.completed_scene(w.trouble.is_none()) {
                    self.st.extras.kept.match_before = None;
                    self.keep_extras();
                    self.keep_yours();
                    self.set(|c| scene.put(c));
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
    if matches!(what.split_once('-').map_or(what, |(name, _)| name), "rest" | "lock") {
        st.extras.walls.mask = 31;
        rest::pose(st, what);
        return;
    }
    // `walls=?forest`: as if that was looked for.
    let words = what.strip_prefix('?').unwrap_or("");
    let of = sources::ALL.into_iter().find(|s| sources::name(*s) == what).unwrap_or(Daily::All);
    let at = if words.is_empty() { Place::new(of, "") } else { Place::new(Daily::Words, words) };
    st.drafts.insert(SEARCH, TextBox::new(words));
    let files = smooth_platform::wallpaper::choices(12);
    let w = &mut st.extras.walls;
    w.mask = 31;
    w.manager = what == "sources";
    w.favorites = what == "favorites";
    (w.at, w.words, w.engine) = (Some(of), at.words.clone(), true);
    let pictures: Vec<Picture> = (0..files.len().max(6))
        .map(|i| Picture {
            id: format!("{}-{i}", if i == 3 { "we" } else { "ps" }),
            title: "Un lac au matin, quelque part".into(),
            by: "Quelqu'un".into(),
            page: "https://unsplash.com/".into(),
            ..Default::default()
        })
        .collect();
    for (p, f) in pictures.iter().zip(&files) {
        w.small.insert(Pick::Picture(p.id.clone()), f.clone());
    }
    if let Some(f) = files.last() {
        w.small.insert(Pick::Yours, f.clone());
    }
    w.stars = pictures.iter().take(4).cloned().collect();
    w.now = Some(Pick::Picture("ps-1".into()));
    w.shelves.insert(at, Shelf { pictures, ..Default::default() });
    if what == "off" {
        (w.shelves, w.trouble, w.now) = (HashMap::new(), Some(Trouble::Offline), Some(Pick::Yours));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::{screen, state, Easel};

    #[test]
    fn filtered_favorites_keep_their_source_and_size() {
        let mut w = Walls { favorites: true, ..Default::default() };
        let mut p = Picture { id: "sw-123".into(), size: [3840, 2160], title: "Lac".into(), ..Default::default() };
        w.meta.insert(p.id.clone(), ([32, 18], 3));
        w.stars.push(p.clone());
        p.id = "wh-x-jpg".into();
        w.stars.push(p);
        let at = Place::new(Daily::Words, "lac");
        w.filters = [2, 1, 3, 3];
        assert_eq!(w.visible(&at).len(), 1);
        w.filters[1] = 2;
        assert!(w.visible(&at).is_empty());
        assert_eq!(gallery::workshop("sw-123").unwrap(), "https://steamcommunity.com/sharedfiles/filedetails/?id=123");
        assert!(gallery::workshop("sw-12&x").is_none());
    }
    #[test]
    fn late_wallpaper_results_respect_privacy_manual_choices_and_expired_triggers() {
        let mut w = Walls::default();
        w.changes.click(Pick::Picture("loading".into()));
        w.changes.click(Pick::Picture("queued".into()));
        w.pending = Some(Pending { scene: Default::default(), slot: Some(1), workspace: None });
        w.expire_trigger(Some(1));
        assert!(w.pending.is_some());
        w.expire_trigger(None);
        assert!(w.pending.is_none() && w.changes.done().is_none());
        w.changes.click(Pick::Picture("manual".into()));
        w.pending = Some(Pending { scene: Default::default(), slot: None, workspace: Some(2) });
        w.expire_trigger(None);
        assert!(w.pending.is_some());
        w.cancel_pending_scene();
        assert!(w.pending.is_none() && w.changes.done().is_none());
        w.changes.scene = Some(Default::default());
        w.cancel_pending_scene();
        assert!(w.changes.completed_scene(true).is_none());
        w.changes.click(Pick::Picture("independent".into()));
        w.changes.click(Pick::Yours);
        w.cancel_pending_scene();
        assert_eq!(w.changes.done(), Some(Pick::Yours));
    }
    #[test]
    fn failed_and_superseded_wallpapers_do_not_apply_scenes() {
        let mut c = Changes::default();
        c.click(Pick::Picture("first".into()));
        c.click(Pick::Picture("last".into()));
        c.scene = Some(Default::default());
        assert!(c.done().is_some());
        assert!(c.completed_scene(true).is_none());
        assert!(c.done().is_none());
        assert!(c.completed_scene(false).is_none());
        assert!(c.scene.is_none());
        c.scene = Some(Default::default());
        assert!(c.completed_scene(true).is_some());
        assert!(c.completed_scene(true).is_none());
    }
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
        let n = st.extras.walls.pictures(&Place::new(Daily::Nature, "")).len();
        let out = easel.draw(&st, ctx, size(ctx), draw);
        let (area, high) = out.body.unwrap();
        assert!(out.spots.iter().any(|s| matches!(&s.act, Act::Extra(Do::Walls(Step::EveryDay))) && s.role == Role::Toggle(false)));
        assert_eq!(out.spots.iter().filter(|s| matches!(&s.act, Act::Extra(Do::Walls(Step::Section(_))))).count(), sources::ALL.len() - sources::PAST.len());
        let out = easel.draw(&st, ctx, (area.w, high), body);
        // With the user's own before them, and more after them.
        assert_eq!(out.spots.len(), 2 * n + 2);
        assert!(out.spots.iter().all(|s| s.r.right() <= area.w + 0.5 && s.r.bottom() <= high + 0.5));
        let on: Vec<usize> = out.spots.iter().enumerate().filter(|(_, s)| s.role == Role::Radio(true)).map(|(i, _)| i).collect();
        assert_eq!(on, [3]);
        // What was found is without the user's own.
        show(&mut st, "?forest");
        assert_eq!(place(&st), Place { of: Daily::Words, words: "forest".into() });
        let out = easel.draw(&st, ctx, (area.w, high), body);
        assert_eq!(out.spots.len(), 2 * n + 1);
        assert!(matches!(&out.spots[2 * n].act, Act::Extra(Do::Walls(Step::More))));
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
    #[test]
    fn selector_cannot_trigger_desktop_or_external_actions() {
        for s in [Step::EveryDay, Step::Surprise, Step::Scene("ps-1".into()), Step::Sources, Step::Toggle(0), Step::Key(5), Step::Star("ps-1".into())] {
            assert!(!selector_navigation(&s));
        }
        assert!(selector_navigation(&Step::Favorites));
        assert!(selector_navigation(&Step::Section(Daily::All)));
    }
}
