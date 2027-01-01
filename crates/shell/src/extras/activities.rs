//! The compact pill stays in charge of transients. The expanded view keeps
//! independent activities available without changing their priority on the bar.
use super::{quick, widgets, workspace::local, App, Beat, Extra, Tick};
use crate::{
    state::{Act, Menu, State, What},
    ui::{bytes, g, Ctx, Ui},
    views::{bar, home},
};
use smooth_core::{date::minutes, i18n::tr};
use smooth_platform::{
    calls::{self, Command, Control},
    downloads::{self, Partial},
    media::Cmd,
};
use std::time::{Duration, Instant};

pub const PANEL: What = What::Extra(Extra::Activities);

pub fn title() -> &'static str {
    local("Activities", "Activités")
}
pub fn button() -> (String, Act) {
    (title().into(), Act::Toggle(PANEL))
}

// Completed downloads come from the watcher and stay in memory only.
#[derive(Default)]
pub struct Recent(Vec<(Instant, String, u64)>);
impl Recent {
    const LIFETIME: Duration = Duration::from_secs(900);

    pub fn expire(&mut self) {
        self.0.retain(|(at, _, _)| at.elapsed() < Self::LIFETIME);
    }

    pub(crate) fn moved(&mut self, old: &str, new: &str) {
        for (_, path, _) in &mut self.0 {
            if path.eq_ignore_ascii_case(old) {
                new.clone_into(path);
            }
        }
    }

    pub fn add(&mut self, path: &str, size: u64) {
        self.0.retain(|(_, p, _)| !p.eq_ignore_ascii_case(path));
        self.0.insert(0, (Instant::now(), path.into(), size));
        self.0.truncate(3);
    }
}

#[derive(Default)]
pub struct Live {
    generation: u64,
    pub(crate) partials: Vec<Partial>,
    controls: Vec<Control>,
    confirm: Option<(Control, Instant)>,
    sending: Option<std::sync::Arc<()>>,
}
impl Live {
    pub fn clear(&mut self) {
        *self = Self { generation: self.generation.wrapping_add(1), ..Self::default() };
    }
    fn confirming(&self, c: &Control) -> bool {
        self.confirm.as_ref().is_some_and(|(previous, at)| previous == c && at.elapsed() < Duration::from_secs(5))
    }
}
pub enum Update {
    Files(u64, Vec<Partial>),
    Controls(u64, Vec<Control>),
    Sent(u64, bool),
}
fn visible_targets(st: &State) -> Vec<calls::Target> {
    st.wins.iter().filter(|w| !st.away.contains(&w.hwnd)).filter_map(calls::target).take(4).collect()
}
struct Row {
    icon: char,
    title: String,
    detail: String,
    act: Act,
}

