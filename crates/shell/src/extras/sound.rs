//! Audio extras: Soundboard for the microphone (dual output to virtual cable + selectable local monitor),
//! online Soundboard libraries (Voicemod Tuna with thumbnails + MyInstants FR/Classics),
//! compact bar quick-access flyout with favourites, per-application output routing, live VU-meters,
//! window-preview audio controls, and headphone private listening.
use super::{Bar as ExtraBar, Beat, Do, Extra, News, Text};
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::state::{Act, Field, IconRef, Slide, State, What};
use crate::ui::{g, Ctx, Kind, Role, Ui};
use crate::views::topic;
use smooth_core::color::{rgb, Color};
use smooth_core::config::Wheel;
use smooth_core::edit::TextBox;
use smooth_core::i18n::{percent, tr};
use smooth_core::{rect, Rect};
use smooth_extras::lang::xt;
use smooth_extras::sound::online::{self, Category, OnlineSound, Source};
use smooth_extras::sound::{
    self,
    board::Player,
    browsers,
    hotkeys::{self, Hotkeys},
    is_virtual_cable, meters, per_window, policy, Pad,
};
use smooth_platform::audio::{self, Device, Session};
use smooth_platform::image::Pixels;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

const PAD: f32 = 18.0;
const GAP: f32 = 12.0;
const LINE: f32 = 34.0;
const ACROSS: usize = 3;
const TILE_H: f32 = 64.0;
const BETWEEN: f32 = 8.0;
const ROUTE_ROW: f32 = 94.0;
const BAR_PAD: f32 = 14.0;
const BAR_W: f32 = 368.0;
const BAR_TILE_H: f32 = 48.0;
const STAR_OFF: char = '\u{E734}';
const STAR_ON: char = '\u{E735}';
/// Height added at the bottom of a window-preview popup when the app has audio.
pub const PREVIEW_H: f32 = 38.0;
const PANEL: What = What::Extra(Extra::Sound);
/// The same in every language.
pub const KEYS: &str = "Ctrl + Alt + F1 – F9  ·  F10 = ■";
const NAME_FIELD: Field = Field::Extra(Text::SoundName);
const SEARCH_FIELD: Field = Field::Extra(Text::SoundSearch);
/// Icon cache prefix for Soundboard cover thumbnails (local files or allowlisted HTTPS URLs).
pub const PICTURES: &str = "sndcover:";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Board,
    Online,
    Routing,
}

#[derive(Clone, Debug)]
pub enum Step {
    Tab(Tab),
    /// Open panel directly on the Routing tab.
    OpenRouting,
    /// Open the full Soundboard window (optionally directly on a tab).
    OpenFull(Tab),
    Guide(bool),
    AddClips,
    Play(usize),
    ToggleFav(usize),
    FavOnly(bool),
    Remove(usize),
    /// Give a sound another name, or take over the one that was typed.
    Rename(usize),
    StopAll,
    /// Shows the extension for browsers, and how to add it.
    Extension,
    /// Cycle the Soundboard microphone output device.
    CycleDevice,
    /// Cycle the local monitor / preview output device (`""` = Windows default).
    CycleMonitorDevice,
    /// Route `exe` to `device_id` (`""` = Windows default).
    Route(String, String),
    /// Online library controls.
    Source(Source),
    Category(Category),
    Search,
    /// Preview an online sound on the monitor device only (never routed to the virtual mic).
    PreviewOnline(usize),
    /// Download an online sound into the local Soundboard pads.
    DownloadOnline(usize),
}

#[derive(Clone, Debug)]
pub enum Event {
    Clips(Vec<String>),
    /// A key for a sound was pressed; `None` stops them.
    Key(Option<usize>),
    PlayDone(Option<String>),
    Meters(HashMap<String, f32>, HashMap<String, String>),
    Routed(HashMap<String, String>),
    Searched(Result<Vec<OnlineSound>, String>),
    PreviewReady(Result<PathBuf, String>),
    Downloaded(Result<Pad, String>),
    /// What the wheel did to the tabs of a browser.
    Turned((per_window::Turn, per_window::Rest)),
    /// The extension of a browser is there.
    Linked(()),
}

#[derive(Default)]
pub struct Sound {
    guide: Option<bool>,
    pub tab: Tab,
    pub fav_only: bool,
    /// The sound that gets another name.
    renaming: Option<usize>,
    pub peaks: HashMap<String, f32>,
    pub routes: HashMap<String, String>,
    pub playing: bool,
    /// The extension of a browser is there.
    pub linked: bool,
    pub error: Option<String>,
    pub source: Source,
    pub category: Category,
    pub results: Vec<OnlineSound>,
    pub loading: bool,
    pub fetched_once: bool,
    pub busy_url: Option<String>,
}

#[derive(Default)]
pub struct Own {
    player: Player,
    keys: Option<Hotkeys>,
    /// Last active output device (id, was_headphones) for private listening.
    last_dev: Option<(String, bool)>,
    /// Headphone ID that disconnected and triggered auto-mute.
    muted_for: Option<String>,
    /// Whether meters/routes polling is running.
    polling: bool,
    /// Asks for the sound of one window of a browser.
    tabs: Option<std::sync::mpsc::Sender<per_window::Turn>>,
    links: browsers::Links,
    /// The browsers know of the extension.
    told: bool,
}

