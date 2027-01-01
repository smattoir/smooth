//! What this fork adds, as it is shown. Smooth knows of it through one entry in each of its lists, `What::Extra`, `Act::Extra`
//! and so on, and through a few single lines. So a new version of Smooth can be taken over without anybody's help.
pub mod activities;
pub mod back;
mod community;
pub mod convert;
pub mod dimmer;
pub mod downloads;
pub mod level;
pub mod look;
pub mod modes;
pub mod pad;
pub mod plus;
pub mod quick;
pub mod scenes;
pub mod shelf;
pub mod signs;
pub mod sound;
pub mod themes;
pub mod transfer;
pub mod tray;
pub mod walls;
pub mod widgets;
pub mod workspace;

use crate::acts::At;
use crate::app::{file, App, Tick};
use crate::jobs::Msg;
use crate::state::{Act, Hit, IconRef, Page, State, Tab, What};
use crate::ui::{g, Ctx, Ui};
use crate::views::topic;
use smooth_core::i18n::tr;
use smooth_core::store::{self, Writer};
use smooth_extras::kept::Kept;
use smooth_extras::lang::xt;
use smooth_platform::keys;
use std::collections::HashSet;
use std::sync::atomic::Ordering::Relaxed;
use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;

const KEPT: &str = "extras.json";
const NOTES: &str = "notes.json";

/// A panel of ours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Extra {
    Scenes,
    Downloads,
    Activities,
    Desktop(smooth_extras::kept::Widget),
    Review,
    Transfer,
    /// What is in the file that is chosen in Explorer.
    Look,
    /// Wallpapers from the internet.
    Walls,
    /// Files into other formats.
    Convert,
    /// How everything looks.
    Themes,
    /// Soundboard for the mic & per-app audio routing.
    Sound,
    /// Compact quick-access Soundboard flyout anchored to the bar.
    SoundBar,
    /// How loud it is now.
    Level,
}
/// What can be clicked in them.
#[derive(Clone, Debug)]
pub enum Do {
    Call(smooth_platform::calls::Control),
    Scene(scenes::Step),
    Downloads(downloads::Step),
    Widget(widgets::Step),
    /// To the emojis, and to the notes, from wherever one is.
    Signs,
    Notes,
    /// Check GitHub now and open the update popup.
    CheckUpdate,
    Look(look::Step),
    Pad(pad::Step),
    Sign(signs::Pick),
    Walls(walls::Step),
    Workspace(workspace::Step),
    Shelf(shelf::Step),
    Quick(quick::Step),
    Plus(plus::Step),
    Transfer(transfer::Step),
    Mode(modes::Step),
    Convert(convert::Step),
    Themes(themes::Step),
    Sound(sound::Step),
}
/// What is written in them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Text {
    /// A new note, in a line.
    Jot,
    /// The note that is open.
    Note,
    /// Online Soundboard library search field.
    SoundSearch,
    /// The name of a sound.
    SoundName,
    RenamePattern,
    /// What wallpapers are to be about.
    WallSearch,
}
/// What is dragged in them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bar {
    /// Where the film is.
    Film,
    /// Clearness of Smooth's own glass bar (0..=1 maps to tint 0.95..=0.30).
    Clearness,
    /// Window glass translucency (0..=40 %).
    Sheer,
    /// Liquid Glass specular shine (0..=100 %).
    Shine,
    /// Glass colour saturation (100..=200 %).
    Vivid,
    /// Outline stroke width (1..=6 px).
    LineWidth,
    /// Liquid Glass optical refraction & chromatic diffraction (0..=100 %).
    Refract,
    /// Liquid Glass tint strength (0..=100 %).
    TintStrength,
    /// How much the glass shines at the pointer (0..=100 %).
    Glow,
    /// Soundboard volume (0..=100 %).
    BoardVolume,
}
/// What happens at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beat {
    PollDownloads,
    PollCalls,
    EnterMode(u8),
    HoverScene,
    Parallax,
    FoldActivities,
    /// The film has gone on.
    Film,
    /// What was on show is out of sight.
    Gone,
    /// Write where the user was writing.
    Type,
    /// The emojis are out of sight.
    Signs,
    /// Nobody said that a note is really to go.
    Asks,
    /// The bar has been in one place for long enough.
    Drift,
    /// Nobody may be there any more, or somebody again.
    Idle,
    /// The wallpapers are out of sight.
    Walls,
    /// A new wallpaper is due.
    Daily,
    /// Files were chosen in Explorer.
    Files,
    /// Nobody has typed for a moment, so wallpapers are looked for.
    Seek,
    Workspace,
    Shelf,
    Rename,
    /// Windows is to take over other colours.
    Colours,
    /// Poll live WASAPI VU-meters while a sound panel is visible.
    Meters,
    /// To the disk.
    Keep,
    /// Alt + Z is anybody's again.
    Back,
    /// Another window is in use, so the panel goes behind it.
    Park,
}
/// What arrives from other threads.
pub enum News {
    Live(activities::Update),
    Community(Option<Vec<community::Entry>>),
    Desktop(crate::overlay::desktop::Event),
    /// A panel that was left is wanted again.
    Back(Option<crate::overlay::parked::Told>),
    Look(look::Told),
    /// Signs that this Windows has no picture for.
    Missing(HashSet<usize>),
    /// Pictures of those it has.
    Painted(smooth_extras::brush::Done),
    Walls(smooth_extras::walls::News),
    Rest(walls::rest::Event),
    Convert(smooth_extras::convert::News),
    Names(convert::rename::Report),
    Review(plus::ResultReady),
    Transfer(u64, smooth_extras::transfer::Event),
    Pointers(smooth_extras::panes::cursors::News),
    Windhawk(smooth_extras::panes::windhawk::Done),
    Sound(sound::Event),
    /// Translated release notes ready for `(version, language_code)`.
    NotesReady(smooth_core::release::Version, String, Vec<smooth_core::release::Note>),
    /// The disk may be full.
    NotSaved,
}