fn rows(st: &State) -> Vec<Row> {
    let mut list = Vec::new();
    if st.extras.modes.private {
        return list;
    }
    let live = &st.extras.live;
    for c in &live.controls {
        let label = match c.command {
            Command::Answer => local("Answer", "Décrocher"),
            Command::HangUp => local("Hang up", "Raccrocher"),
        };
        let hint = if live.sending.is_some() {
            local("Request sent", "Demande envoyée")
        } else if live.confirming(c) {
            local("Click again to confirm", "Cliquez à nouveau pour confirmer")
        } else {
            local("Confirm in two clicks", "Confirmer en deux clics")
        };
        list.push(Row { icon: g::PHONE, title: format!("{} · {label}", c.target.app), detail: hint.into(), act: Act::Extra(super::Do::Call(c.clone())) });
    }
    let apps = &st.in_use.microphone;
    let call = apps.iter().find(|app| smooth_platform::audio::call_active(std::slice::from_ref(*app)));
    let mute = st.sound.quiet;
    if let Some(app) = call.or_else(|| apps.first()) {
        let (detail, act) = match mute {
            Some(true) => (local("Unmute microphones", "Réactiver les micros"), Act::Quiet(false)),
            Some(false) => (local("Mute microphones", "Couper les micros"), Act::Quiet(true)),
            None => (tr("Quick settings"), Act::Open(What::Quick(crate::state::Quick::Main))),
        };
        let label = if call.is_some() { local("Call app", "Appli d’appel") } else { local("Microphone in use", "Micro utilisé") };
        list.push(Row { icon: if mute == Some(true) { g::MIC_OFF } else { g::MIC }, title: format!("{label} · {}", st.app_name(app)), detail: detail.into(), act });
    } else if mute == Some(true) {
        list.push(Row { icon: g::MIC_OFF, title: local("Microphones muted", "Micros coupés").into(), detail: local("Unmute microphones", "Réactiver les micros").into(), act: Act::Quiet(false) });
    }
    if let Some(e) = st.events.iter().filter(|e| !e.all_day && e.end > st.now && e.start <= st.now + 600 && e.link.is_some()).min_by_key(|e| e.start) {
        if let Some(link) = &e.link {
            list.push(Row { icon: g::PHONE, title: e.title.clone(), detail: format!("{} · {}", tr("Join"), st.clock(minutes(e.start))), act: Act::Join(link.clone()) });
        }
    }
    if st.cfg.alerts.downloads && st.cfg.alerts.in_pill {
        for file in &live.partials {
            list.push(Row { icon: g::DOWNLOAD, title: file.name.clone(), detail: format!("{} · {}", local("Partial file", "Fichier en cours"), bytes(file.bytes)), act: Act::None });
        }
        for (_, path, n) in st.extras.downloads.0.iter().filter(|(at, _, _)| at.elapsed() < Recent::LIFETIME) {
            let Some(name) = std::path::Path::new(path).file_name() else { continue };
            list.push(Row {
                icon: g::DOWNLOAD,
                title: name.to_string_lossy().into_owned(),
                detail: format!("{} · {}", local("Show in folder", "Afficher dans le dossier"), bytes(*n)),
                act: Act::Reveal(path.clone()),
            });
        }
    }
    if !st.notes_denied && st.cfg.alerts.in_pill {
        for n in st.notes.iter().filter(|n| !st.mutes(n)).take(3) {
            list.push(Row { icon: g::BELL, title: if n.title.is_empty() { n.body.clone() } else { n.title.clone() }, detail: n.whole_sender().to_string(), act: Act::NoteOpen(n.id) });
        }
    }
    list
}

// Layout needs only the number of rows. Building Row here would also format
// labels and clone actions on every size and header pass.
fn row_count(st: &State) -> usize {
    if st.extras.modes.private {
        return 0;
    }
    let live = &st.extras.live;
    let mut count = live.controls.len();
    if !st.in_use.microphone.is_empty() || st.sound.quiet == Some(true) {
        count += 1;
    }
    if st.events.iter().any(|e| !e.all_day && e.end > st.now && e.start <= st.now + 600 && e.link.is_some()) {
        count += 1;
    }
    if st.cfg.alerts.downloads && st.cfg.alerts.in_pill {
        count += live.partials.len();
        count += st.extras.downloads.0.iter().filter(|(at, path, _)| at.elapsed() < Recent::LIFETIME && std::path::Path::new(path).file_name().is_some()).count();
    }
    if !st.notes_denied && st.cfg.alerts.in_pill {
        count += st.notes.iter().filter(|n| !st.mutes(n)).take(3).count();
    }
    count
}