fn act(s: Step) -> Act {
    Act::Extra(Do::Sound(s))
}
pub fn label() -> &'static str {
    xt("Soundboard")
}
pub fn title() -> String {
    xt("Audio & Soundboard").into()
}
pub fn key(st: &State) -> (String, String) {
    let s = &st.extras.sound;
    ("sound".into(), format!("{:?}:{}:{:?}:{:?}", s.tab, s.fav_only, s.source, s.category))
}
pub fn key_bar(st: &State) -> (String, String) {
    ("soundbar".into(), st.extras.sound.fav_only.to_string())
}
pub fn size(ctx: Ctx) -> (f32, f32) {
    (680.0f32.min(ctx.w - 40.0), (ctx.h - 90.0).clamp(390.0, 560.0).min(ctx.h - 24.0))
}
pub fn size_bar(st: &State, ctx: Ctx) -> (f32, f32) {
    let n = visible_pads(st, st.extras.sound.fav_only).len();
    let rows = n.div_ceil(2).clamp(1, 5);
    let body = if n == 0 { 110.0 } else { rows as f32 * (BAR_TILE_H + BETWEEN) - BETWEEN };
    let h = (BAR_PAD * 2.0 + 32.0 + 10.0 + body + 10.0 + 28.0).min(ctx.h - 90.0);
    (BAR_W.min(ctx.w - 24.0), h)
}
/// Load a Soundboard cover thumbnail on the icon worker thread.
pub fn picture(src: &str) -> Option<Pixels> {
    online::cover_pixels(src)
}
/// For `render`: `sound`, `sound-online`, or `routing`.
pub fn show(st: &mut State, view: &str) {
    let s = &mut st.extras.sound;
    s.guide = match view {
        "sound-guide" => Some(false),
        "mic-guide" => Some(true),
        _ => None,
    };
    s.tab = match view {
        "routing" => Tab::Routing,
        "sound-online" => Tab::Online,
        _ => Tab::Board,
    };
    if s.tab == Tab::Board {
        show_bar(st);
        st.cfg.extras.board_keys = true;
        return;
    }
    if s.tab == Tab::Online && s.results.is_empty() {
        s.fetched_once = true;
        s.results = vec![
            OnlineSound { title: "Bruh Sound Effect".into(), mp3_url: "https://cdn.voicemod.net/1.mp3".into(), color: "#e5533d".into(), image_url: None, source: Source::Tuna },
            OnlineSound { title: "Vine Boom".into(), mp3_url: "https://cdn.voicemod.net/2.mp3".into(), color: "#3b82f6".into(), image_url: None, source: Source::Tuna },
            OnlineSound { title: "Ah ! (Brogniart)".into(), mp3_url: "https://cdn.voicemod.net/3.mp3".into(), color: "#10b981".into(), image_url: None, source: Source::Tuna },
            OnlineSound { title: "MLG Airhorn".into(), mp3_url: "https://cdn.voicemod.net/4.mp3".into(), color: "#f59e0b".into(), image_url: None, source: Source::Tuna },
            OnlineSound { title: "Sad Violin".into(), mp3_url: "https://cdn.voicemod.net/5.mp3".into(), color: "#a855f7".into(), image_url: None, source: Source::Tuna },
            OnlineSound { title: "Nani?!".into(), mp3_url: "https://cdn.voicemod.net/6.mp3".into(), color: "#ec4899".into(), image_url: None, source: Source::Tuna },
        ];
    }
}
/// For `render`: `soundbar` (compact bar flyout).
pub fn show_bar(st: &mut State) {
    if st.extras.kept.pads.is_empty() {
        st.extras.kept.pads = vec![
            Pad { name: "Vine Boom".into(), path: "vine.mp3".into(), cover: None, color: Some("#3b82f6".into()), favorite: true },
            Pad { name: "Bruh".into(), path: "bruh.mp3".into(), cover: None, color: Some("#e5533d".into()), favorite: true },
            Pad { name: "Ah !".into(), path: "ah.mp3".into(), cover: None, color: Some("#10b981".into()), favorite: true },
            Pad { name: "Airhorn".into(), path: "horn.mp3".into(), cover: None, color: Some("#f59e0b".into()), favorite: false },
        ];
    }
}

fn category_name(cat: Category) -> &'static str {
    match cat {
        Category::Fr => xt("FR"),
        Category::World => xt("World"),
        Category::Games => xt("Gaming"),
        Category::Memes => xt("Memes"),
        Category::Sfx => xt("SFX"),
        Category::Anime => xt("Anime"),
    }
}

/// Ordered output devices with virtual cables first so microphone cables stand out immediately.
fn ordered_devices(st: &State) -> Vec<&Device> {
    let mut devs: Vec<&Device> = st.sound.devices.iter().collect();
    devs.sort_by_key(|d| (!is_virtual_cable(&d.name), d.name.to_lowercase()));
    devs
}

/// The output device currently targeted by the Soundboard microphone output.
fn selected_device(st: &State) -> Option<&Device> {
    let wanted = &st.cfg.extras.board_device;
    if !wanted.is_empty() {
        if let Some(d) = st.sound.devices.iter().find(|d| d.id == *wanted) {
            return Some(d);
        }
    }
    ordered_devices(st).into_iter().find(|d| is_virtual_cable(&d.name)).or_else(|| st.sound.devices.iter().find(|d| d.id == st.sound.device)).or_else(|| st.sound.devices.first())
}

/// The local monitor / preview output device ID (`""` = Windows default output).
fn monitor_device_id(st: &State) -> String {
    let wanted = &st.cfg.extras.board_monitor_device;
    if !wanted.is_empty() && st.sound.devices.iter().any(|d| d.id == *wanted) {
        return wanted.clone();
    }
    st.sound.device.clone()
}

/// Label for the local monitor / preview device button.
fn monitor_device_label(st: &State) -> String {
    let wanted = &st.cfg.extras.board_monitor_device;
    if !wanted.is_empty() {
        if let Some(d) = st.sound.devices.iter().find(|d| d.id == *wanted) {
            return short_device(&d.name);
        }
    }
    xt("Default").to_string()
}

/// Pads ordered with favourites first, optionally filtered to favourites only.
fn visible_pads(st: &State, fav_only: bool) -> Vec<(usize, &Pad)> {
    let mut list: Vec<(usize, &Pad)> = st.extras.kept.pads.iter().enumerate().filter(|(_, p)| !fav_only || p.favorite).collect();
    list.sort_by_key(|(i, p)| (!p.favorite, *i));
    list
}

/// Which key plays the sound at this place, if any.
fn key_name(st: &State, place: usize) -> Option<String> {
    (st.cfg.extras.board_keys && !st.extras.sound.fav_only && place < hotkeys::MOST).then(|| format!("F{}", place + 1))
}
fn short_device(name: &str) -> String {
    let head = name.split(" (").next().unwrap_or(name).trim();
    if head.chars().count() > 20 {
        format!("{}…", head.chars().take(19).collect::<String>())
    } else {
        head.to_string()
    }
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let s = &st.extras.sound;
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut top = a.cut_top(LINE);
    ui.icon_button(top.cut_right(32.0).center(32.0, 32.0), g::CLOSE, xt("Close"), Act::Close);
    top.cut_right(10.0);
    let tabs: [(String, bool, Act); 3] = [
        (xt("Soundboard").into(), s.tab == Tab::Board, act(Step::Tab(Tab::Board))),
        (xt("Online").into(), s.tab == Tab::Online, act(Step::Tab(Tab::Online))),
        (xt("App routing").into(), s.tab == Tab::Routing, act(Step::Tab(Tab::Routing))),
    ];
    let tabs_w = (tabs.iter().map(|t| ui.p.measure(&t.0, 12.5, 600) + 28.0).sum::<f32>()).max(290.0).min(top.w * 0.65);
    ui.segments(top.cut_right(tabs_w), &tabs);
    let heading = match s.tab {
        Tab::Board => xt("Soundboard"),
        Tab::Online => xt("Online library"),
        Tab::Routing => xt("App routing"),
    };
    ui.text(heading, top, 18.0, 600, c.text);
    a.cut_top(GAP);

    match s.tab {
        Tab::Board => draw_board(ui, a),
        Tab::Online => draw_online(ui, a),
        Tab::Routing => draw_routing(ui, a),
    }
}