/// What there is to show. A part of the state.
#[derive(Default)]
pub struct Shows {
    pub scenes: scenes::Session,
    pub smart_downloads: downloads::Session,
    /// The screen with the card for the volume, and until when.
    pub level: Option<(isize, std::time::Instant)>,
    /// How loud the tabs of a browser were made just now.
    pub tabs_level: Option<(String, f32, std::time::Instant)>,
    pub look: Option<look::Shown>,
    pub signs: signs::Signs,
    pub pad: pad::Pad,
    pub walls: walls::Walls,
    pub modes: modes::Session,
    pub restoring: Option<workspace::Restore>,
    pub shelf: shelf::Shelf,
    pub plus: plus::Session,
    pub transfer: transfer::Session,
    pub downloads: activities::Recent,
    pub live: activities::Live,
    pub convert: convert::Convert,
    pub themes: themes::Themes,
    pub sound: sound::Sound,
    pub notes_cache: std::collections::BTreeMap<(smooth_core::release::Version, String), Vec<smooth_core::release::Note>>,
    pub kept: Kept,
    pub left: back::Lefts,
}
/// What is behind it. A part of the program.
#[derive(Default)]
pub struct Own {
    pub studio: crate::overlay::studio::Studio,
    pub dimmer: dimmer::Dimmer,
    pub desktop: crate::overlay::desktop::Desktop,
    back: back::Own,
    look: look::Own,
    signs: signs::Own,
    pad: pad::Own,
    walls: walls::Own,
    convert: convert::Own,
    themes: themes::Own,
    sound: sound::Own,
    pub still: crate::overlay::still::Own,
    /// Whether the stored preferences have changed since loading.
    changed: bool,
    /// User clicked "Check for updates" in the bar menu; only open the popup if a newer release is found.
    asked_update: bool,
    /// Version shown after a manual update check, so "Not now" is respected even when `auto_update` is on.
    asked_version: Option<smooth_core::release::Version>,
    /// This start followed an update: open the release notes popup once notes arrive.
    pub just_updated: bool,
    /// Release notes translation currently running on a worker thread.
    notes_busy: Option<(smooth_core::release::Version, String)>,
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
        Extra::Scenes => scenes::title().into(),
        Extra::Downloads => downloads::title().into(),
        Extra::Activities => activities::title().into(),
        Extra::Desktop(kind) => widgets::name(kind).into(),
        Extra::Transfer => transfer::title().into(),
        Extra::Review => plus::title(st).into(),
        Extra::Look => look::title(st),
        Extra::Walls => walls::title(),
        Extra::Convert => convert::title(),
        Extra::Themes => themes::title(),
        Extra::Sound | Extra::SoundBar => sound::title(),
        Extra::Level => tr("Volume").into(),
    }
}
/// The parts of the state they are about.
pub const TOPICS: u32 = topic::VIEW | topic::ICONS | topic::EDIT | topic::SOUND;
/// As in `views::key`: the panel, and the list in it.
pub fn key(st: &State, e: Extra) -> (String, String) {
    match e {
        Extra::Scenes => ("scenes".into(), String::new()),
        Extra::Downloads => ("downloads".into(), String::new()),
        Extra::Activities => ("activities".into(), String::new()),
        Extra::Desktop(kind) => (format!("desk{kind:?}"), String::new()),
        Extra::Transfer => transfer::key(st),
        Extra::Review => (format!("review{}", st.extras.plus.turn), String::new()),
        Extra::Look => (format!("look{}", look::path(st)), String::new()),
        Extra::Walls => walls::key(st),
        Extra::Convert => convert::key(st),
        Extra::Themes => themes::key(st),
        Extra::Sound => sound::key(st),
        Extra::SoundBar => sound::key_bar(st),
        Extra::Level => ("level".into(), String::new()),
    }
}
pub fn size(st: &State, ctx: Ctx, e: Extra) -> (f32, f32) {
    match e {
        Extra::Scenes => scenes::size(ctx),
        Extra::Downloads => downloads::size(st, ctx),
        Extra::Activities => activities::size(st, ctx),
        Extra::Desktop(kind) => widgets::size(kind),
        Extra::Transfer => (534.0f32.min(ctx.w - 24.0), 440.0f32.min(ctx.h - 24.0)),
        Extra::Review => (560.0f32.min(ctx.w - 24.0), 356.0f32.min(ctx.h - 24.0)),
        Extra::Look => look::size(st, ctx),
        Extra::Walls => walls::size(ctx),
        Extra::Convert => convert::size(st, ctx),
        Extra::Themes => themes::size(ctx),
        Extra::Sound => sound::size(ctx),
        Extra::SoundBar => sound::size_bar(st, ctx),
        Extra::Level => level::SIZE,
    }
}
pub fn draw(ui: &mut Ui, e: Extra) {
    match e {
        Extra::Scenes => scenes::draw(ui),
        Extra::Downloads => downloads::draw(ui),
        Extra::Activities => activities::draw(ui),
        Extra::Desktop(kind) => widgets::draw(ui, kind),
        Extra::Transfer => transfer::draw(ui),
        Extra::Review => plus::draw(ui),
        Extra::Look => look::draw(ui),
        Extra::Walls => walls::draw(ui),
        Extra::Convert => convert::draw(ui),
        Extra::Themes => themes::draw(ui),
        Extra::Sound => sound::draw(ui),
        Extra::SoundBar => sound::draw_bar(ui),
        Extra::Level => level::draw(ui),
    }
}
pub fn body(ui: &mut Ui, e: Extra) {
    match e {
        Extra::Scenes | Extra::Downloads => (),
        Extra::Activities => activities::body(ui),
        Extra::Desktop(_) => (),
        Extra::Transfer => transfer::body(ui),
        Extra::Review => plus::body(ui),
        Extra::Look => look::body(ui),
        Extra::Walls => walls::body(ui),
        Extra::Themes => themes::body(ui),
        Extra::Sound => sound::body(ui),
        Extra::SoundBar => sound::body_bar(ui),
        // It has no list.
        Extra::Convert | Extra::Level => {}
    }
}
/// One of our panels to be drawn into a file, see `render`: `look=C:\some\file`, `signs`, `signs=` with what is searched for,
/// `notes` or `note`, `walls` or `walls=` with a section, `convert` or `convert=` with a file or a state,
/// `themes` or `pointers`.
pub fn pose(st: &mut State, name: &str) -> Option<What> {
    let (view, what) = name.split_once('=').unwrap_or((name, ""));
    match view {
        "scenes" => Some(scenes::pose(st, what)),
        "downloads" => Some(downloads::pose(st, what)),
        "activities" => Some(activities::pose(st, what)),
        "desktop" => widgets::pose(st, what),
        "level" => {
            st.louder = st.tasks.iter().find(|t| !t.windows.is_empty()).map(|t| (t.id.clone(), 0.4));
            Some(What::Extra(Extra::Level))
        }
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
        "walls" => {
            walls::show(st, what);
            Some(What::Extra(Extra::Walls))
        }
        "convert" => {
            convert::show(st, what);
            Some(What::Extra(Extra::Convert))
        }
        "themes" | "themes-shared" | "themes-trial" | "pointers" => {
            if view == "themes-shared" {
                // Neon with the glass of another.
                st.extras.kept.shared = smooth_extras::kept::Yours::from_code("opaline-AQEAAS8DAgIFDkGbAjJOAv9P2AIn4P8COL34AAWW");
            }
            themes::show(st, view == "pointers");
            if view == "themes-trial" {
                scenes::pose(st, "trial");
            }
            Some(What::Extra(Extra::Themes))
        }
        "sound-guide" | "mic-guide" | "sound" | "sound-online" | "routing" => {
            sound::show(st, view);
            Some(What::Extra(Extra::Sound))
        }
        "soundbar" => {
            sound::show_bar(st);
            Some(What::Extra(Extra::SoundBar))
        }
        _ => None,
    }
}
/// What typing in Start finds of ours. `score` says how well a name fits.
pub fn found(st: &State, score: impl Fn(&str) -> Option<i32>) -> Vec<Hit> {
    let x = &st.cfg.extras;
    let all = [
        (true, "Wallpapers", xt("Wallpapers"), g::PICTURE, Act::Open(What::Extra(Extra::Walls))),
        (true, "Themes", xt("Themes"), g::BRUSH, Act::Open(What::Extra(Extra::Themes))),
        (true, "Soundboard", xt("Audio & Soundboard"), g::MIC, Act::Open(What::Extra(Extra::Sound))),
        (true, "Convert files", xt("Convert files"), convert::SIGN, Act::Extra(Do::Convert(convert::Step::Open))),
        (x.emoji, "Emojis", xt("Emojis"), signs::SIGN, Act::Extra(Do::Signs)),
        (x.notes, "Notes", xt("Notes"), g::EDIT, Act::Extra(Do::Notes)),
    ];
    let hit = |(on, english, name, glyph, act): (bool, &str, &str, char, Act)| {
        // Like the commands of Smooth, a little after an app that is called the same.
        let score = score(name).max(score(english)).filter(|_| on)? - 30;
        Some(Hit { title: name.into(), sub: smooth_core::APP.into(), icon: IconRef::Glyph(glyph), act, kind: xt("Command"), more: vec![], score })
    };
    all.into_iter().filter_map(hit).collect()
}
/// Quick-access items for the right-click menu on the bar.
pub fn bar_menu(st: &State) -> Vec<(char, &'static str, Act)> {
    let mut v = vec![
        (g::BRUSH, xt("Themes"), Act::Open(What::Extra(Extra::Themes))),
        (g::MIC, xt("Soundboard"), Act::Open(What::Extra(Extra::Sound))),
        (g::PICTURE, xt("Wallpapers"), Act::Open(What::Extra(Extra::Walls))),
        (g::SETTINGS, modes::title(), Act::Open(What::Menu(crate::state::Menu::Modes))),
        (g::WINDOW, workspace::title(), Act::Open(What::Menu(crate::state::Menu::Workspaces))),
        (convert::SIGN, xt("Convert files"), Act::Extra(Do::Convert(convert::Step::Open))),
        ('\u{EA86}', xt("Extras"), Act::Open(What::Settings(Page::Extras))),
    ];
    if st.update.newer().is_none() {
        v.push((g::DOWNLOAD, xt("Check for updates"), Act::Extra(Do::CheckUpdate)));
    }
    v
}
/// Return translated release notes for the active UI language if ready, else locally-translated headings over the original notes.
pub fn release_notes(st: &State, r: &smooth_core::release::Release) -> Vec<smooth_core::release::Note> {
    let key = (r.version, smooth_core::i18n::language_code().to_string());
    if let Some(hit) = st.extras.notes_cache.get(&key) {
        return hit.clone();
    }
    r.notes
        .iter()
        .map(|n| match n {
            smooth_core::release::Note::Head(t) => smooth_core::release::Note::Head(smooth_extras::translate::heading(t).unwrap_or_else(|| t.clone())),
            other => other.clone(),
        })
        .collect()
}
/// Height reserved for the auto-update checkbox inside `What::Update`.
pub const UPDATE_AUTO_H: f32 = 34.0;
/// Draw the "Install future updates automatically" checkbox inside `What::Update`.
pub fn draw_update_auto(ui: &mut Ui, r: smooth_core::Rect) {
    let c = ui.c;
    let on = ui.st.cfg.extras.auto_update;
    let mut row = r;
    let box_r = row.cut_left(22.0).center(18.0, 18.0);
    if on {
        ui.p.fill(box_r, 5.0, c.accent);
        ui.p.icon(g::CHECK, box_r, 11.0, c.on_accent);
    } else {
        ui.p.fill(box_r, 5.0, c.track);
        ui.p.stroke(box_r, 5.0, 1.0, c.line);
    }
    row.cut_left(8.0);
    let label = xt("Install future updates automatically");
    ui.text(label, row, 12.5, 400, c.dim);
    let spot = ui.spot(r, label, 8.0, Act::Set(std::rc::Rc::new(|cfg| cfg.extras.auto_update ^= true)));
    spot.role = crate::ui::Role::Toggle(on);
}
/// The picture for one of our keys, or `None` if it is none of ours. Slow.
pub fn picture(key: &str) -> Option<Option<smooth_platform::image::Pixels>> {
    key.strip_prefix(look::PICTURES)
        .map(look::picture)
        .or_else(|| key.strip_prefix(walls::PICTURES).map(walls::picture))
        .or_else(|| key.strip_prefix(themes::PICTURES).map(themes::picture))
        .or_else(|| key.strip_prefix(sound::PICTURES).map(sound::picture))
}