const ROW: f32 = 58.0;
const MUSIC: f32 = 102.0;
fn content(st: &State, n: usize) -> f32 {
    (if st.music().is_some() { MUSIC } else { 0.0 } + n as f32 * ROW).max(92.0)
}
pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let h = content(st, row_count(st)) + 128.0;
    (412.0f32.min(ctx.w - 24.0), h.min(536.0).min((ctx.h - 106.0).max(208.0)))
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(16.0, 16.0);
    let mut top = a.cut_top(34.0);
    ui.icon_button(top.cut_right(32.0), g::CLOSE, tr("Close"), Act::Close);
    top.cut_right(4.0);
    ui.icon_button(top.cut_right(32.0), g::ISLANDS, widgets::title(), Act::Open(What::Menu(Menu::DesktopWidgets)));
    top.cut_right(4.0);
    ui.icon_button(top.cut_right(32.0), g::HOME, tr("Home"), Act::Open(What::Home));
    top.cut_left(6.0);
    ui.text(title(), top, 20.0, 600, c.text);
    a.cut_top(12.0);
    let mut foot = a.cut_bottom(38.0);
    a.cut_bottom(12.0);
    let mut shortcuts = quick::bar(st);
    if let Some((gear, settings, act)) = shortcuts.pop() {
        let (icon, label, action) = if let Some(row) = shortcuts.pop() {
            ui.icon_button(foot.cut_right(38.0), gear, &settings, act);
            foot.cut_right(6.0);
            row
        } else {
            (gear, settings, act)
        };
        ui.plate(foot, 12.0, c.well);
        ui.spot(foot, &label, 12.0, action).tip = Some(label.clone());
        ui.p.icon(icon, foot.cut_left(42.0), 16.0, c.accent);
        ui.p.icon(g::RIGHT, foot.cut_right(34.0), 11.0, c.dim);
        ui.text(&label, foot, 13.0, 600, c.text);
    }
    ui.out.body = Some((a, content(st, row_count(st)).max(a.h)));
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    let list = rows(st);
    if let Some(t) = st.music() {
        let mut block = a.cut_top(MUSIC);
        block.cut_bottom(8.0);
        ui.wash(block, 16.0, bar::music_color(st), 0.11);
        let mut b = block.inset(12.0, 10.0);
        let cover = b.cut_left(74.0).center(74.0, 74.0);
        if let Some(img) = &st.cover {
            ui.p.image(&img.1, cover, 12.0, 1.0)
        } else {
            ui.plate(cover, 12.0, c.well);
            ui.p.icon('\u{E8D6}', cover, 30.0, c.accent);
        }
        b.cut_left(14.0);
        let keys = b.cut_bottom(32.0);
        let top = b;
        ui.text(&t.title, b.cut_top(21.0), 14.5, 600, c.text);
        ui.text(&t.artist, b, 12.5, 400, c.dim);
        for r in [cover, top] {
            ui.spot(r, &t.title, 10.0, Act::Open(What::Player));
        }
        home::transport_keys(ui, keys, t.playing, t.can_prev.then_some(Cmd::Prev), Some(Cmd::Toggle), t.can_next.then_some(Cmd::Next));
    } else if list.is_empty() {
        ui.empty(a, g::BELL, local("All quiet", "Rien en cours"), local("New activities will appear here", "Les prochaines activités apparaîtront ici"));
        return;
    }
    for row in list {
        let mut line = a.cut_top(ROW);
        line.cut_bottom(4.0);
        let clickable = !matches!(row.act, Act::None);
        if clickable {
            ui.spot(line, &row.title, 12.0, row.act).detail = row.detail.clone();
        }
        let badge = line.cut_left(48.0).center(36.0, 36.0);
        ui.plate(badge, 12.0, c.well);
        ui.p.icon(row.icon, badge, 16.0, c.accent);
        line.cut_left(4.0);
        if clickable {
            ui.p.icon(g::RIGHT, line.cut_right(32.0), 11.0, c.dim);
        }
        line.cut_top(6.0);
        ui.text(&row.title, line.cut_top(21.0), 13.5, 600, c.text);
        ui.text(&row.detail, line.cut_top(19.0), 12.0, 400, c.dim);
    }
}