fn draw_board(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let s = &st.extras.sound;
    let compact = a.h < 308.0;
    let gap = if compact { 4.0 } else { GAP };
    if let Some(mic) = s.guide {
        use super::workspace::local;
        let (first, second) = if mic {
            (
                local("With VB-Cable, select CABLE Input below.", "Avec VB-Cable, choisissez CABLE Input en sortie micro."),
                local("Use CABLE Output in your call. Voice mixing is separate.", "Dans l’appel, choisissez CABLE Output. La voix se mixe à part."),
            )
        } else {
            (
                local("Add sounds, then turn on Hear locally.", "Cliquez sur « Ajouter des sons », puis « M’entendre aussi »."),
                local("Choose your headphones and lower the volume before playing.", "Choisissez votre casque et baissez le volume avant l’écoute."),
            )
        };
        let mut help = a.cut_top(if compact { 44.0 } else { 56.0 });
        ui.plate(help, 12.0, c.well);
        help = help.inset(12.0, if compact { 2.0 } else { 6.0 });
        ui.button(help.cut_right(68.0).center(68.0, 32.0), None, "OK", Kind::Normal, act(Step::Tab(Tab::Board)));
        ui.text(first, help.cut_top(if compact { 20.0 } else { 22.0 }), 13.0, 600, c.text);
        ui.text(second, help, 12.0, 400, c.dim);
        a.cut_top(if compact { 6.0 } else { 8.0 });
    }
    let ctl = a.cut_top(122.0);
    ui.plate(ctl, 12.0, c.card);
    let mut inner = ctl.inset(12.0, 8.0);

    // Row 1: Microphone / virtual cable output.
    let mut r1 = inner.cut_top(32.0);
    let dev = selected_device(st);
    let has_cable = st.sound.devices.iter().any(|d| is_virtual_cable(&d.name));
    let dev_label = dev.map_or_else(|| xt("No output").to_string(), |d| short_device(&d.name));
    let btn_w = (ui.p.measure(&dev_label, 12.5, 600) + 48.0).clamp(110.0, 230.0);
    ui.button(r1.cut_right(btn_w), Some(g::MIC), &dev_label, Kind::Normal, act(Step::CycleDevice));
    if !has_cable {
        r1.cut_right(6.0);
        let vw = ui.p.measure("VB-Cable", 12.0, 600) + 22.0;
        ui.button(r1.cut_right(vw), None, "VB-Cable", Kind::Normal, Act::Url("https://vb-audio.com/Cable/".into()));
    }
    r1.cut_right(8.0);
    ui.text(xt("Microphone output"), r1, 13.0, 600, c.text);

    // Row 2: Local monitor toggle + selectable monitor device (Default if unset).
    inner.cut_top(5.0);
    let mut r2 = inner.cut_top(32.0);
    let mon = st.cfg.extras.board_monitor;
    let mon_label = xt("Hear locally");
    let mon_w = ui.p.measure(mon_label, 12.5, 600) + 56.0;
    ui.button(r2.cut_left(mon_w), Some(if mon { g::CHECK } else { g::SPEAKER }), mon_label, if mon { Kind::Primary } else { Kind::Normal }, Act::Set(Rc::new(|c| c.extras.board_monitor ^= true)));
    let mdev_lbl = monitor_device_label(st);
    let mdev_w = (ui.p.measure(&mdev_lbl, 12.5, 600) + 48.0).clamp(110.0, 230.0);
    ui.button(r2.cut_right(mdev_w), Some(g::HEADPHONES), &mdev_lbl, Kind::Normal, act(Step::CycleMonitorDevice));
    r2.cut_right(8.0);
    ui.right(xt("Monitor device"), r2, 12.0, 400, c.dim);

    // Row 3: All / Favourites filter + Volume slider.
    inner.cut_top(5.0);
    let mut r3 = inner.cut_top(30.0);
    let filter: [(String, bool, Act); 2] = [(xt("All").into(), !s.fav_only, act(Step::FavOnly(false))), (xt("Favourites").into(), s.fav_only, act(Step::FavOnly(true)))];
    let fw = (filter.iter().map(|t| ui.p.measure(&t.0, 12.0, 600) + 24.0).sum::<f32>()).clamp(150.0, 210.0);
    ui.segments(r3.cut_left(fw), &filter);
    r3.cut_left(14.0);
    let vol = st.cfg.extras.board_volume.min(100);
    ui.right(&percent(vol as f32), r3.cut_right(44.0), 12.5, 600, c.dim);
    r3.cut_right(6.0);
    ui.slider(r3, vol as f32 / 100.0, None, xt("Soundboard volume"), Slide::Extra(ExtraBar::BoardVolume));
    a.cut_top(gap);

    let mut foot = a.cut_bottom(LINE);
    a.cut_bottom(gap);
    let add_lbl = xt("Add sounds");
    let add_w = ui.p.measure(add_lbl, 13.0, 600) + 52.0;
    ui.button(foot.cut_right(add_w), Some(g::ADD), add_lbl, Kind::Primary, act(Step::AddClips));
    foot.cut_right(8.0);
    let browse_lbl = xt("Online");
    let bw = ui.p.measure(browse_lbl, 13.0, 600) + 46.0;
    ui.button(foot.cut_right(bw), Some(g::GLOBE), browse_lbl, Kind::Normal, act(Step::Tab(Tab::Online)));
    if s.playing {
        foot.cut_right(8.0);
        let stp = xt("Stop all");
        let sw = ui.p.measure(stp, 13.0, 600) + 32.0;
        ui.button(foot.cut_right(sw), Some(g::STOP), stp, Kind::Normal, act(Step::StopAll));
    }
    foot.cut_right(8.0);
    let note = s.error.as_deref().unwrap_or_else(|| if has_cable { xt("Select CABLE Output as your mic in Discord or games") } else { xt("Install free VB-Cable to route clips into your mic") });
    ui.text(note, foot, 12.0, 400, if s.error.is_some() { c.warn } else { c.dim });

    let list = visible_pads(st, s.fav_only);
    if list.is_empty() {
        if s.fav_only && !st.extras.kept.pads.is_empty() {
            ui.empty(a, STAR_OFF, xt("No favourite sounds yet"), xt("Click the star on any sound to pin it here"));
        } else {
            ui.empty(a, g::MIC, xt("No sounds yet"), xt("Add local clips or browse Online libraries"));
        }
    } else {
        let rows = list.len().div_ceil(ACROSS);
        ui.out.body = Some((a, rows as f32 * (TILE_H + BETWEEN) - BETWEEN));
    }
}

/// Compact quick-access Soundboard flyout anchored directly above the bar.
pub fn draw_bar(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let s = &st.extras.sound;
    let mut a = ui.p.area().inset(BAR_PAD, BAR_PAD);
    let mut top = a.cut_top(32.0);
    ui.icon_button(top.cut_right(30.0).center(28.0, 28.0), g::SETTINGS, xt("Open full Soundboard"), act(Step::OpenFull(Tab::Board))).tip = Some(xt("Open full Soundboard").into());
    if s.playing {
        top.cut_right(4.0);
        ui.icon_button(top.cut_right(30.0).center(28.0, 28.0), g::STOP, xt("Stop all"), act(Step::StopAll)).tip = Some(xt("Stop all").into());
    }
    top.cut_right(6.0);
    let filter: [(String, bool, Act); 2] = [(xt("Favourites").into(), s.fav_only, act(Step::FavOnly(true))), (xt("All").into(), !s.fav_only, act(Step::FavOnly(false)))];
    let fw = (filter.iter().map(|t| ui.p.measure(&t.0, 11.5, 600) + 20.0).sum::<f32>()).clamp(132.0, 172.0);
    ui.segments(top.cut_right(fw), &filter);
    ui.text(xt("Soundboard"), top, 15.0, 600, c.text);
    a.cut_top(10.0);

    let mut foot = a.cut_bottom(28.0);
    a.cut_bottom(10.0);
    let ol = xt("Online");
    let ow = ui.p.measure(ol, 13.0, 600) + 52.0;
    ui.button(foot.cut_right(ow), Some(g::GLOBE), ol, Kind::Normal, act(Step::OpenFull(Tab::Online)));
    foot.cut_right(8.0);
    let mdev = monitor_device_label(st);
    let mw = (ui.p.measure(&mdev, 13.0, 600) + 56.0).min(foot.w);
    ui.button(foot.cut_left(mw), Some(g::HEADPHONES), &mdev, Kind::Normal, act(Step::CycleMonitorDevice)).tip = Some(xt("Monitor device").into());

    let list = visible_pads(st, s.fav_only);
    if list.is_empty() {
        if s.fav_only && !st.extras.kept.pads.is_empty() {
            ui.empty(a, STAR_OFF, xt("No favourite sounds yet"), xt("Click the star on any sound to pin it here"));
        } else {
            ui.empty(a, g::MIC, xt("No sounds yet"), xt("Add local clips or browse Online libraries"));
        }
    } else {
        let rows = list.len().div_ceil(2);
        ui.out.body = Some((a, rows as f32 * (BAR_TILE_H + BETWEEN) - BETWEEN));
    }
}

