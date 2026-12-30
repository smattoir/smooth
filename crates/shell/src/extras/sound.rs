//! Audio extras: Soundboard for the microphone (dual output to virtual cable + local monitor),
//! per-application output routing, live VU-meters, window-preview audio controls, and headphone private listening.
use super::{Bar as ExtraBar, Beat, Do, Extra, News};
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::state::{Act, IconRef, Slide, State, What};
use crate::ui::{g, Ctx, Kind, Role, Ui};
use crate::views::topic;
use smooth_core::i18n::{percent, tr};
use smooth_core::{rect, Rect};
use smooth_extras::lang::xt;
use smooth_extras::sound::{self, board::Player, is_virtual_cable, meters, policy, Pad};
use smooth_platform::audio::{self, Device, Session};
use std::collections::HashMap;
use std::rc::Rc;

const PAD: f32 = 18.0;
const GAP: f32 = 12.0;
const LINE: f32 = 34.0;
const ACROSS: usize = 3;
const TILE_H: f32 = 62.0;
const BETWEEN: f32 = 8.0;
const ROUTE_ROW: f32 = 94.0;
/// Height added at the bottom of a window-preview popup when the app has audio.
pub const PREVIEW_H: f32 = 38.0;
const PANEL: What = What::Extra(Extra::Sound);

#[derive(Clone, Debug)]
pub enum Step {
    /// Switch tab: `false` = Soundboard, `true` = Routing & Mixer.
    Side(bool),
    /// Open panel directly on the Routing tab.
    OpenRouting,
    AddClips,
    Play(usize),
    Remove(usize),
    StopAll,
    /// Cycle or pick the Soundboard microphone output device.
    CycleDevice,
    /// Route `exe` to `device_id` (`""` = Windows default).
    Route(String, String),
}

#[derive(Clone, Debug)]
pub enum Event {
    Clips(Vec<String>),
    PlayDone(Option<String>),
    Meters(HashMap<String, f32>, HashMap<String, String>),
    Routed(HashMap<String, String>),
}