impl App {
    pub fn start_activities(&mut self) {
        self.after(Tick::Extra(Beat::PollDownloads), 50);
        self.after(Tick::Extra(Beat::PollCalls), 100);
    }
    fn live_panel(&self) -> bool {
        self.panel() == Some(&PANEL) && !self.st.extras.modes.private && !self.run.trial && !self.run.hands_off
    }
    pub(super) fn poll_activities(&mut self, calls_only: bool) {
        if !self.live_panel() {
            return;
        }
        let gen = self.st.extras.live.generation;
        let post = self.link.post(|u| crate::jobs::Msg::Extra(super::News::Live(u)));
        if calls_only {
            let targets = visible_targets(&self.st);
            if targets.is_empty() {
                self.update_activities(Update::Controls(gen, Vec::new()));
            } else {
                smooth_platform::util::thread("call-controls", move || {
                    post(Update::Controls(gen, targets.iter().filter_map(calls::discover).collect()));
                });
            }
        } else if self.st.cfg.alerts.downloads && self.st.cfg.alerts.in_pill {
            smooth_platform::util::thread("download-progress", move || post(Update::Files(gen, downloads::partials())));
        }
    }
    pub(super) fn update_activities(&mut self, update: Update) {
        if !self.live_panel() {
            return;
        }
        let live = &mut self.st.extras.live;
        match update {
            Update::Files(id, files) if id == live.generation && self.st.cfg.alerts.downloads && self.st.cfg.alerts.in_pill => {
                if live.partials != files {
                    live.partials = files;
                    self.dirty |= crate::views::topic::PILL;
                }
                self.after(Tick::Extra(Beat::PollDownloads), 1500);
            }
            Update::Controls(id, controls) if id == live.generation => {
                if live.controls != controls || live.confirm.as_ref().is_some_and(|(c, _)| !live.confirming(c)) {
                    live.controls = controls;
                    live.confirm = None;
                    self.dirty |= crate::views::topic::PILL;
                }
                self.after(Tick::Extra(Beat::PollCalls), 2000);
            }
            Update::Sent(id, ok) if id == live.generation => {
                live.sending = None;
                live.controls.clear();
                self.dirty |= crate::views::topic::PILL;
                if !ok {
                    self.say(title(), local("Control unavailable", "Commande indisponible"));
                }
            }
            _ => {}
        }
    }
    pub(super) fn call_action(&mut self, c: Control) {
        if !self.live_panel() || !visible_targets(&self.st).contains(&c.target) {
            return;
        }
        let live = &mut self.st.extras.live;
        if live.sending.is_some() || !live.controls.contains(&c) {
            return;
        }
        self.dirty |= crate::views::topic::PILL;
        if !live.confirming(&c) {
            live.confirm = Some((c, Instant::now()));
            self.arm_activities();
            return;
        }
        live.confirm = None;
        let valid = std::sync::Arc::downgrade(live.sending.insert(std::sync::Arc::new(())));
        let start = Instant::now();
        let gen = live.generation;
        let post = self.link.post(|u| crate::jobs::Msg::Extra(super::News::Live(u)));
        smooth_platform::util::thread("call-action", move || {
            let ok = calls::invoke(&c, || valid.upgrade().is_some() && start.elapsed() < Duration::from_secs(3));
            post(Update::Sent(gen, ok));
        });
    }
    pub fn arm_activities(&mut self) {
        self.later(Tick::Extra(Beat::FoldActivities), 8000);
    }
    pub fn over_activities(&self) -> bool {
        self.hover.is_some_and(|(win, slot, _)| self.screens.iter().any(|s| s.input == win && s.surface(slot).is_some_and(|f| f.what == PANEL)))
    }
    pub fn fold_activities(&mut self) {
        if self.panel() != Some(&PANEL) {
            return;
        }
        if self.over_activities() || self.shown.menu.is_some() || self.dropping || self.finger.is_some() || crate::win::captured() {
            self.arm_activities();
        } else {
            self.close(true);
        }
    }
}