impl App {
    /// Privacy preferences must be available before the first overlay is painted.
    pub fn load_extras(&mut self) {
        self.st.extras.kept = store::load(&file(KEPT));
        self.st.extras.pad.notes = store::load(&file(NOTES));
    }
    /// Start and stop whatever costs something. After every painting. `lit`: the screens are on.
    pub fn mind_extras(&mut self, lit: bool) {
        let x = &self.st.cfg.extras;
        keys::EMOJI.store(x.emoji && x.emoji_key && !self.run.trial && !self.run.hands_off, Relaxed);
        self.mind_look();
        self.mind_signs();
        self.mind_pad();
        self.mind_walls();
        self.mind_convert();
        self.mind_themes();
        self.mind_scenes(lit);
        self.mind_sound();
        self.mind_still(lit);
        self.mind_back();
        self.mind_updates();
    }
    fn mind_updates(&mut self) {
        if let Some(r) = self.st.update.release.clone() {
            let lang = smooth_core::i18n::language_code().to_string();
            let key = (r.version, lang.clone());
            if !r.notes.is_empty() && !self.st.extras.notes_cache.contains_key(&key) && self.extras.notes_busy.as_ref() != Some(&key) {
                self.extras.notes_busy = Some(key);
                let online = self.st.cfg.extras.notes_online;
                let post = self.link.post(|(v, l, n)| Msg::Extra(News::NotesReady(v, l, n)));
                std::thread::spawn(move || {
                    let translated = smooth_extras::translate::translate_notes(r.version, &lang, &r.notes, online);
                    post((r.version, lang, translated));
                });
            }
        }
        if self.st.update.stage != crate::state::Stage::Rest {
            return;
        }
        // After an update has just finished, show the release notes window once they arrive.
        if self.extras.just_updated && self.st.update.release.is_some() {
            self.extras.just_updated = false;
            if self.panel().is_none() {
                self.open(What::Update, Some(self.here()), None);
            }
            return;
        }
        let newer = self.st.update.newer().cloned();
        let asked = std::mem::take(&mut self.extras.asked_update);
        let Some(r) = newer else { return };
        // Manual "Check for updates": always ask the user to accept or decline before installing.
        if asked {
            self.extras.asked_version = Some(r.version);
            self.open(What::Update, Some(self.here()), None);
            return;
        }
        if self.st.cfg.general.updates && self.st.cfg.extras.auto_update && self.extras.asked_version != Some(r.version) && !self.run.trial && !self.run.hands_off {
            self.st.update.stage = crate::state::Stage::Fetching(0.0);
            self.dirty |= topic::UPDATE;
            crate::update::fetch(&self.link, r, self.run.trial);
        }
    }
    /// Something is different that is to be remembered.
    pub fn keep_extras(&mut self) {
        self.extras.changed = true;
        self.after(Tick::Extra(Beat::Keep), 800);
    }
    /// `now`: the program or the computer may be gone in a moment.
    pub fn save_extras(&mut self, now: bool) {
        if now {
            smooth_extras::convert::end_with_windows();
        }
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
    pub fn extra(&mut self, d: Do, at: At) {
        match d {
            Do::Signs => self.signs_by_key(),
            Do::Notes => {
                self.st.tab = Tab::Pad;
                self.open(What::Home, Some(self.here()), None);
            }
            Do::CheckUpdate => {
                self.extras.asked_update = true;
                self.look_for_update();
            }
            Do::Look(s) => self.look_step(s),
            Do::Pad(s) => self.pad_step(s),
            Do::Sign(p) => self.signs_step(p),
            Do::Walls(s) => self.walls_step(s),
            Do::Mode(s) => self.mode_action(s),
            Do::Call(c) => self.call_action(c),
            Do::Workspace(s) => self.workspace(s),
            Do::Widget(s) => self.widget_action(s, at),
            Do::Shelf(s) => self.shelf_action(s),
            Do::Quick(s) => self.quick_action(s, at),
            Do::Plus(s) => self.plus_action(s),
            Do::Scene(s) => self.scene_step(s),
            Do::Downloads(s) => {
                let was = self.st.extras.kept.auto_sort_downloads;
                self.downloads_step(s);
                if was != self.st.extras.kept.auto_sort_downloads && !self.st.cfg.alerts.downloads {
                    smooth_platform::downloads::stop();
                    if !was {
                        smooth_platform::downloads::watch(self.link.post(Msg::Downloaded));
                    }
                }
            }
            Do::Transfer(s) => self.transfer_action(s),
            Do::Convert(s) => self.convert_step(s),
            Do::Themes(s) => self.themes_step(s),
            Do::Sound(s) => self.sound_step(s),
        }
    }
    pub fn extra_news(&mut self, n: News) {
        match n {
            News::Community(list) => self.community_ready(list),
            News::Live(update) => self.update_activities(update),
            News::Desktop(e) => self.desktop_event(e),
            News::Back(t) => self.come_back(t),
            News::Look(n) => self.look_told(n),
            News::Missing(m) => self.signs_missing(m),
            News::Painted(d) => self.signs_painted(d),
            News::Walls(n) => self.walls_told(n),
            News::Rest(n) => self.rest_told(n),
            News::Names(r) => self.names_ready(r),
            News::Review(r) => self.review_ready(r),
            News::Transfer(turn, event) => self.transfer_event(turn, event),
            News::Convert(n) => self.convert_told(n),
            News::Pointers(n) => self.pointers_told(n),
            News::Windhawk(d) => self.windhawk_told(d),
            News::Sound(e) => self.sound_told(e),
            News::NotesReady(ver, lang, notes) => {
                let key = (ver, lang);
                if self.extras.notes_busy.as_ref() == Some(&key) {
                    self.extras.notes_busy = None;
                }
                self.st.extras.notes_cache.insert(key, notes);
                self.dirty |= topic::UPDATE;
            }
            News::NotSaved => {
                (self.extras.changed, self.extras.pad.changed) = (true, true);
                self.later(Tick::Extra(Beat::Keep), 30_000);
            }
        }
    }
    pub fn extra_beat(&mut self, b: Beat) {
        match b {
            Beat::HoverScene => self.show_hover_scene(),
            Beat::EnterMode(n) => self.enter_mode(n),
            Beat::Parallax => {
                if self.extras.studio.active_parallax() {
                    self.extras.studio.tick();
                    self.after(Tick::Extra(Beat::Parallax), 50);
                }
            }
            Beat::FoldActivities => self.fold_activities(),
            Beat::PollDownloads => self.poll_activities(false),
            Beat::PollCalls => self.poll_activities(true),
            Beat::Film => self.film_went_on(),
            Beat::Gone => self.look_gone(),
            Beat::Type => self.go_on_typing(),
            Beat::Signs => self.signs_gone(),
            Beat::Asks => self.pad_kept(),
            Beat::Drift => self.move_bar(),
            Beat::Idle => self.look_for_somebody(),
            Beat::Walls => self.walls_gone(),
            Beat::Daily => self.daily_wall(),
            Beat::Files => self.take_files(),
            Beat::Workspace => {
                if self.st.extras.restoring.is_some() {
                    self.windows();
                    self.place_workspace();
                }
            }
            Beat::Shelf => self.windows(),
            Beat::Rename => self.check_names(),
            Beat::Seek => self.seek_walls(),
            Beat::Colours => self.tell_windows(),
            Beat::Meters => self.poll_meters(),
            Beat::Keep => self.save_extras(false),
            Beat::Back => self.back_key_over(),
            Beat::Park => self.park_now(),
        }
    }
    /// Enter in one of our fields.
    pub fn extra_submit(&mut self, t: Text, text: &str) {
        match t {
            Text::Jot => self.jot(text),
            Text::SoundSearch => self.sound_search(),
            Text::SoundName => self.sound_named(text),
            Text::WallSearch => self.seek_walls(),
            Text::Note | Text::RenamePattern => {}
        }
    }
    pub fn extra_edited(&mut self, t: Text) {
        match t {
            Text::Note => self.note_edited(),
            Text::RenamePattern => self.preview_names(),
            Text::WallSearch => self.walls_typed(),
            _ => {}
        }
    }
    /// A key that may mean something in a list or a page of ours. `None`: it does not.
    pub fn extra_key(&mut self, k: VIRTUAL_KEY, ctrl: bool) -> Option<bool> {
        self.pad_key(k, ctrl).or_else(|| self.signs_key(k, ctrl))
    }
    pub fn extra_slide(&mut self, b: Bar, v: f32) {
        match b {
            Bar::Film => self.film_to(v),
            Bar::Clearness => self.set(|c| c.look.tint = 0.95 - 0.65 * v),
            Bar::Sheer => self.set(|c| c.extras.sheer = (v * 40.0).round() as u8),
            Bar::Shine => self.set(|c| c.extras.glass_shine = (v * 100.0).round() as u8),
            Bar::Vivid => self.set(|c| c.extras.glass_vivid = (100.0 + v * 100.0).round() as u8),
            Bar::LineWidth => self.set(|c| c.extras.line_width = (1.0 + v * 5.0).round() as u8),
            Bar::Refract => self.set(|c| c.extras.liquid_refract = (v * 100.0).round() as u8),
            Bar::TintStrength => self.set(|c| c.extras.liquid_tint_strength = (v * 100.0).round() as u8),
            Bar::Glow => self.set(|c| c.extras.glow_strength = (v * 100.0).round() as u8),
            Bar::BoardVolume => self.set(|c| c.extras.board_volume = (v * 100.0).round() as u8),
        }
    }
    /// Our own windows have come to the front.
    pub fn extras_raised(&self) {
        self.extras.look.raise();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::results;
    use crate::ui::tests::state;

    #[test]
    fn compact_extras_leave_a_full_row_and_reachable_buttons() {
        let easel = crate::ui::tests::Easel::new();
        for (w, h) in [(683., 384.), (768., 432.), (960., 540.), (1366., 768.)] {
            let ctx = Ctx { w, ..crate::ui::tests::screen(h) };
            for name in ["themes", "themes-trial", "sound-guide", "mic-guide", "scenes", "scenes=hub"] {
                let mut st = state();
                let Some(What::Extra(e)) = pose(&mut st, name) else { panic!("{name}") };
                let size = size(&st, ctx, e);
                let out = easel.draw(&st, ctx, size, |ui| draw(ui, e));
                assert!(size.1 <= h - 24.);
                match e {
                    Extra::Scenes => {
                        let tiles = out.spots.iter().filter(|s| matches!(s.act, Act::Extra(Do::Scene(scenes::Step::Pick(_)))) && s.r.h >= 80.);
                        assert_eq!(tiles.count(), 4, "{name} on {h}");
                    }
                    Extra::Sound => {
                        assert!(out.body.unwrap().0.h >= 64., "{name} on {h}");
                        assert!(out.spots.iter().any(|s| matches!(s.act, Act::Extra(Do::Sound(sound::Step::AddClips))) && s.r.h >= 30.));
                    }
                    _ => assert!(out.body.unwrap().0.h >= 124., "{name} on {h}"),
                }
            }
        }
    }

    #[test]
    fn start_finds_what_is_ours() {
        let mut st = state();
        let ours = |st: &State, q: &str| results(st, q).into_iter().filter(|h| matches!(h.act, Act::Extra(_) | Act::Open(What::Extra(_)))).map(|h| h.title).collect::<Vec<_>>();
        assert_eq!(ours(&st, "wallpapers"), ["Wallpapers"]);
        assert_eq!(ours(&st, "convert"), ["Convert files"]);
        assert_eq!(ours(&st, "emoji"), ["Emojis"]);
        assert_eq!(ours(&st, "notes"), ["Notes"]);
        // Nothing leads to a page that was switched off.
        (st.cfg.extras.emoji, st.cfg.extras.notes) = (false, false);
        assert!(ours(&st, "emoji").is_empty() && ours(&st, "notes").is_empty());
    }
    #[test]
    fn our_page_stands_before_the_last_one() {
        assert_eq!(Page::EVERY.iter().filter(|p| **p == Page::Extras).count(), 1);
        assert_eq!((Page::EVERY[0], Page::EVERY[Page::EVERY.len() - 1]), (Page::ALL[0], Page::ALL[Page::ALL.len() - 1]));
        assert!(Page::ALL.iter().all(|p| Page::EVERY.contains(p)));
    }
}
