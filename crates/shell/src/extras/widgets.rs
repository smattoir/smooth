//! Opt-in desktop cards. They read the same snapshots as the bar.
use super::{activities, workspace::local, App, At, Do, Extra};
use crate::{
    state::{Act, Menu, Page, State, What},
    ui::{g, Ui},
    views::{bar, home, topic, widgets::sky_name},
};
use smooth_core::{
    config::Island,
    date::minutes,
    i18n::{capital, tr},
    rect,
};
use smooth_extras::kept::{Placement, Widget};
use smooth_platform::media::Cmd;

const ALL: [Widget; 4] = [Widget::Clock, Widget::Weather, Widget::Music, Widget::System];
pub fn title() -> &'static str {
    local("Desktop widgets", "Widgets de bureau")
}
pub fn name(k: Widget) -> &'static str {
    match k {
        Widget::Clock => tr("Clock"),
        Widget::Weather => tr("Weather"),
        Widget::Music => local("Music", "Musique"),
        Widget::System => local("PC usage", "Statistiques PC"),
    }
}
pub fn size(_: Widget) -> (f32, f32) {
    (276.0, 126.0)
}
pub fn topics(k: Widget) -> u32 {
    match k {
        Widget::Clock => topic::CLOCK,
        Widget::Weather => topic::WEATHER,
        Widget::Music => topic::MEDIA | topic::ICONS,
        Widget::System => topic::CPU | topic::MEMORY | topic::GPU,
    }
}
// Give each kind a stable slot so toggling one never moves another.
// When the work area is short (often at high DPI), wrap into columns.
fn start(k: Widget, screen: String, room: (f32, f32)) -> Placement {
    let i = ALL.iter().position(|&item| item == k).unwrap();
    let (w, h) = size(k);
    let rows = if room.1 >= 4.0 * h + 36.0 {
        4
    } else if room.1 >= 2.0 * h + 12.0 {
        2
    } else {
        1
    };
    let axis = |index: usize, count: usize, span: f32, item: f32| {
        let free = (span - item).max(0.0);
        let step = item + 12.0;
        let padding = ((free - (count - 1) as f32 * step) * 0.5).clamp(0.0, 16.0);
        ((padding + index as f32 * step) / free.max(1.0)).min(1.0)
    };
    Placement { screen, x: 1.0 - axis(i / rows, ALL.len() / rows, room.0, w), y: axis(i % rows, rows, room.1, h) }
}

#[derive(Clone, Debug)]
pub enum Step {
    Toggle(Widget),
    Lock,
    Reset,
    Classic,
}
pub fn menu(st: &State) -> Vec<(char, &'static str, Act)> {
    let prefs = &st.extras.kept;
    let cmd = |s| Act::Extra(Do::Widget(s));
    let mut list = Vec::new();
    if !st.extras.modes.private {
        list.push((g::ISLANDS, activities::title(), Act::Open(activities::PANEL)));
    }
    list.push((if prefs.classic_pill { g::ADD } else { g::CHECK }, local("Open activities on click", "Activités au clic sur la capsule"), cmd(Step::Classic)));
    for k in ALL {
        let icon = if prefs.widgets.contains_key(&k) { g::CHECK } else { g::ADD };
        list.push((icon, name(k), cmd(Step::Toggle(k))));
    }
    if !prefs.widgets.is_empty() {
        list.push((if prefs.widgets_locked { g::CHECK } else { g::LOCK }, local("Lock positions", "Verrouiller les positions"), cmd(Step::Lock)));
        list.push((g::RESTART, local("Arrange on this screen", "Ranger sur cet écran"), cmd(Step::Reset)));
    }
    list
}

impl App {
    pub fn widget_action(&mut self, s: Step, at: At) {
        let Some(screen) = self.screens.iter().find(|s| s.m.id == at.monitor) else { return };
        let room = crate::overlay::desktop::room(screen);
        let m = crate::overlay::desktop::screen_key(&self.st.displays, at.monitor, &screen.m.name);
        let prefs = &mut self.st.extras.kept;
        match s {
            Step::Toggle(k) => {
                if prefs.widgets.remove(&k).is_none() {
                    prefs.widgets.insert(k, start(k, m, room));
                }
            }
            Step::Classic => prefs.classic_pill ^= true,
            Step::Lock => prefs.widgets_locked ^= true,
            Step::Reset => {
                for (&k, p) in &mut prefs.widgets {
                    *p = start(k, m.clone(), room);
                }
            }
        }
        self.keep_extras();
        self.dirty |= topic::VIEW | topic::PILL;
        self.open_menu(What::Menu(Menu::DesktopWidgets), at.monitor, at.x, at.y);
    }
}