#[derive(Default)]
pub struct Sound {
    /// `false` = Soundboard, `true` = Per-app Routing & Mixer.
    pub routing: bool,
    pub peaks: HashMap<String, f32>,
    pub routes: HashMap<String, String>,
    pub playing: bool,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct Own {
    player: Player,
    /// Last active output device (id, was_headphones) for private listening.
    last_dev: Option<(String, bool)>,
    /// Headphone ID that disconnected and triggered auto-mute.
    muted_for: Option<String>,
    /// Whether meters/routes polling is running.
    polling: bool,
}

fn act(s: Step) -> Act {
    Act::Extra(Do::Sound(s))
}
pub fn title() -> String {
    xt("Audio & Soundboard").into()
}
pub fn key(st: &State) -> (String, String) {
    ("sound".into(), st.extras.sound.routing.to_string())
}
pub fn size(ctx: Ctx) -> (f32, f32) {
    (620.0f32.min(ctx.w - 40.0), 540.0f32.min(ctx.h - 90.0))
}
/// For `render`: `sound` (Soundboard) or `routing` (Per-app routing).
pub fn show(st: &mut State, routing: bool) {
    st.extras.sound.routing = routing;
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

fn short_device(name: &str) -> String {
    let head = name.split(" (").next().unwrap_or(name).trim();
    if head.chars().count() > 22 {
        format!("{}…", head.chars().take(21).collect::<String>())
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
    ui.segments(top.cut_right(260.0), &[(xt("Soundboard").into(), !s.routing, act(Step::Side(false))), (xt("App routing").into(), s.routing, act(Step::Side(true)))]);
    ui.text(if s.routing { xt("App routing") } else { xt("Soundboard") }, top, 18.0, 600, c.text);
    a.cut_top(GAP);

    if !s.routing {
        // Soundboard microphone output + monitor + volume bar.
        let ctl = a.cut_top(86.0);
        ui.plate(ctl, 12.0, c.card);
        let mut inner = ctl.inset(12.0, 8.0);
        let mut r1 = inner.cut_top(32.0);
        let dev = selected_device(st);
        let has_cable = st.sound.devices.iter().any(|d| is_virtual_cable(&d.name));
        let dev_label = dev.map_or_else(|| xt("No output").to_string(), |d| short_device(&d.name));
        let btn_w = (ui.p.measure(&dev_label, 12.5, 600) + 48.0).clamp(110.0, 240.0);
        ui.button(r1.cut_right(btn_w), Some(g::MIC), &dev_label, Kind::Normal, act(Step::CycleDevice));
        if !has_cable {
            r1.cut_right(6.0);
            let vw = ui.p.measure("VB-Cable", 12.0, 600) + 22.0;
            ui.button(r1.cut_right(vw), None, "VB-Cable", Kind::Normal, Act::Url("https://vb-audio.com/Cable/".into()));
        }
        r1.cut_right(8.0);
        ui.text(xt("Microphone output"), r1, 13.0, 600, c.text);

        inner.cut_top(6.0);
        let mut r2 = inner.cut_top(30.0);
        let mon = st.cfg.extras.board_monitor;
        let mon_label = xt("Hear locally");
        let mon_w = ui.p.measure(mon_label, 12.5, 600) + 56.0;
        let mon_r = r2.cut_left(mon_w);
        ui.button(mon_r, Some(if mon { g::CHECK } else { g::SPEAKER }), mon_label, if mon { Kind::Primary } else { Kind::Normal }, Act::Set(Rc::new(|c| c.extras.board_monitor ^= true)));
        r2.cut_left(14.0);
        let vol = st.cfg.extras.board_volume.min(100);
        ui.right(&percent(vol as f32), r2.cut_right(44.0), 12.5, 600, c.dim);
        r2.cut_right(6.0);
        ui.slider(r2, vol as f32 / 100.0, None, xt("Soundboard volume"), Slide::Extra(ExtraBar::BoardVolume));
        a.cut_top(GAP);

        let mut foot = a.cut_bottom(LINE);
        a.cut_bottom(GAP);
        let add_lbl = xt("Add sounds");
        let add_w = ui.p.measure(add_lbl, 13.0, 600) + 52.0;
        ui.button(foot.cut_right(add_w), Some(g::ADD), add_lbl, Kind::Primary, act(Step::AddClips));
        if s.playing {
            foot.cut_right(8.0);
            let stp = xt("Stop all");
            let sw = ui.p.measure(stp, 13.0, 600) + 32.0;
            ui.button(foot.cut_right(sw), Some(g::STOP), stp, Kind::Normal, act(Step::StopAll));
        }
        foot.cut_right(8.0);
        let note = s.error.as_deref().unwrap_or_else(|| if has_cable { xt("Select CABLE Output as your mic in Discord or games") } else { xt("Install free VB-Cable to route clips into your mic") });
        ui.text(note, foot, 12.0, 400, if s.error.is_some() { c.warn } else { c.dim });

        let n = st.extras.kept.pads.len();
        if n == 0 {
            ui.empty(a, g::MIC, xt("No sounds yet"), xt("Add MP3, WAV, FLAC, OGG or M4A clips"));
        } else {
            let rows = n.div_ceil(ACROSS);
            ui.out.body = Some((a, rows as f32 * (TILE_H + BETWEEN) - BETWEEN));
        }
    } else {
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
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let a = ui.p.area();
    if !st.extras.sound.routing {
        let one = (a.w - BETWEEN * (ACROSS - 1) as f32) / ACROSS as f32;
        for (i, pad) in st.extras.kept.pads.iter().enumerate() {
            let r = rect((i % ACROSS) as f32 * (one + BETWEEN), (i / ACROSS) as f32 * (TILE_H + BETWEEN), one, TILE_H);
            ui.plate(r, 12.0, c.card);
            let del = rect(r.right() - 28.0, r.y + 6.0, 22.0, 22.0);
            ui.icon_button(del, g::CLOSE, tr("Remove"), act(Step::Remove(i)));
            let play_r = rect(r.x, r.y, r.w - 28.0, r.h);
            let mut inner = play_r.inset(12.0, 8.0);
            ui.p.icon(g::PLAY, inner.cut_left(20.0), 14.0, c.accent);
            inner.cut_left(8.0);
            ui.text(&pad.name, inner, 13.0, 600, c.text);
            ui.spot(play_r, &pad.name, 12.0, act(Step::Play(i)));
        }
        return;
    }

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
        ui.right(&if s.muted { tr("Muted").to_string() } else { percent(s.volume * 100.0) }, hdr.cut_right(60.0), 12.0, 600, c.dim);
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
    st.sound.sessions.iter().find(|s| !s.exe.is_empty() && exes.iter().any(|e| e.eq_ignore_ascii_case(&s.exe)))
}

/// Extra height reserved at the bottom of a window preview popup when the app has audio.
pub fn preview_height(st: &State, id: &str) -> f32 {
    if preview_session(st, id).is_some() {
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
    let label = if s.muted { tr("Muted").to_string() } else { percent(s.volume * 100.0) };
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
    /// Scroll wheel over a window preview popup adjusts that app's volume directly.
    pub fn preview_wheel(&mut self, id: &str, monitor: isize, delta: i32) {
        self.turned += delta;
        let steps = self.turned / 60;
        self.turned -= steps * 60;
        if steps == 0 {
            return;
        }
        let all = self.windows_of(id, monitor);
        let exe = all.first().and_then(|h| self.st.wins.iter().find(|w| w.hwnd == *h)).map(|w| w.exe.clone()).or_else(|| preview_session(&self.st, id).map(|s| s.exe.clone()));
        if let Some(exe) = exe {
            let _ = self.to.audio.send(audio::Cmd::SessionStep(exe, steps * 2));
        }
    }

    pub fn mind_sound(&mut self) {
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

    pub fn poll_meters(&mut self) {
        if !self.extras.sound.polling {
            return;
        }
        let post = self.link.post(|e| Msg::Extra(News::Sound(e)));
        let exes: Vec<String> = self.st.sound.sessions.iter().map(|s| s.exe.clone()).collect();
        let need_routes = self.panel() == Some(&PANEL) && self.st.extras.sound.routing;
        std::thread::spawn(move || {
            let peaks = meters::snapshot();
            let routes = if need_routes { policy::routes_for(&exes) } else { HashMap::new() };
            post(Event::Meters(peaks, routes));
        });
        self.after(Tick::Extra(Beat::Meters), 110);
    }

    pub fn sound_step(&mut self, s: Step) {
        match s {
            Step::Side(routing) => {
                self.st.extras.sound.routing = routing;
                self.st.extras.sound.error = None;
                if routing {
                    self.poll_meters();
                }
            }
            Step::OpenRouting => {
                self.st.extras.sound.routing = true;
                self.open(PANEL, Some(self.here()), None);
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
                        let def = self.st.sound.device.clone();
                        if !targets.contains(&def) {
                            targets.push(def);
                        }
                    }
                    let vol = self.st.cfg.extras.board_volume.min(100) as f32 / 100.0;
                    let post = self.link.post(|err| Msg::Extra(News::Sound(Event::PlayDone(err))));
                    self.st.extras.sound.error = None;
                    self.st.extras.sound.playing = true;
                    self.extras.sound.player.play(pad.path, targets, vol, post);
                }
            }
            Step::Remove(i) => {
                if i < self.st.extras.kept.pads.len() {
                    self.st.extras.kept.pads.remove(i);
                    self.keep_extras();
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
            Step::Route(exe, dev) => {
                let exes: Vec<String> = self.st.sound.sessions.iter().map(|s| s.exe.clone()).collect();
                let post = self.link.post(|r| Msg::Extra(News::Sound(Event::Routed(r))));
                std::thread::spawn(move || {
                    let _ = policy::route_exe(&exe, &dev);
                    post(policy::routes_for(&exes));
                });
            }
        }
        self.dirty |= topic::VIEW;
    }

    pub fn sound_told(&mut self, e: Event) {
        match e {
            Event::Clips(files) => {
                for f in files {
                    if !self.st.extras.kept.pads.iter().any(|p| p.path.eq_ignore_ascii_case(&f)) {
                        self.st.extras.kept.pads.push(Pad::from_path(f));
                    }
                }
                self.keep_extras();
                self.dirty |= topic::VIEW;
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
        }
    }
}