pub fn body_bar(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let a = ui.p.area();
    let list = visible_pads(st, st.extras.sound.fav_only);
    let one = (a.w - BETWEEN) / 2.0;
    for (pos, (idx, pad)) in list.into_iter().enumerate() {
        let r = rect((pos % 2) as f32 * (one + BETWEEN), (pos / 2) as f32 * (BAR_TILE_H + BETWEEN), one, BAR_TILE_H);
        if !ui.p.sees(r) {
            continue;
        }
        ui.plate(r, 11.0, c.card);
        let fav_r = rect(r.right() - 26.0, r.cy() - 11.0, 22.0, 22.0);
        let fav_tip = if pad.favorite { xt("Remove from favourites") } else { xt("Add to favourites") };
        ui.p.icon(if pad.favorite { STAR_ON } else { STAR_OFF }, fav_r, 12.0, if pad.favorite { c.accent } else { c.faint });
        ui.spot(fav_r, fav_tip, 7.0, act(Step::ToggleFav(idx))).tip = Some(fav_tip.into());

        let play_r = rect(r.x, r.y, r.w - 28.0, r.h);
        let mut inner = play_r.inset(8.0, 7.0);
        let art = inner.cut_left(30.0).center(28.0, 28.0);
        let badge = pad.color.as_deref().and_then(Color::parse).unwrap_or(c.accent);
        if let Some(cover) = pad.cover.as_deref().and_then(|p| st.icon(&format!("{PICTURES}{p}"))) {
            ui.p.image(&cover, art, 7.0, 1.0);
        } else {
            ui.p.fill(art, 7.0, badge.alpha(0.24));
            ui.p.icon(g::PLAY, art, 12.5, badge);
        }
        inner.cut_left(7.0);
        ui.text(&pad.name, inner, 12.0, 600, c.text);
        ui.spot(play_r, &pad.name, 11.0, act(Step::Play(idx)));
    }
}

fn draw_online(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let s = &st.extras.sound;

    let mut row1 = a.cut_top(34.0);
    let sources =
        [("Voicemod Tuna".to_string(), s.source == Source::Tuna, act(Step::Source(Source::Tuna))), ("MyInstants".to_string(), s.source == Source::MyInstants, act(Step::Source(Source::MyInstants)))];
    ui.segments(row1.cut_left(230.0), &sources);
    row1.cut_left(10.0);
    ui.icon_button(row1.cut_right(34.0).center(32.0, 32.0), g::SEARCH, tr("Search"), act(Step::Search));
    row1.cut_right(6.0);
    ui.field(row1, SEARCH_FIELD, xt("Search online sounds…"), Some(g::SEARCH), 13.0);
    a.cut_top(8.0);

    let cats_r = a.cut_top(30.0);
    let cats: Vec<(String, bool, Act)> = Category::ALL.iter().map(|&cat| (category_name(cat).into(), s.category == cat, act(Step::Category(cat)))).collect();
    ui.segments(cats_r, &cats);
    a.cut_top(10.0);

    let mut foot = a.cut_bottom(LINE);
    a.cut_bottom(GAP);
    let mdev = monitor_device_label(st);
    let mw = (ui.p.measure(&mdev, 12.0, 600) + 42.0).clamp(96.0, 190.0);
    ui.button(foot.cut_right(mw), Some(g::HEADPHONES), &mdev, Kind::Normal, act(Step::CycleMonitorDevice)).tip = Some(xt("Monitor device").into());
    foot.cut_right(8.0);
    if s.playing {
        let stp = xt("Stop all");
        let sw = ui.p.measure(stp, 13.0, 600) + 32.0;
        ui.button(foot.cut_right(sw), Some(g::STOP), stp, Kind::Normal, act(Step::StopAll));
        foot.cut_right(8.0);
    }
    let note = if s.loading {
        xt("Searching online sounds…")
    } else if let Some(err) = s.error.as_deref() {
        err
    } else {
        xt("Headphones preview stays local · + saves to your Soundboard")
    };
    ui.text(note, foot, 12.0, 400, if s.error.is_some() { c.warn } else { c.dim });

    if s.loading && s.results.is_empty() {
        ui.empty(a, g::GLOBE, xt("Searching online sounds…"), "Voicemod Tuna · MyInstants");
    } else if s.results.is_empty() {
        ui.empty(a, g::SEARCH, xt("No sounds found"), xt("Try another keyword or category"));
    } else {
        let rows = s.results.len().div_ceil(ACROSS);
        ui.out.body = Some((a, rows as f32 * (TILE_H + BETWEEN) - BETWEEN));
    }
}