pub fn pose(st: &mut State, what: &str) -> What {
    st.cfg.alerts.in_pill = true;
    st.cfg.alerts.downloads = true;
    st.cfg.pill.music = true;
    st.events.clear();
    st.notes.truncate(1);
    st.extras.downloads.add(r"C:\Demo\Opaline.pdf", 2_430_000);
    st.events.push(smooth_core::ics::Event {
        title: local("Team meeting", "Réunion d’équipe").into(),
        place: String::new(),
        start: st.now + 300,
        end: st.now + 1800,
        all_day: false,
        link: Some("https://example.org/".into()),
    });
    if let Some(n) = st.notes.first_mut() {
        n.title = local("New message", "Nouveau message").into();
        n.source = None;
    }
    if let Some(t) = st.track.as_mut() {
        t.title = local("Northern lights", "Aurore boréale").into();
        t.artist = "Opaline".into();
    }
    if what == "empty" {
        st.notes.clear();
        st.track = None;
        st.events.clear();
        st.extras.downloads = Recent::default();
    }
    if what == "private" {
        st.extras.modes.private = true;
    }
    if what == "full" {
        st.in_use.microphone.push("Teams.exe".into());
        st.sound.quiet = Some(false);
        st.extras.downloads.add(r"C:\Demo\Horizon.jpg", 820_000);
    }
    if what == "live" {
        st.track = None;
        st.events.clear();
        st.extras.live.partials.push(Partial { name: "Rivage.mp4".into(), bytes: 42_500_000 });
        st.extras.live.controls.push(Control { target: calls::Target { hwnd: 2, pid: 3, app: "Teams" }, command: Command::Answer, label: "Answer audio".into() });
    }
    PANEL
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        overlay,
        state::tests::track,
        ui::tests::{screen, state, Easel},
        views,
    };
    use smooth_core::config::Island;
    fn note(id: u32) -> smooth_platform::notify::Note {
        smooth_platform::notify::Note {
            id,
            app: "Mail".into(),
            aumid: "Mail".into(),
            title: id.to_string(),
            body: String::new(),
            at: 0,
            face: None,
            click: None,
            source: None,
            tray: None,
            asks: false,
        }
    }
    #[test]
    fn layout_row_count_matches_visible_rows() {
        let mut st = state();
        let check = |st: &State| assert_eq!(row_count(st), rows(st).len());
        check(&st);
        pose(&mut st, "full");
        st.notes.extend((1..=4).map(note));
        check(&st);
        st.cfg.alerts.muted.push("Mail".into());
        check(&st);
        st.events[0].start = st.now + 601;
        check(&st);
        st.cfg.alerts.downloads = false;
        check(&st);
        st.cfg.alerts.in_pill = false;
        check(&st);
        st.extras.modes.private = true;
        check(&st);

        let mut live = state();
        pose(&mut live, "live");
        check(&live);
        live.extras.downloads.add(r"C:\Demo\Finished.zip", 1_024);
        check(&live);
        live.extras.downloads.0[0].0 -= Duration::from_secs(901);
        check(&live);
    }
    #[test]
    fn live_items_are_temporary_and_partial_files_cannot_be_opened() {
        let mut st = state();
        pose(&mut st, "live");
        assert!(rows(&st).iter().any(|r| r.title == "Rivage.mp4" && matches!(r.act, Act::None)));
        let c = st.extras.live.controls[0].clone();
        assert!(!st.extras.live.confirming(&c));
        st.extras.live.confirm = Some((c.clone(), Instant::now()));
        assert!(st.extras.live.confirming(&c));
        let mut changed = c.clone();
        changed.target.pid += 1;
        assert!(!st.extras.live.confirming(&changed));
        st.extras.live.confirm = Some((c.clone(), Instant::now() - Duration::from_secs(6)));
        assert!(!st.extras.live.confirming(&c));
        st.cfg.alerts.downloads = false;
        assert!(!rows(&st).iter().any(|r| r.title == "Rivage.mp4"));
        st.extras.modes.private = true;
        assert!(rows(&st).is_empty());
        let old = st.extras.live.generation;
        st.extras.live.clear();
        assert_ne!(old, st.extras.live.generation);
        assert!(st.extras.live.controls.is_empty() && st.extras.live.partials.is_empty() && st.extras.live.confirm.is_none());
    }
    #[test]
    fn private_and_muted_sources_do_not_leak() {
        let mut st = state();
        st.notes.push(note(1));
        pose(&mut st, "full");
        assert!(rows(&st).iter().any(|r| matches!(r.act, Act::NoteOpen(1))));
        st.cfg.alerts.muted.push("Mail".into());
        assert!(!rows(&st).iter().any(|r| matches!(r.act, Act::NoteOpen(_))));
        st.extras.modes.private = true;
        assert!(rows(&st).is_empty() && views::sensitive(&PANEL));
        let out = Easel::new().draw(&st, screen(800.0), (280.0, 100.0), |ui| views::draw(ui, &PANEL));
        assert!(out.spots.iter().all(|s| !matches!(s.act, Act::NoteOpen(_) | Act::Join(_) | Act::Reveal(_))));
    }
    #[test]
    fn recent_files_are_bounded_expire_and_only_reveal() {
        let mut st = state();
        pose(&mut st, "empty");
        for i in [1, 2, 3, 4, 3] {
            st.extras.downloads.add(&format!(r"C:\Demo\{i}.exe"), i);
        }
        let list = rows(&st);
        assert_eq!(list.iter().map(|r| r.title.as_str()).collect::<Vec<_>>(), ["3.exe", "4.exe", "2.exe"]);
        assert!(list.iter().all(|r| matches!(r.act, Act::Reveal(_))));
        st.extras.downloads.moved(r"C:\Demo\3.exe", r"C:\Demo\Programs\3.exe");
        assert!(matches!(&rows(&st)[0].act, Act::Reveal(path) if path == r"C:\Demo\Programs\3.exe"));
        st.extras.downloads.0[1].0 -= Duration::from_secs(901);
        assert_eq!(rows(&st).len(), 2);
        st.extras.downloads.expire();
        assert_eq!(st.extras.downloads.0.len(), 2);
        st.cfg.alerts.downloads = false;
        assert!(rows(&st).is_empty());
    }
    #[test]
    fn meeting_links_follow_the_join_window_and_microphone_is_independent() {
        let mut st = state();
        pose(&mut st, "full");
        let joining = |st: &State| rows(st).iter().any(|r| matches!(r.act, Act::Join(_)));
        assert!(joining(&st));
        st.events[0].start = st.now + 601;
        assert!(!joining(&st));
        st.events[0].start = st.now - 1;
        st.events[0].end = st.now;
        assert!(!joining(&st));
        st.in_use.microphone.insert(0, "Recorder.exe".into());
        assert!(rows(&st)[0].title.to_lowercase().contains("teams"));
        assert!(matches!(rows(&st)[0].act, Act::Quiet(true)));
        st.sound.quiet = Some(true);
        st.in_use.microphone.clear();
        assert!(matches!(rows(&st)[0].act, Act::Quiet(false)));
    }
    #[test]
    fn capsule_owns_the_pill_and_scrolls_with_controls_on_short_screens() {
        let d = Easel::new();
        let mut st = state();
        let ctx = screen(380.0);
        st.notes.push(note(4));
        pose(&mut st, "full");
        st.track = Some(track("player", true));
        let size = size(&st, ctx);
        assert_eq!(overlay::panel_owner(&PANEL), Some(Island::Pill));
        assert!(!overlay::in_the_middle(&PANEL));
        let head = d.draw(&st, ctx, size, draw);
        let (r, h) = head.body.unwrap();
        assert!(h > r.h && size.1 <= ctx.h - 90.0);
        assert!(head.spots.iter().any(|s| matches!(s.act, Act::Open(What::Home))));
        assert!(head.spots.iter().any(|s| matches!(s.act, Act::Open(What::Menu(Menu::QuickAction(_))))));
        let list = d.draw(&st, ctx, (r.w, h), body);
        assert!(list.spots.iter().any(|s| matches!(s.act, Act::Media(Cmd::Toggle))));
        assert!(list.spots.iter().any(|s| matches!(s.act, Act::NoteOpen(4))));
        assert!(list.spots.iter().all(|s| s.r.y >= 0.0 && s.r.y + s.r.h <= h));
    }
    #[test]
    fn music_player_cover_and_classic_pill_clicks() {
        let d = Easel::new();
        let mut st = state();
        let pill = |st: &State| d.draw(st, screen(720.0), (260.0, 46.0), |ui| bar::draw(ui, Island::Pill));
        let has = |st: &State| pill(st).spots.iter().any(|s| matches!(&s.act,Act::Toggle(w) if *w==PANEL));
        assert!(has(&st));
        st.track = Some(track("player", true));
        st.cfg.pill.player = true;
        assert!(has(&st));
        assert!(pill(&st).spots.iter().any(|s| matches!(s.act, Act::Toggle(What::Player))));
        st.extras.kept.classic_pill = true;
        assert!(!has(&st));
        st.track = None;
        assert!(pill(&st).spots.iter().any(|s| matches!(s.act, Act::Toggle(What::Home))));
        st.extras.kept.classic_pill = false;
        st.extras.modes.private = true;
        assert!(!has(&st));
    }
}