pub fn draw(ui: &mut Ui, k: Widget) {
    let (st, c) = (ui.st, ui.c);
    let all = ui.p.area();
    let mut a = all.inset(18.0, 15.0);
    let open = match k {
        Widget::Clock => What::Calendar,
        Widget::Weather if st.weather.is_none() => What::Settings(Page::Feeds),
        Widget::Weather => What::Weather,
        Widget::Music if st.music().is_some() => What::Player,
        Widget::Music => activities::PANEL,
        Widget::System => What::Widget(Island::Cpu),
    };
    ui.spot(all, name(k), 22.0, Act::Open(open));
    match k {
        Widget::Clock => {
            let time = st.clock(minutes(st.now));
            let sz = 50.0_f32.min(50.0 * a.w / ui.p.measure(&time, 50.0, 600).max(1.0));
            ui.center(&time, a.cut_top(65.0), sz, 600, c.text);
            ui.center(&capital(&st.long_date(st.today())), a, 14.0, 500, c.accent);
        }
        Widget::Weather => {
            let Some(w) = &st.weather else {
                let message = if st.cfg.weather.town.is_none() { local("Choose a town", "Choisir une ville") } else { local("Forecast unavailable", "Prévisions indisponibles") };
                ui.empty(all, g::SUN, name(k), message);
                return;
            };
            let mut line = a.cut_top(22.0);
            ui.p.icon('\u{E81D}', line.cut_left(18.0), 14.0, c.accent);
            line.cut_left(6.0);
            ui.text(st.cfg.weather.town.as_ref().map_or(name(k), |t| &t.name), line, 14.0, 600, c.text);
            a.cut_top(4.0);
            ui.center(bar::sky_glyph(w.sky, w.day), a.cut_right(74.0), 42.0, 400, c.accent);
            ui.text(&bar::degrees(st, w.temp), a.cut_top(47.0), 37.0, 600, c.text);
            ui.text(sky_name(w.sky), a, 13.0, 400, c.dim);
        }
        Widget::Music => {
            let Some(t) = st.music() else {
                ui.empty(all, '\u{E8D6}', name(k), local("Nothing playing", "Aucune lecture en cours"));
                return;
            };
            let cover = a.cut_left(82.0).center(82.0, 82.0);
            if let Some(img) = &st.cover {
                ui.p.image(&img.1, cover, 14.0, 1.0)
            } else {
                ui.wash(cover, 14.0, c.accent, 0.12);
                ui.p.icon('\u{E8D6}', cover, 30.0, c.accent);
            }
            a.cut_left(14.0);
            a.cut_top(4.0);
            ui.text(&t.title, a.cut_top(23.0), 15.0, 600, c.text);
            ui.text(&t.artist, a.cut_top(20.0), 12.5, 400, c.dim);
            a.cut_top(8.0);
            home::transport_keys(ui, a, t.playing, t.can_prev.then_some(Cmd::Prev), Some(Cmd::Toggle), t.can_next.then_some(Cmd::Next));
        }
        Widget::System => {
            let s = &st.stats;
            let mem = (s.mem_total != 0).then(|| s.mem_used as f32 / s.mem_total as f32);
            for (label, v) in [("CPU", st.cpu.back().copied()), ("RAM", mem), ("GPU", s.gpus.first().map(|g| g.load))] {
                let mut row = a.cut_top(32.0);
                ui.text(label, row.cut_left(43.0), 12.5, 600, c.text);
                let value = v.map_or_else(|| "—".into(), |f| format!("{:.0} %", 100.0 * f));
                ui.right(&value, row.cut_right(54.0), 12.5, 500, c.text);
                let track = row.center(row.w, 6.0);
                ui.p.fill(track, 3.0, c.track);
                if let Some(f) = v.filter(|n| *n > 0.0) {
                    ui.p.fill(rect(track.x, track.y, (track.w * f.min(1.0)).max(4.0), track.h), 3.0, c.accent);
                }
            }
        }
    }
}

pub fn pose(st: &mut State, what: &str) -> Option<What> {
    let k = match what {
        "clock" => Widget::Clock,
        "weather" => Widget::Weather,
        "town" => {
            st.weather = None;
            st.cfg.weather.town = None;
            Widget::Weather
        }
        "music" | "silent" => {
            st.cfg.pill.music = true;
            if what == "silent" {
                st.track = None;
            } else if let Some(t) = st.track.as_mut() {
                t.title = local("Northern lights", "Aurore boréale").into();
                t.artist = "Opaline".into();
            }
            Widget::Music
        }
        "system" => {
            st.cpu.push_back(st.stats.cpu);
            Widget::System
        }
        "menu" => {
            for k in ALL {
                st.extras.kept.widgets.insert(k, start(k, String::new(), (1280.0, 720.0)));
            }
            return Some(What::Menu(Menu::DesktopWidgets));
        }
        _ => return None,
    };
    Some(What::Extra(Extra::Desktop(k)))
}

#[test]
fn automatic_layout_fits_short_and_high_dpi_work_areas() {
    for room in [(1920.0, 1000.0), (960.0, 500.0), (800.0, 432.0), (564.0, 264.0), (480.0, 540.0), (1200.0, 240.0)] {
        let (w, h) = size(Widget::Clock);
        let pts = ALL.map(|k| {
            let p = start(k, String::new(), room);
            (p.x * (room.0 - w), p.y * (room.1 - h))
        });
        for (i, &(x, y)) in pts.iter().enumerate() {
            assert!(x >= 0.0 && y >= 0.0 && x + w <= room.0 && y + h <= room.1);
            assert!(pts[..i].iter().all(|&(left, top)| (x - left).abs() >= w || (y - top).abs() >= h));
        }
    }
}