fn draw_routing(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut foot = a.cut_bottom(LINE);
    a.cut_bottom(GAP);
    let win_lbl = tr("Windows settings");
    let w = ui.p.measure(win_lbl, 12.5, 600) + 28.0;
    ui.button(foot.cut_right(w), None, win_lbl, Kind::Normal, Act::Url("ms-settings:apps-volume".into()));
    foot.cut_right(8.0);
    ui.text(xt("Pick an output device per app, or leave on Default"), foot, 12.0, 400, c.dim);
    let n = st.sound.sessions.len();
    if n == 0 {
        ui.empty(a, g::SPEAKER, tr("Nothing is playing"), xt("Start audio in an app to route or mix it here"));
    } else {
        ui.out.body = Some((a, n as f32 * (ROUTE_ROW + BETWEEN) - BETWEEN));
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let a = ui.p.area();
    match st.extras.sound.tab {
        Tab::Board => {
            let list = visible_pads(st, st.extras.sound.fav_only);
            let one = (a.w - BETWEEN * (ACROSS - 1) as f32) / ACROSS as f32;
            for (pos, (i, pad)) in list.into_iter().enumerate() {
                let r = rect((pos % ACROSS) as f32 * (one + BETWEEN), (pos / ACROSS) as f32 * (TILE_H + BETWEEN), one, TILE_H);
                if !ui.p.sees(r) {
                    continue;
                }
                ui.plate(r, 12.0, c.card);
                let del = rect(r.right() - 28.0, r.y + 6.0, 22.0, 22.0);
                ui.icon_button(del, g::CLOSE, tr("Remove"), act(Step::Remove(i)));
                let fav = rect(r.right() - 28.0, r.bottom() - 28.0, 22.0, 22.0);
                let fav_tip = if pad.favorite { xt("Remove from favourites") } else { xt("Add to favourites") };
                ui.p.icon(if pad.favorite { STAR_ON } else { STAR_OFF }, fav, 12.5, if pad.favorite { c.accent } else { c.faint });
                ui.spot(fav, fav_tip, 7.0, act(Step::ToggleFav(i))).tip = Some(fav_tip.into());

                let naming = st.extras.sound.renaming == Some(i);
                ui.icon_button(rect(r.right() - 52.0, r.y + 6.0, 22.0, 22.0), if naming { g::CHECK } else { g::EDIT }, tr("Rename"), act(Step::Rename(i)));
                if let Some(k) = key_name(st, pos) {
                    ui.right(&k, rect(r.right() - 62.0, r.bottom() - 27.0, 30.0, 20.0), 11.0, 600, c.faint);
                }
                if naming {
                    ui.field(rect(r.x + 8.0, r.y + 14.0, r.w - 66.0, 36.0), NAME_FIELD, tr("Rename"), None, 12.5);
                    continue;
                }

                let play_r = rect(r.x, r.y, r.w - 54.0, r.h);
                let mut inner = play_r.inset(10.0, 10.0);
                let art = inner.cut_left(38.0).center(36.0, 36.0);
                let badge = pad.color.as_deref().and_then(Color::parse).unwrap_or(c.accent);
                if let Some(cover) = pad.cover.as_deref().and_then(|p| st.icon(&format!("{PICTURES}{p}"))) {
                    ui.p.image(&cover, art, 8.0, 1.0);
                } else {
                    ui.p.fill(art, 8.0, badge.alpha(0.22));
                    ui.p.icon(g::PLAY, art, 15.0, badge);
                }
                inner.cut_left(8.0);
                ui.text(&pad.name, inner, 12.5, 600, c.text);
                ui.spot(play_r, &pad.name, 12.0, act(Step::Play(i)));
            }
        }
        Tab::Online => {
            let s = &st.extras.sound;
            let one = (a.w - BETWEEN * (ACROSS - 1) as f32) / ACROSS as f32;
            for (i, item) in s.results.iter().enumerate() {
                let r = rect((i % ACROSS) as f32 * (one + BETWEEN), (i / ACROSS) as f32 * (TILE_H + BETWEEN), one, TILE_H);
                if !ui.p.sees(r) {
                    continue;
                }
                ui.plate(r, 12.0, c.card);
                let saved = st.extras.kept.pads.iter().any(|p| p.name.eq_ignore_ascii_case(&item.title));
                let busy = s.busy_url.as_deref() == Some(item.mp3_url.as_str());
                let mut inner = r.inset(10.0, 8.0);
                let mut actions = inner.cut_right(28.0);
                let dl_r = actions.cut_bottom(24.0).center(24.0, 24.0);
                let prev_r = actions.cut_top(24.0).center(24.0, 24.0);
                ui.icon_button(prev_r, g::HEADPHONES, xt("Preview in headphones"), act(Step::PreviewOnline(i))).tip = Some(xt("Preview in headphones").into());
                let dl_glyph = if saved { g::CHECK } else { g::ADD };
                let dl_tip = if saved { xt("Saved in Soundboard") } else { xt("Save to Soundboard") };
                ui.icon_button(dl_r, dl_glyph, dl_tip, act(Step::DownloadOnline(i))).tip = Some(dl_tip.into());
                inner.cut_right(6.0);

                let art = inner.cut_left(38.0).center(36.0, 36.0);
                let badge = Color::parse(&item.color).unwrap_or_else(|| rgb(0xe5533d));
                if let Some(url) = item.image_url.as_deref() {
                    if let Some(b) = st.icon(&format!("{PICTURES}{url}")) {
                        ui.p.image(&b, art, 8.0, 1.0);
                    } else {
                        ui.p.fill(art, 8.0, badge.alpha(0.24));
                        ui.p.icon(g::PLAY, art, 14.0, badge);
                    }
                } else {
                    ui.p.fill(art, 18.0, badge.alpha(0.28));
                    ui.p.icon(g::PLAY, art, 14.0, badge);
                }
                inner.cut_left(8.0);
                ui.text(&item.title, inner, 12.5, if busy { 400 } else { 600 }, if busy { c.dim } else { c.text });
                let hit = rect(r.x, r.y, r.w - 38.0, r.h);
                ui.spot(hit, &item.title, 12.0, act(Step::PreviewOnline(i)));
            }
        }
        Tab::Routing => {
            let mut y = 0.0;
            for s in &st.sound.sessions {
                let r = rect(0.0, y, a.w, ROUTE_ROW);
                y += ROUTE_ROW + BETWEEN;
                ui.plate(r, 12.0, c.card);
                let mut inner = r.inset(12.0, 8.0);
                let mut top = inner.cut_top(42.0);
                let icon_r = top.cut_left(32.0).center(28.0, 28.0);
                let name = if s.exe.is_empty() { tr("System sounds").to_string() } else { st.app_name(&s.exe) };
                if s.exe.is_empty() {
                    ui.p.icon(g::SPEAKER, icon_r, 17.0, c.dim);
                } else {
                    ui.picture(&IconRef::App(s.exe.clone()), icon_r);
                }
                ui.spot(icon_r, &format!("{} {name}", if s.muted { tr("Unmute") } else { tr("Mute") }), 8.0, Act::MuteApp(s.exe.clone(), !s.muted)).role = Role::Toggle(s.muted);
                top.cut_left(10.0);

                let mut hdr = top.cut_top(20.0);
                ui.right(&if s.muted { tr("Muted").to_string() } else { percent((s.volume * 100.0).round() as u32) }, hdr.cut_right(60.0), 12.0, 600, c.dim);
                ui.text(&name, hdr, 13.0, 600, c.text);

                let line = rect(top.x, top.y + 2.0, top.w - 3.0, 18.0);
                let v = if s.muted { 0.0 } else { s.volume };
                let b = rect(line.x, line.cy() - 3.5, line.w, 7.0);
                ui.p.fill(b, 3.5, c.track);
                let peak = vu_level(st, &s.exe);
                if peak > 0.01 && !s.muted {
                    ui.p.fill(rect(b.x, b.y, (b.w * peak.min(1.0)).max(6.0), b.h), 3.5, c.good.alpha(0.45));
                }
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(6.0), b.h), 3.5, c.accent);
                ui.p.circle(b.x + b.w * v, b.cy(), 6.5, c.accent.mix(c.text, 0.35));
                let sp = ui.spot(line, &name, 0.0, Act::Slide(Slide::App(s.exe.clone())));
                sp.role = Role::Slider;
                sp.glow = None;
                sp.value = v;

                if !s.exe.is_empty() && !st.sound.devices.is_empty() {
                    inner.cut_top(6.0);
                    let mut row = inner.cut_top(28.0);
                    let key = s.exe.to_ascii_lowercase();
                    let cur = st.extras.sound.routes.get(&key).map(String::as_str).unwrap_or("");
                    let mut choices: Vec<(String, bool, Act)> = vec![(xt("Default").into(), cur.is_empty(), act(Step::Route(s.exe.clone(), String::new())))];
                    for d in st.sound.devices.iter().take(4) {
                        choices.push((short_device(&d.name), cur == d.id, act(Step::Route(s.exe.clone(), d.id.clone()))));
                    }
                    ui.segments(row.cut_left(row.w), &choices);
                }
            }
        }
    }
}

/// Live VU-meter peak (0.0..=1.0) for an executable path.
pub fn vu_level(st: &State, exe: &str) -> f32 {
    st.extras.sound.peaks.get(&exe.to_ascii_lowercase()).copied().unwrap_or(0.0)
}

/// Draw the live VU-meter inside a Quick::Sound slider track and a compact routing icon button.
pub fn quick_session_extra(ui: &mut Ui, top: &mut Rect, track: Rect, exe: &str, muted: bool) {
    let peak = vu_level(ui.st, exe);
    if peak > 0.01 && !muted {
        ui.p.fill(rect(track.x, track.y, (track.w * peak.min(1.0)).max(6.0), track.h), 3.0, ui.c.good.alpha(0.42));
    }
    if !exe.is_empty() && ui.st.sound.devices.len() > 1 {
        let btn = top.cut_right(26.0).center(24.0, 22.0);
        ui.icon_button(btn, g::SPEAKER, xt("App routing"), act(Step::OpenRouting)).tip = Some(xt("App routing").into());
    }
}

/// Find the active audio session belonging to an app's windows on this monitor.
pub fn preview_session<'a>(st: &'a State, id: &str) -> Option<&'a Session> {
    let exes: Vec<&str> = st.wins.iter().filter(|w| st.owner.get(&w.hwnd).map(String::as_str) == Some(id)).map(|w| w.exe.as_str()).collect();
    let find = |is: &dyn Fn(&str, &str) -> bool| st.sound.sessions.iter().find(|s| !s.exe.is_empty() && exes.iter().any(|e| is(e, &s.exe)));
    // Some have their sound in a program that has no window.
    find(&|e, s| e.eq_ignore_ascii_case(s))
        .or_else(|| find(&smooth_platform::outputs::same_app))
        .or_else(|| find(&|e, s| st.sound.heard_by.iter().any(|(app, by)| app.eq_ignore_ascii_case(e) && by == s)))
}

/// Extra height reserved at the bottom of a window preview popup when the app has audio.
pub fn preview_height(st: &State, id: &str) -> f32 {
    // The card above the bar says it once for all.
    if !st.cfg.extras.level_card && preview_session(st, id).is_some() {
        PREVIEW_H
    } else {
        0.0
    }
}

/// Draw a compact mute + volume slider bar at the bottom of a window preview popup.
pub fn draw_preview_audio(ui: &mut Ui, id: &str, r: Rect) {
    let Some(s) = preview_session(ui.st, id) else { return };
    let c = ui.c;
    let mut a = r.inset(14.0, 4.0);
    let mute_r = a.cut_left(28.0).center(26.0, 26.0);
    let glyph = if s.muted || s.volume <= 0.001 { g::MUTE } else { g::SPEAKER };
    ui.icon_button(mute_r, glyph, if s.muted { tr("Unmute") } else { tr("Mute") }, Act::MuteApp(s.exe.clone(), !s.muted));
    a.cut_left(6.0);
    let label = if s.muted { tr("Muted").to_string() } else { percent((s.volume * 100.0).round() as u32) };
    ui.right(&label, a.cut_right(48.0), 11.5, 600, c.dim);
    a.cut_right(6.0);
    let v = if s.muted { 0.0 } else { s.volume };
    let b = rect(a.x, a.cy() - 3.0, a.w, 6.0);
    ui.p.fill(b, 3.0, c.track);
    let peak = vu_level(ui.st, &s.exe);
    if peak > 0.01 && !s.muted {
        ui.p.fill(rect(b.x, b.y, (b.w * peak.min(1.0)).max(6.0), 6.0), 3.0, c.good.alpha(0.45));
    }
    ui.p.fill(rect(b.x, b.y, (b.w * v).max(6.0), 6.0), 3.0, c.accent);
    ui.p.circle(b.x + b.w * v, b.cy(), 6.5, c.accent.mix(c.text, 0.35));
    let sp = ui.spot(a, tr("Volume"), 0.0, Act::Slide(Slide::App(s.exe.clone())));
    sp.role = Role::Slider;
    sp.glow = None;
    sp.value = v;
}

impl App {
    /// The wheel over an app of the bar or over its previews: louder or quieter. `on`: only this window of it, where Windows
    /// can tell their sounds apart.
    pub fn app_wheel(&mut self, id: &str, on: Option<isize>, monitor: isize, delta: i32) {
        self.turned += delta;
        let steps = self.turned / 60;
        self.turned -= steps * 60;
        if steps == 0 {
            return;
        }
        let all = self.windows_of(id, monitor);
        let exe_of = |h: &isize| self.st.wins.iter().find(|w| w.hwnd == *h).map(|w| w.exe.clone());
        let exe = on.as_ref().and_then(exe_of).or_else(|| {
            // The one of its programs that is heard, by the name of one with a window.
            let heard = preview_session(&self.st, id).map(|s| s.exe.clone());
            all.iter().filter_map(exe_of).find(|e| heard.as_ref() == Some(e)).or_else(|| all.first().and_then(exe_of))
        });
        if let Some(exe) = exe {
            let pid = on.map(smooth_platform::tray::window_pid).filter(|p| *p != 0);
            if !per_window::is_browser(&exe) {
                let _ = self.to.audio.send(audio::Cmd::SessionStep(exe, pid, steps * 2));
                return;
            }
            let title = on.and_then(|h| self.st.wins.iter().find(|w| w.hwnd == h)).map(|w| w.title.clone());
            let post = self.link.post(|t| Msg::Extra(News::Sound(Event::Turned(t))));
            let links = self.extras.sound.links.clone();
            let tabs = self.extras.sound.tabs.get_or_insert_with(|| {
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || per_window::work(rx, links, |t| post(t)));
                tx
            });
            let _ = tabs.send(per_window::Turn { id: id.into(), exe, pid, title, steps: steps * 2 });
        }
    }

    pub fn mind_sound(&mut self) {
        // It was off before, and nobody found it.
        if !self.st.cfg.extras.wheel_set {
            self.set(|c| {
                c.extras.wheel_set = true;
                if c.bar.wheel == Wheel::Nothing {
                    c.bar.wheel = Wheel::Volume;
                }
            });
        }
        // 1. Private listening: mute automatically if headphones disconnect and Windows falls back to speakers.
        let cur_id = self.st.sound.device.clone();
        let cur_hp = self.st.sound.devices.iter().find(|d| d.id == cur_id).is_some_and(|d| d.headphones);
        if self.st.cfg.extras.private_audio && !cur_id.is_empty() {
            if let Some(ref want_hp) = self.extras.sound.muted_for.clone() {
                if cur_id == *want_hp || self.st.sound.devices.iter().any(|d| d.id == *want_hp) {
                    if cur_id != *want_hp {
                        let _ = self.to.audio.send(audio::Cmd::Device(want_hp.clone()));
                    }
                    if self.st.sound.muted {
                        let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                    }
                    self.extras.sound.muted_for = None;
                }
            } else if let Some((prev_id, prev_hp)) = &self.extras.sound.last_dev {
                if *prev_hp && *prev_id != cur_id && !cur_hp && !self.st.sound.devices.iter().any(|d| d.id == *prev_id) {
                    if !self.st.sound.muted {
                        let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                    }
                    self.extras.sound.muted_for = Some(prev_id.clone());
                }
            }
        } else {
            self.extras.sound.muted_for = None;
        }
        if !cur_id.is_empty() {
            self.extras.sound.last_dev = Some((cur_id, cur_hp));
        }

        self.mind_browsers();
        let keys = self.st.cfg.extras.board_keys && !self.run.trial && !self.run.hands_off;
        if keys != self.extras.sound.keys.is_some() {
            let post = self.link.post(|k| Msg::Extra(News::Sound(Event::Key(k))));
            self.extras.sound.keys = keys.then(|| Hotkeys::start(post)).flatten();
        }

        // 2. Live VU-meters & per-app route polling ONLY while a sound/mixer/preview panel is visible.
        let watching = matches!(self.panel(), Some(What::Quick(crate::state::Quick::Sound)) | Some(What::Windows(_)) | Some(What::Extra(Extra::Sound)))
            || (matches!(self.panel(), Some(What::Quick(crate::state::Quick::Main))) && self.st.mixer);
        if watching && !self.extras.sound.polling {
            self.extras.sound.polling = true;
            self.after(Tick::Extra(Beat::Meters), 10);
        } else if !watching && self.extras.sound.polling {
            self.extras.sound.polling = false;
            self.st.extras.sound.peaks.clear();
        }
    }

    fn mind_browsers(&mut self) {
        let on = self.st.cfg.extras.browser_sound && !self.run.trial && !self.run.hands_off;
        if on != self.extras.sound.told {
            self.extras.sound.told = on;
            let links = self.extras.sound.links.clone();
            if on {
                let post = self.link.post(|there| Msg::Extra(News::Sound(Event::Linked(there))));
                std::thread::spawn(move || {
                    let _ = browsers::set_up();
                    links.listen(move |there| post(there));
                });
            } else {
                self.st.extras.sound.linked = false;
                std::thread::spawn(move || {
                    browsers::undo();
                    links.close();
                });
            }
        }
        if self.st.extras.sound.linked && self.extras.sound.links.any() == Some(false) {
            self.st.extras.sound.linked = false;
            self.dirty |= topic::VIEW;
        }
    }
    /// Its folder. No program can open the page of a browser where it belongs, so the settings say where that is.
    fn show_extension(&mut self) {
        std::thread::spawn(move || {
            let _ = browsers::set_up();
            if let Some(d) = browsers::folder().parent() {
                smooth_platform::util::open(&d.to_string_lossy());
            }
        });
    }

    pub fn poll_meters(&mut self) {
        if !self.extras.sound.polling {
            return;
        }
        let post = self.link.post(|e| Msg::Extra(News::Sound(e)));
        let exes: Vec<String> = self.st.sound.sessions.iter().map(|s| s.exe.clone()).collect();
        let need_routes = self.panel() == Some(&PANEL) && self.st.extras.sound.tab == Tab::Routing;
        std::thread::spawn(move || {
            let peaks = meters::snapshot();
            let routes = if need_routes { policy::routes_for(&exes) } else { HashMap::new() };
            post(Event::Meters(peaks, routes));
        });
        self.after(Tick::Extra(Beat::Meters), 110);
    }

    pub fn sound_search(&mut self) {
        let query = self.st.draft(SEARCH_FIELD).to_string();
        let (cat, src) = (self.st.extras.sound.category, self.st.extras.sound.source);
        self.st.extras.sound.loading = true;
        self.st.extras.sound.error = None;
        self.st.extras.sound.fetched_once = true;
        let post = self.link.post(|r| Msg::Extra(News::Sound(Event::Searched(r))));
        std::thread::spawn(move || {
            post(online::search(&query, cat, src));
        });
        self.dirty |= topic::VIEW;
    }

    /// Enter in the field for a name. An empty one changes nothing.
    pub fn sound_named(&mut self, text: &str) {
        let name: String = text.trim().chars().take(60).collect();
        if let Some(pad) = self.st.extras.sound.renaming.take().and_then(|i| self.st.extras.kept.pads.get_mut(i)) {
            if !name.is_empty() {
                pad.name = name;
                self.keep_extras();
            }
        }
        self.set_field(None);
        self.st.drafts.remove(&NAME_FIELD);
        self.dirty |= topic::VIEW;
    }

    pub fn sound_step(&mut self, s: Step) {
        // Whatever else is clicked: the name stays as it was.
        if !matches!(s, Step::Rename(_)) && self.st.extras.sound.renaming.take().is_some() {
            self.set_field(None);
        }
        match s {
            Step::Extension => self.show_extension(),
            Step::Tab(tab) => {
                self.st.extras.sound.guide = None;
                self.st.extras.sound.tab = tab;
                self.st.extras.sound.error = None;
                match tab {
                    Tab::Routing => self.poll_meters(),
                    Tab::Online => {
                        if !self.st.extras.sound.fetched_once {
                            self.sound_search();
                        }
                    }
                    Tab::Board => {}
                }
            }
            Step::OpenRouting => {
                self.st.extras.sound.tab = Tab::Routing;
                self.open(PANEL, Some(self.here()), None);
            }
            Step::Guide(mic) => {
                self.st.extras.sound.guide = Some(mic);
                self.st.extras.sound.tab = Tab::Board;
                self.open(PANEL, Some(self.here()), None);
            }
            Step::OpenFull(tab) => {
                self.st.extras.sound.guide = None;
                self.st.extras.sound.tab = tab;
                self.open(PANEL, Some(self.here()), None);
                if tab == Tab::Online && !self.st.extras.sound.fetched_once {
                    self.sound_search();
                }
            }
            Step::AddClips => {
                let post = self.link.post(|files| Msg::Extra(News::Sound(Event::Clips(files))));
                sound::choose_clips(post);
            }
            Step::Play(i) => {
                if let Some(pad) = self.st.extras.kept.pads.get(i).cloned() {
                    let mut targets = vec![];
                    if let Some(dev) = selected_device(&self.st) {
                        targets.push(dev.id.clone());
                    }
                    if self.st.cfg.extras.board_monitor {
                        let mon = monitor_device_id(&self.st);
                        if !targets.contains(&mon) {
                            targets.push(mon);
                        }
                    }
                    let vol = self.st.cfg.extras.board_volume.min(100) as f32 / 100.0;
                    let post = self.link.post(|err| Msg::Extra(News::Sound(Event::PlayDone(err))));
                    self.st.extras.sound.error = None;
                    self.st.extras.sound.playing = true;
                    self.extras.sound.player.play(pad.path, targets, vol, post);
                }
            }
            Step::ToggleFav(i) => {
                if let Some(pad) = self.st.extras.kept.pads.get_mut(i) {
                    pad.favorite ^= true;
                    self.keep_extras();
                }
            }
            Step::FavOnly(on) => {
                self.st.extras.sound.fav_only = on;
            }
            Step::Remove(i) => {
                if i < self.st.extras.kept.pads.len() {
                    self.st.extras.kept.pads.remove(i);
                    self.keep_extras();
                }
            }
            Step::Rename(i) => {
                if self.st.extras.sound.renaming == Some(i) {
                    let text = self.st.draft(NAME_FIELD).to_string();
                    self.sound_named(&text);
                } else if let Some(pad) = self.st.extras.kept.pads.get(i) {
                    let mut name = TextBox::new(&pad.name);
                    name.select_all();
                    self.st.extras.sound.renaming = Some(i);
                    self.st.drafts.insert(NAME_FIELD, name);
                    self.set_field(Some(NAME_FIELD));
                }
            }
            Step::StopAll => {
                self.extras.sound.player.stop();
                self.st.extras.sound.playing = false;
            }
            Step::CycleDevice => {
                let devs = ordered_devices(&self.st);
                if !devs.is_empty() {
                    let cur = selected_device(&self.st).map(|d| d.id.as_str()).unwrap_or("");
                    let pos = devs.iter().position(|d| d.id == cur).map_or(0, |i| (i + 1) % devs.len());
                    let next = devs[pos].id.clone();
                    self.set(|c| c.extras.board_device = next);
                }
            }
            Step::CycleMonitorDevice => {
                let mut ids: Vec<String> = vec![String::new()];
                ids.extend(self.st.sound.devices.iter().map(|d| d.id.clone()));
                let cur = self.st.cfg.extras.board_monitor_device.as_str();
                let pos = ids.iter().position(|id| id == cur).map_or(0, |i| (i + 1) % ids.len());
                let next = ids[pos].clone();
                self.set(|c| c.extras.board_monitor_device = next);
            }
            Step::Route(exe, dev) => {
                let exes: Vec<String> = self.st.sound.sessions.iter().map(|s| s.exe.clone()).collect();
                let post = self.link.post(|r| Msg::Extra(News::Sound(Event::Routed(r))));
                std::thread::spawn(move || {
                    let _ = policy::route_exe(&exe, &dev);
                    post(policy::routes_for(&exes));
                });
            }
            Step::Source(src) => {
                if self.st.extras.sound.source != src {
                    self.st.extras.sound.source = src;
                    self.sound_search();
                }
            }
            Step::Category(cat) => {
                self.st.extras.sound.category = cat;
                self.st.drafts.remove(&SEARCH_FIELD);
                self.sound_search();
            }
            Step::Search => self.sound_search(),
            Step::PreviewOnline(i) => {
                if let Some(item) = self.st.extras.sound.results.get(i).cloned() {
                    self.st.extras.sound.busy_url = Some(item.mp3_url.clone());
                    self.st.extras.sound.error = None;
                    let post = self.link.post(|r| Msg::Extra(News::Sound(Event::PreviewReady(r))));
                    std::thread::spawn(move || post(online::fetch_preview(&item)));
                }
            }
            Step::DownloadOnline(i) => {
                if let Some(item) = self.st.extras.sound.results.get(i).cloned() {
                    self.st.extras.sound.busy_url = Some(item.mp3_url.clone());
                    self.st.extras.sound.error = None;
                    let post = self.link.post(|r| Msg::Extra(News::Sound(Event::Downloaded(r))));
                    std::thread::spawn(move || post(online::download_clip(&item)));
                }
            }
        }
        self.dirty |= topic::VIEW;
    }

    pub fn sound_told(&mut self, e: Event) {
        match e {
            Event::Linked(()) => {
                self.st.extras.sound.linked = true;
                self.dirty |= topic::VIEW;
            }
            Event::Turned((t, rest)) => {
                if rest.session {
                    let _ = self.to.audio.send(audio::Cmd::SessionStep(t.exe, t.pid, t.steps));
                }
                if let Some(v) = rest.level {
                    self.st.extras.tabs_level = Some((t.id.clone(), v, std::time::Instant::now()));
                    self.level_shown(Some((t.id, v)));
                }
            }
            Event::Clips(files) => {
                for f in files {
                    if !self.st.extras.kept.pads.iter().any(|p| p.path.eq_ignore_ascii_case(&f)) {
                        self.st.extras.kept.pads.push(Pad::from_path(f));
                    }
                }
                self.keep_extras();
                self.dirty |= topic::VIEW;
            }
            Event::Key(None) => self.sound_step(Step::StopAll),
            Event::Key(Some(place)) => {
                let at = visible_pads(&self.st, false).get(place).map(|p| p.0);
                if let Some(i) = at {
                    self.sound_step(Step::Play(i));
                }
            }
            Event::PlayDone(err) => {
                self.st.extras.sound.playing = self.extras.sound.player.playing();
                if err.is_some() {
                    self.st.extras.sound.error = Some(xt("Could not play that sound").into());
                }
                self.dirty |= topic::VIEW;
            }
            Event::Meters(peaks, routes) => {
                self.st.extras.sound.peaks = peaks;
                if !routes.is_empty() {
                    self.st.extras.sound.routes = routes;
                }
                self.dirty |= topic::SOUND | topic::VIEW;
            }
            Event::Routed(routes) => {
                self.st.extras.sound.routes = routes;
                let _ = self.to.audio.send(audio::Cmd::Refresh);
                self.dirty |= topic::SOUND | topic::VIEW;
            }
            Event::Searched(res) => {
                self.st.extras.sound.loading = false;
                match res {
                    Ok(items) => {
                        self.st.extras.sound.results = items;
                        self.st.extras.sound.error = None;
                    }
                    Err(_) => {
                        self.st.extras.sound.error = Some(xt("Could not reach the online library").into());
                    }
                }
                self.dirty |= topic::VIEW;
            }
            Event::PreviewReady(res) => {
                self.st.extras.sound.busy_url = None;
                match res {
                    Ok(path) => {
                        // Isolated local-only playback on the chosen monitor device (or Windows default).
                        let dev = monitor_device_id(&self.st);
                        let vol = self.st.cfg.extras.board_volume.min(100) as f32 / 100.0;
                        let post = self.link.post(|err| Msg::Extra(News::Sound(Event::PlayDone(err))));
                        self.extras.sound.player.stop();
                        self.st.extras.sound.playing = true;
                        self.extras.sound.player.play(path.to_string_lossy().into_owned(), vec![dev], vol, post);
                    }
                    Err(_) => {
                        self.st.extras.sound.error = Some(xt("Could not play that sound").into());
                    }
                }
                self.dirty |= topic::VIEW;
            }
            Event::Downloaded(res) => {
                self.st.extras.sound.busy_url = None;
                match res {
                    Ok(pad) => {
                        if !self.st.extras.kept.pads.iter().any(|p| p.path.eq_ignore_ascii_case(&pad.path)) {
                            self.st.extras.kept.pads.push(pad);
                            self.keep_extras();
                        }
                        self.st.extras.sound.error = None;
                    }
                    Err(_) => {
                        self.st.extras.sound.error = Some(xt("Could not download that sound").into());
                    }
                }
                self.dirty |= topic::VIEW;
            }
        }
    }
}
