//! Desktop Scenes. A trial is scoped to drawing: jobs, config writes and Windows
//! personalization only ever see the committed settings.
use super::{
    community, themes,
    workspace::{self, local},
    App, Beat, Do, Extra,
};
use crate::{
    app::Tick,
    overlay::studio,
    state::{Act, State, What},
    ui::{g, Ctx, Kind, Ui},
    views::topic,
};
use smooth_core::{
    color::{Color, Palette},
    config::{Config, Theme},
    Rect,
};
use smooth_extras::{
    kept::{
        scene::{self, Slot, SLOTS},
        Effect, Scene, Yours,
    },
    walls::Pick,
};

const PANEL: What = What::Extra(Extra::Scenes);
pub fn title() -> &'static str {
    local("Desktop scenes", "Scènes de bureau")
}
pub fn size(ctx: Ctx) -> (f32, f32) {
    (704f32.min(ctx.w - 24.), 478f32.min(ctx.h - 24.))
}
#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Library,
    Studio,
    Hub,
    Catalog,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Tab(Tab),
    Pick(u8),
    Page(u8),
    Save,
    Delete,
    Hour(i8),
    Mode,
    Workspace,
    Refresh,
    Copy,
    Import,
    Install,
    Try,
    Apply,
    Cancel,
    Effect(Effect),
    Reactive,
    Dim,
    Remove,
}
pub fn act(step: Step) -> Act {
    Act::Extra(Do::Scene(step))
}

#[derive(Default)]
pub struct Session {
    tab: Tab,
    slot: u8,
    hub: u8,
    online: u8,
    catalog: community::Catalog,
    pub trial: Option<Scene>,
    pending_hover: Option<Scene>,
    hover: Option<Scene>,
    pub painted: Option<Scene>,
    confirm: Option<Step>,
    due: Option<u8>,
    pub notice: &'static str,
    pub paused: bool,
    pub game: bool,
}
impl Session {
    pub fn preview(&self) -> Option<&Scene> {
        self.trial.as_ref().or(self.hover.as_ref())
    }
    fn clear_hover(&mut self) {
        self.pending_hover = None;
        self.hover = None;
    }
    pub fn dismiss(&mut self) {
        self.clear_hover();
        self.trial = None;
        self.confirm = None;
        self.notice = "";
    }
    fn selected(&self) -> u8 {
        match self.tab {
            Tab::Catalog => self.online,
            Tab::Hub => self.hub,
            _ => self.slot,
        }
    }
    fn accept_catalog(&mut self, list: Option<Vec<community::Entry>>) -> bool {
        self.catalog.busy = false;
        let updated = self.catalog.replace(list, &mut self.online);
        if self.tab == Tab::Catalog && self.trial.is_none() {
            self.clear_hover();
            self.notice = if updated { local("Catalog updated", "Catalogue à jour") } else { local("Offline · collection retained", "Hors ligne · collection conservée") };
        }
        updated
    }
}
fn current(st: &State) -> Scene {
    let k = &st.extras.kept;
    Scene { theme: Yours::of(&st.cfg), effect: k.effect, reactive: k.reactive, dim: k.dim, smart: k.match_before.is_some(), wall: None }
}
fn set_theme(c: &mut Config, s: &Scene) {
    s.theme.clone().put(c);
    if s.smart {
        c.look.accent.clear();
        c.extras.second.clear();
    }
}
fn palette(st: &State, c: &Config) -> (bool, Color) {
    let dark = match c.look.theme {
        Theme::Auto => st.look.dark,
        Theme::Light => false,
        Theme::Dark => true,
    };
    let accent = match c.look.accent.as_str() {
        "windows" => st.look.accent.map(|a| smooth_core::color::readable(smooth_core::color::rgb(a))),
        s => Color::parse(s).map(|a| if dark { smooth_core::color::readable(a) } else { a }),
    };
    (dark, accent.unwrap_or(st.accent))
}
pub struct Snapshot(Scene, Palette);
pub fn enter(st: &mut State) -> Option<Snapshot> {
    let s = st.extras.scenes.preview().cloned()?;
    let old = Snapshot(current(st), st.pal);
    set_theme(&mut st.cfg, &s);
    let (dark, accent) = palette(st, &st.cfg);
    st.colour(dark, accent);
    let k = &mut st.extras.kept;
    (k.effect, k.reactive, k.dim) = (s.effect, s.reactive, s.dim);
    Some(old)
}
pub fn leave(st: &mut State, snapshot: Option<Snapshot>) {
    if let Some(Snapshot(old, pal)) = snapshot {
        old.theme.put(&mut st.cfg);
        st.pal = pal;
        let k = &mut st.extras.kept;
        (k.effect, k.reactive, k.dim) = (old.effect, old.reactive, old.dim);
    }
}
pub fn paused(st: &State, lit: bool, game: bool, calm: bool) -> bool {
    !lit || game || st.extras.scenes.game || st.battery.is_some_and(|b| !b.plugged) || st.saving() || !st.moves() || st.extras.modes.private || st.contrast.is_some() || calm
}
pub fn reactive(st: &State) -> bool {
    !st.extras.scenes.paused && st.extras.scenes.preview().map_or(st.extras.kept.reactive, |s| s.reactive)
}
fn catalog(st: &State, n: u8) -> Option<Scene> {
    let (i, effect) = match n {
        0 => (2, Effect::Particles),
        1 => (3, Effect::Rain),
        2 => (7, Effect::Snow),
        3 => (4, Effect::Parallax),
        _ => return st.extras.kept.community.get(n as usize - 4).cloned(),
    };
    let mut c = Config::default();
    themes::ALL[i].put(&mut c);
    Some(Scene { theme: Yours::of(&c), effect, ..Default::default() })
}
fn chosen(st: &State, n: u8) -> Option<Scene> {
    match st.extras.scenes.tab {
        Tab::Catalog => st.extras.scenes.catalog.entries().get(n as usize).map(|e| e.scene.clone()),
        Tab::Hub => catalog(st, n),
        _ => st.extras.kept.library.get(&n).map(|x| x.scene.clone()),
    }
}
const MAX_SHARED: usize = 32;
fn pack(s: &str) -> Option<Vec<Scene>> {
    if s.len() > 8192 {
        return None;
    }
    let mut items = Vec::new();
    for line in s.lines().map(str::trim).filter(|x| !x.is_empty()) {
        if items.len() >= MAX_SHARED {
            return None;
        }
        let scene = Scene::read(line)?;
        if !items.contains(&scene) {
            items.push(scene)
        }
    }
    (!items.is_empty()).then_some(items)
}
fn next_hour(hour: Option<u8>, dir: i8) -> Option<u8> {
    let n = (hour.unwrap_or(24).min(24) as i16 + dir as i16).rem_euclid(25) as u8;
    (n < 24).then_some(n)
}
fn next_workspace(saved: impl Iterator<Item = u8>, current: Option<u8>) -> Option<u8> {
    saved.filter(|&n| n < 8 && current.is_none_or(|old| n > old)).min()
}
pub(super) fn scheduled(st: &State) -> Option<u8> {
    scene::due(&st.extras.kept.library, st.extras.modes.active, (smooth_core::date::minutes(st.now) / 60) as u8)
}
fn hover_target(st: &State, action: &Act) -> Option<Scene> {
    let session = &st.extras.scenes;
    if session.trial.is_some() || session.confirm.is_some() || st.extras.modes.private || st.contrast.is_some() {
        return None;
    }
    let theme = match action {
        Act::Extra(Do::Scene(Step::Pick(n))) => return chosen(st, *n),
        Act::Extra(Do::Themes(themes::Step::Wear(Some(i)))) => {
            let mut cfg = st.cfg.clone();
            themes::ALL.get(*i)?.put(&mut cfg);
            Yours::of(&cfg)
        }
        Act::Extra(Do::Themes(themes::Step::Shared)) => st.extras.kept.shared.clone()?,
        Act::Extra(Do::Themes(themes::Step::Wear(None))) => st.extras.kept.yours.clone()?,
        _ => return None,
    };
    Some(Scene { theme, smart: false, ..current(st) })
}
impl App {
    pub(super) fn community_ready(&mut self, list: Option<Vec<community::Entry>>) {
        self.st.extras.scenes.accept_catalog(list);
        if self.panel() == Some(&PANEL) && !self.st.extras.modes.private {
            self.dirty = topic::ALL;
        }
    }
    pub(super) fn hover_scene(&mut self, action: Option<&Act>) {
        let tick = Tick::Extra(Beat::HoverScene);
        let session = &mut self.st.extras.scenes;
        if session.hover.is_some() {
            self.dirty = topic::ALL;
        }
        session.clear_hover();
        self.cancel(tick);
        if let Some(s) = action.and_then(|a| hover_target(&self.st, a)) {
            self.st.extras.scenes.pending_hover = Some(s);
            self.after(tick, 180);
        }
    }
    pub(super) fn show_hover_scene(&mut self) {
        if !matches!(self.panel(), Some(What::Extra(Extra::Themes | Extra::Scenes))) || self.st.extras.modes.private || self.st.contrast.is_some() {
            self.st.extras.scenes.clear_hover();
            return;
        }
        let session = &mut self.st.extras.scenes;
        if let Some(s) = session.pending_hover.take().filter(|_| session.trial.is_none()) {
            session.hover = Some(s);
            self.dirty = topic::ALL;
        }
    }
    pub fn try_theme(&mut self, theme: Yours) {
        self.st.extras.scenes.clear_hover();
        let s = Scene { theme, smart: false, ..current(&self.st) };
        self.st.extras.scenes.trial = Some(s);
        self.dirty = topic::ALL;
    }
    pub(super) fn commit_scene(&mut self, s: Scene, layout: Option<u8>) {
        self.keep_yours();
        let k = &mut self.st.extras.kept;
        if s.smart {
            k.match_before.get_or_insert_with(|| (self.st.cfg.look.accent.clone(), self.st.cfg.extras.second.clone()));
        } else {
            k.match_before = None;
        }
        (k.effect, k.reactive, k.dim) = (s.effect, s.reactive, s.dim);
        self.keep_extras();
        self.set(|c| set_theme(c, &s));
        self.st.extras.scenes.notice = local("Applied", "Appliquée");
        self.dirty = topic::ALL;
        if let Some(i) = layout.filter(|n| *n < 8 && self.st.extras.kept.workspaces.contains_key(n)) {
            if !self.run.trial && !self.run.hands_off && !self.st.extras.modes.private {
                self.workspace(workspace::Step::Restore(i, false));
            }
        }
    }
    fn apply_scene(&mut self, s: Scene, slot: Option<u8>, layout: Option<u8>) {
        if let Some(id) = s.wall.as_deref().filter(|id| scene::public_picture(id)) {
            self.queue_scene(Pick::Picture(id.to_owned()), s, slot, layout);
        } else {
            self.st.extras.walls.cancel_pending_scene();
            self.commit_scene(s, layout);
        }
    }
    pub fn mind_scenes(&mut self, lit: bool) {
        let tick = Tick::Extra(Beat::Parallax);
        if lit && self.extras.studio.active_parallax() {
            if !self.waiting(tick) {
                self.after(tick, 50)
            }
        } else if self.waiting(tick) {
            self.cancel(tick)
        }
        if !lit || self.run.trial || self.run.hands_off || self.st.extras.modes.private || self.st.extras.scenes.preview().is_some() {
            return;
        }
        let due = scheduled(&self.st);
        if self.st.extras.scenes.due != due {
            self.st.extras.scenes.due = due;
            if let Some(slot) = due.and_then(|n| self.st.extras.kept.library.get(&n)) {
                self.apply_scene(slot.scene.clone(), due, None);
            }
        }
    }
    pub fn scene_step(&mut self, step: Step) {
        if self.run.hands_off || self.st.extras.modes.private {
            return;
        }
        let picker = self.panel() == Some(&What::Extra(Extra::Themes));
        if self.panel() != Some(&PANEL) && !(picker && matches!(step, Step::Apply | Step::Cancel)) {
            return;
        }
        let mut persist = false;
        let session = &mut self.st.extras.scenes;
        session.clear_hover();
        let (n, tab) = (session.selected(), session.tab);
        let confirmed = session.confirm.take().is_some_and(|x| x == step);
        session.notice = "";
        self.dirty = topic::ALL;
        match step {
            Step::Cancel => session.dismiss(),
            Step::Apply => {
                if let Some(s) = session.trial.take() {
                    let layout = self.st.extras.kept.library.get(&n).filter(|x| !picker && tab == Tab::Library && x.scene == s).and_then(|x| x.workspace);
                    self.apply_scene(s, None, layout)
                }
            }
            Step::Tab(t) => {
                session.dismiss();
                session.tab = t;
            }
            Step::Refresh if tab == Tab::Catalog && !session.catalog.busy && !self.run.trial && session.trial.is_none() => {
                session.catalog.busy = true;
                let post = self.link.post(|list| crate::jobs::Msg::Extra(super::News::Community(list)));
                std::thread::spawn(move || post(community::fetch()));
            }
            Step::Pick(i) | Step::Page(i) => {
                session.dismiss();
                if tab == Tab::Catalog && (i as usize) < session.catalog.entries().len() {
                    session.online = i
                } else if tab == Tab::Hub && (i as usize) < 4 + self.st.extras.kept.community.len() {
                    session.hub = i
                } else if tab == Tab::Library && i < SLOTS {
                    session.slot = i
                }
            }
            Step::Try => {
                if let Some(s) = chosen(&self.st, n) {
                    if let Some(id) = &s.wall {
                        if !self.run.trial && !self.st.extras.modes.private && !self.st.extras.walls.small.contains_key(&Pick::Picture(id.clone())) {
                            smooth_extras::walls::preview_scene(self.post_walls(), id.clone());
                        }
                    }
                    self.st.extras.scenes.trial = Some(s);
                }
            }
            Step::Save | Step::Delete if tab == Tab::Library => {
                if !confirmed && self.st.extras.kept.library.contains_key(&n) {
                    session.confirm = Some(step);
                    return;
                }
                if step == Step::Delete {
                    self.st.extras.kept.library.remove(&n);
                } else {
                    let mut s = current(&self.st);
                    if let Pick::Picture(id) = smooth_extras::walls::current_picture() {
                        if scene::public_picture(&id) {
                            s.wall = Some(id)
                        }
                    }
                    self.st.extras.scenes.notice = if s.wall.is_some() {
                        local("Scene saved with wallpaper", "Scène et fond enregistrés")
                    } else {
                        local("Saved without a shareable wallpaper", "Enregistrée sans fond partageable")
                    };
                    self.st.extras.kept.library.entry(n).or_default().scene = s;
                }
                persist = true;
            }
            Step::Workspace if tab == Tab::Library => {
                let k = &mut self.st.extras.kept;
                if let Some(slot) = k.library.get_mut(&n) {
                    slot.workspace = next_workspace(k.workspaces.keys().copied(), slot.workspace);
                    session.notice = if k.workspaces.is_empty() {
                        local("Save a workspace first", "Enregistrez d’abord un espace de travail")
                    } else if slot.workspace.is_some() {
                        local("Apply will reposition open windows only", "Appliquer replacera les fenêtres ouvertes")
                    } else {
                        local("Window positions unchanged", "Les fenêtres garderont leur position")
                    };
                    persist = true;
                }
            }
            Step::Mode | Step::Hour(_) if tab == Tab::Library => {
                if let Some(slot) = self.st.extras.kept.library.get_mut(&n) {
                    match step {
                        Step::Hour(d) => slot.hour = next_hour(slot.hour, d),
                        _ => {
                            slot.mode = match slot.mode {
                                None => Some(0),
                                Some(m) if m < 3 => Some(m + 1),
                                _ => None,
                            }
                        }
                    }
                    // Configuring a trigger must not apply each intermediate choice.
                    self.st.extras.scenes.due = scheduled(&self.st);
                    persist = true;
                }
            }
            Step::Copy => {
                if let Some(s) = chosen(&self.st, n) {
                    let ok = self.copy(&s.code(self.st.pal.accent));
                    self.st.extras.scenes.notice = if ok { local("Scene code copied", "Code de scène copié") } else { local("Copy failed", "Échec de la copie") };
                }
            }
            Step::Import if tab == Tab::Hub => {
                let Some(items) = self.pasted().and_then(|s| pack(&s)) else {
                    self.st.extras.scenes.notice = local("Invalid codes · one per line", "Codes invalides · un par ligne");
                    return;
                };
                let k = &mut self.st.extras.kept;
                let mut merged = k.community.clone();
                let mut first = None;
                for item in items {
                    let i = merged.iter().position(|s| s == &item).unwrap_or_else(|| {
                        merged.push(item);
                        merged.len() - 1
                    });
                    first.get_or_insert(i);
                }
                if merged.len() > MAX_SHARED {
                    self.st.extras.scenes.notice = local("Collection full", "Collection pleine");
                    return;
                }
                k.community = merged;
                self.st.extras.scenes.hub = 4 + first.unwrap_or(0) as u8;
                self.st.extras.scenes.notice = local("Added to the gallery", "Ajout à la galerie réussi");
                persist = true;
            }
            Step::Remove if tab == Tab::Hub && n >= 4 && (n as usize - 4) < self.st.extras.kept.community.len() => {
                if !confirmed {
                    session.confirm = Some(step);
                    return;
                }
                self.st.extras.kept.community.remove(n as usize - 4);
                session.hub = n - 1;
                persist = true;
            }
            Step::Install if matches!(tab, Tab::Hub | Tab::Catalog) => {
                // A refresh may replace the selected catalog row during a trial.
                // A queued Install action must use the scene actually previewed.
                let Some(s) = self.st.extras.scenes.trial.clone().or_else(|| chosen(&self.st, n)) else { return };
                let k = &mut self.st.extras.kept;
                let index = k.library.iter().find(|(_, slot)| slot.scene == s).map(|(&i, _)| i).or_else(|| (0..SLOTS).find(|i| !k.library.contains_key(i)));
                let session = &mut self.st.extras.scenes;
                let Some(i) = index else {
                    session.notice = local("Free a slot first", "Libérez un emplacement");
                    return;
                };
                k.library.entry(i).or_insert(Slot { scene: s, ..Default::default() });
                session.dismiss();
                session.tab = Tab::Library;
                session.slot = i;
                session.notice = local("Ready in your library", "Disponible dans vos scènes");
                persist = true;
            }
            Step::Effect(_) | Step::Reactive | Step::Dim if tab == Tab::Studio => {
                let k = &mut self.st.extras.kept;
                match step {
                    Step::Effect(e) => k.effect = e,
                    Step::Reactive => k.reactive ^= true,
                    _ => k.dim ^= true,
                }
                persist = true;
            }
            _ => {}
        }
        if persist {
            self.keep_extras()
        }
    }
}

fn effect_name(e: Effect) -> &'static str {
    match e {
        Effect::Off => local("Still", "Fixe"),
        Effect::Rain => local("Rain", "Pluie"),
        Effect::Snow => local("Snow", "Neige"),
        Effect::Particles => local("Particles", "Particules"),
        Effect::Parallax => local("Parallax", "Parallaxe"),
    }
}
fn button(ui: &mut Ui, a: &mut Rect, width: f32, label: &str, step: Step, primary: bool) {
    ui.button(a.cut_right(width), None, label, if primary { Kind::Primary } else { Kind::Normal }, act(step));
    a.cut_right(8.);
}
pub fn trial_buttons(ui: &mut Ui, mut a: Rect) {
    button(ui, &mut a, 110., local("Apply", "Appliquer"), Step::Apply, true);
    button(ui, &mut a, 100., local("Cancel", "Annuler"), Step::Cancel, false);
    let text = if ui.st.extras.scenes.trial.as_ref().is_some_and(|s| s.wall.is_some()) {
        local("Preview · wallpaper changes on Apply", "Aperçu · le fond changera à la validation")
    } else {
        local("Live preview · close to cancel", "Aperçu sur le bureau · fermez pour annuler")
    };
    ui.text(text, a, 13., 600, ui.c.text);
}
fn sample(ui: &mut Ui, r: Rect, s: &Scene) {
    let st = ui.st;
    let mut c = st.cfg.clone();
    set_theme(&mut c, s);
    let (dark, accent) = palette(st, &c);
    let mut p = Palette::new(dark, accent, c.look.tint);
    themes::shine(&c, &mut p);
    let second = Color::parse(&c.extras.second).unwrap_or(p.accent);
    let base = p.solid.mix(Color::BLACK, 0.22);
    ui.p.fill_gradient(r, 12., &[(0., base.mix(p.accent, 0.45)), (0.55, base), (1., base.mix(second, 0.6))], true);
    if let Some(file) = s.wall.as_ref().and_then(|id| st.extras.walls.small.get(&Pick::Picture(id.clone()))) {
        if let Some(image) = st.icon(&format!("{}{file}", super::walls::PICTURES)) {
            ui.p.image(&image, r, 12., 1.);
        }
    }
    studio::preview(ui.p, r.inset(12., 14.), s.effect, 0.6);
    let bar = r.center((r.w * 0.76).min(260.), 30.);
    let radius = 15. * c.extras.material.rounding();
    ui.p.fill(bar, radius, p.solid);
    themes::finish(c.extras.material, &p).preview(ui.p, bar, radius, &p, 0.5);
    ui.p.stroke(bar, radius, 1., p.rim.0);
    let mut row = bar.inset(10., 0.);
    ui.p.icon(g::BRUSH, row.cut_left(18.), 13., p.accent);
    ui.p.icon(g::PICTURE, row.cut_right(18.), 13., p.text);
    ui.p.fill(row.center((row.w - 8.).max(4.), 5.), 2.5, p.accent.alpha(0.65));
}
fn studio_page(ui: &mut Ui, mut a: Rect) {
    let k = &ui.st.extras.kept;
    let mut options = a.cut_bottom(112.);
    a.cut_bottom(16.);
    let choices: Vec<_> = Effect::ALL.into_iter().map(|e| (effect_name(e).to_string(), k.effect == e, act(Step::Effect(e)))).collect();
    ui.segments(a.cut_bottom(38.), &choices);
    a.cut_bottom(12.);
    sample(ui, a, &current(ui.st));
    for (label, step, on) in
        [(local("Music-reactive bar", "Barre réactive à la musique"), Step::Reactive, k.reactive), (local("Dim inactive windows", "Atténuer les fenêtres inactives"), Step::Dim, k.dim)]
    {
        let r = options.cut_top(42.);
        ui.plate(r, 12., ui.c.card);
        ui.text(label, r.inset(14., 0.), 13., 500, ui.c.text);
        ui.toggle(r, 4., 14., on, label, act(step));
        options.cut_top(6.);
    }
    let text = if ui.st.extras.scenes.paused { local("Effects paused", "Effets en pause") } else { local("Effects pause on battery and in games", "Pause automatique sur batterie et en jeu") };
    ui.text(text, options, 12., 400, ui.c.dim);
}
fn scene_name(st: &State, n: u8) -> String {
    if st.extras.scenes.tab == Tab::Catalog {
        return st.extras.scenes.catalog.entries().get(n as usize).map(|e| e.title.clone()).unwrap_or_default();
    }
    if st.extras.scenes.tab == Tab::Hub {
        match n {
            0 => "Aurora".into(),
            1 => "Obsidian".into(),
            2 => "Frutiger Aero".into(),
            3 => "Cyberpunk".into(),
            _ => format!("{} {}", local("Shared", "Partage"), n - 3),
        }
    } else {
        format!("{} {}", local("Scene", "Scène"), n + 1)
    }
}
pub fn draw(ui: &mut Ui) {
    let st = ui.st;
    let session = &st.extras.scenes;
    let tab = session.tab;
    let online = tab == Tab::Catalog;
    let hub = tab == Tab::Hub || online;
    let n = session.selected();
    let mut a = ui.p.area().inset(20., 18.);
    let mut head = a.cut_top(38.);
    ui.icon_button(head.cut_right(34.), g::CLOSE, local("Close", "Fermer"), Act::Close);
    head.cut_right(12.);
    ui.text(title(), head, 20., 600, ui.c.text);
    ui.segments(
        head.cut_right((head.w - 186.).min(385.)),
        &[
            (local("My scenes", "Mes scènes").into(), tab == Tab::Library, act(Step::Tab(Tab::Library))),
            ("Studio".into(), tab == Tab::Studio, act(Step::Tab(Tab::Studio))),
            (local("Community", "Communauté").into(), hub, act(Step::Tab(Tab::Hub))),
        ],
    );
    a.cut_top(18.);
    if tab == Tab::Studio {
        return studio_page(ui, a);
    }
    let mut foot = a.cut_bottom(36.);
    a.cut_bottom(12.);
    let mut heading = a.cut_top(34.);
    let pages = if online {
        session.catalog.entries().len().div_ceil(4) as u8
    } else if hub {
        1 + st.extras.kept.community.len().min(MAX_SHARED).div_ceil(4) as u8
    } else {
        3
    };
    let page = n / 4;
    if pages > 1 {
        button(ui, &mut heading, 42., "›", Step::Page(((page + 1) % pages) * 4), false);
        ui.center(&format!("{} / {}", page + 1, pages), heading.cut_right(52.), 13., 500, ui.c.dim);
        heading.cut_right(8.);
        button(ui, &mut heading, 42., "‹", Step::Page(((page + pages - 1) % pages) * 4), false);
    }
    if hub && session.trial.is_none() {
        let (text, destination) = if online { (local("My codes", "Mes codes"), Tab::Hub) } else { (local("Catalog", "Catalogue"), Tab::Catalog) };
        button(ui, &mut heading, 112., text, Step::Tab(destination), false);
    }
    let heading_label = if online {
        if session.catalog.updated() {
            local("Online collection", "Collection en ligne")
        } else {
            local("Included collection", "Collection incluse")
        }
    } else if hub {
        if page == 0 {
            local("Opaline collection", "Collection Opaline")
        } else {
            local("Shared with me", "Créations reçues")
        }
    } else {
        local("Collection", "Collection")
    };
    let label = if hub { heading_label.to_owned() } else { format!("{} {}", heading_label, page + 1) };
    let compact = a.h < 212.;
    if compact && !session.notice.is_empty() {
        ui.text(session.notice, heading, 12.5, 500, ui.c.accent);
    } else {
        ui.text(&label, heading, 15., 600, ui.c.text);
    }
    a.cut_top(12.);
    let mut details = a.cut_bottom(if compact { 74. } else { 106. });
    a.cut_bottom(14.);
    let width = (a.w - 30.) / 4.;
    for i in page * 4..page * 4 + 4 {
        let scene = chosen(st, i);
        if hub && scene.is_none() {
            break;
        }
        let tile = a.cut_left(width);
        a.cut_left(10.);
        ui.plate(tile, 14., ui.c.card);
        let mut r = tile.inset(6., 6.);
        let caption = r.cut_bottom(32.);
        if let Some(ref s) = scene {
            sample(ui, r, s)
        } else {
            ui.p.icon(g::ADD, r, 22., ui.c.dim)
        }
        let label = scene_name(st, i);
        ui.center(&label, caption, 12.5, 600, if i == n { ui.c.accent } else { ui.c.text });
        if i == n {
            ui.p.stroke(tile, 14., 2., ui.c.accent)
        }
        ui.spot(tile, &label, 14., act(Step::Pick(i))).role = crate::ui::Role::Radio(i == n);
    }
    if let Some(s) = chosen(st, n) {
        let wall = if s.wall.is_some() { local("Wallpaper included", "Fond inclus") } else { local("Keep current wallpaper", "Fond actuel conservé") };
        let mut parts = vec![effect_name(s.effect), wall];
        if s.smart {
            parts.push("Smart Match")
        }
        if s.reactive {
            parts.push(local("Music", "Musique"))
        }
        if s.dim {
            parts.push(local("Dimming", "Atténuation"))
        }
        ui.text(&parts.join("  ·  "), details.cut_top(26.), 13., 500, ui.c.text);
        if session.trial.is_some() {
            let layout = st.extras.kept.library.get(&n).filter(|x| session.tab == Tab::Library && x.scene == s).and_then(|x| x.workspace);
            let hint = if let Some(i) = layout {
                format!("{} · {}", workspace::name(i), local("Apply will reposition open windows only", "Appliquer replacera les fenêtres ouvertes"))
            } else {
                local("Your saved settings stay unchanged until you apply.", "Vos réglages enregistrés restent intacts jusqu’à la validation.").into()
            };
            ui.text(&hint, details.cut_top(40.), 13., 400, ui.c.dim);
        } else if online {
            let author = &session.catalog.entries()[n as usize].author;
            let text = format!("{} · {author}    /    {}", scene_name(st, n), local("Refresh from GitHub", "Actualisation depuis GitHub"));
            ui.text(&text, details.cut_top(40.), 13., 400, ui.c.dim);
        } else if hub {
            ui.text(local("Paste up to 32 scene codes, one per line.", "Collez jusqu’à 32 codes de scène, un par ligne."), details.cut_top(40.), 13., 400, ui.c.dim);
        } else if let Some(slot) = st.extras.kept.library.get(&n) {
            details.cut_top(5.);
            let mut row = details.cut_top(34.);
            let mode = slot.mode.map(workspace::name).unwrap_or_else(|| local("No mode", "Aucun mode").into());
            let layout = slot.workspace.map(workspace::name).unwrap_or_else(|| "—".into());
            let label = format!("{} · {layout}", local("Layout", "Espace"));
            button(ui, &mut row, 158., &label, Step::Workspace, false);
            button(ui, &mut row, 112., &mode, Step::Mode, false);
            ui.text("Mode", row.cut_right(46.), 13., 500, ui.c.dim);
            let time = slot.hour.map(|h| format!("{h:02} h")).unwrap_or_else(|| local("Off", "Non").into());
            ui.text(local("Daily", "Chaque jour"), row.cut_left(96.), 13., 500, ui.c.dim);
            ui.button(row.cut_left(42.), None, "−", Kind::Normal, act(Step::Hour(-1)));
            ui.center(&time, row.cut_left(72.), 13., 600, ui.c.text);
            ui.button(row.cut_left(42.), None, "+", Kind::Normal, act(Step::Hour(1)));
        }
        if session.trial.is_some() {
            trial_buttons(ui, foot)
        } else if let Some(ref step) = session.confirm {
            let label = if *step == Step::Save { local("Replace", "Remplacer") } else { local("Delete", "Supprimer") };
            button(ui, &mut foot, 124., label, step.clone(), true);
            button(ui, &mut foot, 106., local("Cancel", "Annuler"), Step::Cancel, false);
            ui.text(&format!("{} · {}", scene_name(st, n), local("Confirm?", "Confirmer ?")), foot, 13., 600, ui.c.text);
        } else {
            button(ui, &mut foot, 108., local("Try", "Essayer"), Step::Try, true);
            if hub {
                button(ui, &mut foot, 106., local("Install", "Installer"), Step::Install, false);
                if online {
                    let label = if session.catalog.busy { local("Updating…", "Mise à jour…") } else { local("Refresh", "Actualiser") };
                    button(ui, &mut foot, 142., label, Step::Refresh, false);
                } else {
                    button(ui, &mut foot, 142., local("Paste codes", "Coller des codes"), Step::Import, false);
                }
                if !online && n >= 4 {
                    button(ui, &mut foot, 98., local("Remove", "Retirer"), Step::Remove, false);
                }
            } else {
                button(ui, &mut foot, 118., local("Replace", "Remplacer"), Step::Save, false);
                button(ui, &mut foot, 110., local("Delete", "Supprimer"), Step::Delete, false);
            }
            button(ui, &mut foot, 136., local("Copy code", "Copier le code"), Step::Copy, false);
        }
    } else {
        ui.text(local("Empty slot", "Emplacement libre"), details.cut_top(28.), 15., 600, ui.c.text);
        ui.text(
            local("Save the current theme, effects and a shareable gallery wallpaper.", "Enregistrez le thème actuel, les effets et le fond partageable de la galerie."),
            details.cut_top(32.),
            13.,
            400,
            ui.c.dim,
        );
        button(ui, &mut foot, 210., local("Save this desktop", "Enregistrer ce bureau"), Step::Save, true);
        ui.button(foot.cut_left(164.), None, local("Choose a theme", "Choisir un thème"), Kind::Normal, Act::Open(What::Extra(Extra::Themes)));
    }
    if !compact {
        ui.text(session.notice, details.cut_bottom(28.), 12.5, 500, ui.c.accent);
    }
}
pub fn pose(st: &mut State, what: &str) -> What {
    for i in 0..3 {
        let scene = catalog(st, i).unwrap();
        st.extras.kept.library.insert(i, Slot { scene, hour: Some(8 + i * 5), mode: (i == 0).then_some(0), workspace: (i == 0).then_some(3) });
    }
    st.extras.scenes.tab = match what {
        "studio" => Tab::Studio,
        "hub" => Tab::Hub,
        "catalog" => Tab::Catalog,
        _ => Tab::Library,
    };
    if what == "studio" {
        st.extras.kept.effect = Effect::Rain;
        st.extras.kept.reactive = true;
    }
    if what == "trial" {
        st.extras.scenes.trial = catalog(st, 0);
        let _ = enter(st);
    }
    PANEL
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> State {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        State::new(Config::default(), look)
    }
    #[test]
    fn refresh_finishing_after_leaving_catalog_keeps_the_new_collection() {
        let mut session = Session { tab: Tab::Catalog, online: 3, ..Default::default() };
        session.catalog.busy = true;
        session.tab = Tab::Hub;
        let reordered = include_str!("../../res/community-v1.tsv").lines().rev().collect::<Vec<_>>().join("\n");
        assert!(session.accept_catalog(community::parse(&reordered)));
        assert!(!session.catalog.busy);
        assert_eq!(session.online, 4);
        assert_eq!(session.catalog.entries()[4].title, "Toundra");
        assert!(session.notice.is_empty());
        session.tab = Tab::Catalog;
        assert!(!session.accept_catalog(None));
        assert_eq!(session.catalog.entries()[4].title, "Toundra");
    }
    #[test]
    fn late_catalog_refresh_does_not_change_the_scene_being_tried() {
        let mut st = state();
        st.extras.scenes.tab = Tab::Catalog;
        st.extras.scenes.online = 3;
        let previewed = chosen(&st, 3).unwrap();
        st.extras.scenes.trial = Some(previewed.clone());
        st.extras.scenes.catalog.busy = true;
        let without_previewed = include_str!("../../res/community-v1.tsv").lines().filter(|line| !line.starts_with("Toundra\t")).collect::<Vec<_>>().join("\n");
        assert!(st.extras.scenes.accept_catalog(community::parse(&without_previewed)));
        assert_ne!(chosen(&st, st.extras.scenes.online), Some(previewed.clone()));
        assert_eq!(st.extras.scenes.preview(), Some(&previewed));
        // Step::Apply consumes this snapshot, not the current catalog row.
        assert_eq!(st.extras.scenes.trial.take(), Some(previewed));
    }
    #[test]
    fn hover_previews_never_select_or_commit_and_leave_restores_the_original() {
        let mut st = state();
        let original = (st.cfg.clone(), st.extras.kept.clone(), st.pal);
        let tile = Act::Extra(Do::Themes(themes::Step::Wear(Some(2))));
        let s = hover_target(&st, &tile).unwrap();
        st.extras.scenes.hover = Some(s.clone());
        let snap = enter(&mut st);
        assert_eq!(Yours::of(&st.cfg), s.theme);
        assert!(st.extras.scenes.trial.is_none());
        leave(&mut st, snap);
        st.extras.scenes.clear_hover();
        assert!(enter(&mut st).is_none());
        assert_eq!((st.cfg.clone(), st.extras.kept.clone(), st.pal), original);
        st.extras.scenes.tab = Tab::Catalog;
        assert_eq!(hover_target(&st, &act(Step::Pick(2))), chosen(&st, 2));
        assert!(hover_target(&st, &act(Step::Page(4))).is_none());
        st.extras.scenes.trial = Some(s);
        assert!(hover_target(&st, &act(Step::Pick(3))).is_none());
        st.extras.scenes.dismiss();
        st.extras.scenes.pending_hover = chosen(&st, 1);
        st.extras.scenes.dismiss();
        assert!(st.extras.scenes.pending_hover.is_none());
        st.extras.modes.private = true;
        assert!(hover_target(&st, &tile).is_none());
    }
    #[test]
    fn layout_cycles_over_existing_local_workspaces_only() {
        let step = |current| next_workspace([2, 5, 7, 9].into_iter(), current);
        assert_eq!([step(None), step(Some(2)), step(Some(5)), step(Some(7))], [Some(2), Some(5), Some(7), None]);
        let mut st = state();
        pose(&mut st, "catalog");
        let shared = chosen(&st, 0).unwrap();
        let code = shared.code(st.pal.accent);
        let slot = Slot { scene: shared, workspace: Some(5), hour: Some(6), mode: Some(2) };
        assert_eq!(slot.scene.code(st.pal.accent), code);
        assert_eq!(Scene::read(&code), Some(slot.scene));
    }
    #[test]
    fn drawing_a_trial_then_dismissing_it_restores_every_setting() {
        let mut st = state();
        st.cfg.look.accent = "#58a1ef".into();
        st.extras.kept.effect = Effect::Rain;
        st.extras.kept.dim = true;
        let original = (st.cfg.clone(), st.extras.kept.clone(), st.pal);
        for n in 0..4 {
            let mut s = catalog(&st, n).unwrap();
            s.reactive = true;
            st.extras.scenes.trial = Some(s.clone());
            let snap = enter(&mut st);
            assert_eq!(Yours::of(&st.cfg), s.theme);
            assert!(reactive(&st));
            assert!(!st.extras.kept.dim);
            leave(&mut st, snap);
            assert_eq!(st.cfg, original.0);
            assert_eq!(st.extras.kept, original.1);
            assert_eq!(st.pal, original.2);
        }
        st.extras.scenes.dismiss();
        assert!(enter(&mut st).is_none());
        assert!(!reactive(&st));
    }
    #[test]
    fn wallpaper_follow_uses_the_current_accent_and_keeps_material() {
        let mut st = state();
        let mut s = catalog(&st, 0).unwrap();
        s.smart = true;
        st.extras.scenes.trial = Some(s);
        for shade in [0xaabbcc, 0x88aa99] {
            st.accent = smooth_core::color::rgb(shade);
            let snap = enter(&mut st);
            assert!(st.cfg.look.accent.is_empty() && st.cfg.extras.second.is_empty());
            assert_eq!(st.cfg.extras.material, smooth_core::extras::Material::Aurora);
            assert_eq!(palette(&st, &st.cfg).1, st.accent);
            leave(&mut st, snap);
        }
    }
    #[test]
    fn pack_is_bounded_deduplicated_and_all_or_nothing() {
        let st = state();
        let a = catalog(&st, 0).unwrap().code(st.pal.accent);
        let b = catalog(&st, 1).unwrap().code(st.pal.accent);
        assert_eq!(pack(&format!("{a}\r\n{a}\n{b}")).unwrap().len(), 2);
        assert!(pack(&format!("{a}\njunk")).is_none());
        assert!(pack(&"x".repeat(8193)).is_none());
        assert!(pack(" \n").is_none());
    }
    #[test]
    fn schedule_controls_wrap_through_disabled_in_both_directions() {
        assert_eq!(next_hour(None, -1), Some(23));
        assert_eq!(next_hour(Some(23), 1), None);
        assert_eq!(next_hour(None, 1), Some(0));
        assert_eq!(next_hour(Some(0), -1), None);
    }
    #[test]
    fn battery_fullscreen_privacy_and_calm_suspend_effects() {
        let mut st = state();
        assert!(!paused(&st, true, false, false));
        assert!(paused(&st, false, false, false));
        assert!(paused(&st, true, false, true));
        assert!(paused(&st, true, true, false));
        st.extras.scenes.game = true;
        assert!(paused(&st, true, false, false));
        st.extras.scenes.game = false;
        st.extras.modes.private = true;
        assert!(paused(&st, true, false, false));
        st.extras.modes.private = false;
        st.battery = Some(smooth_platform::power::Battery { plugged: false, charging: false, saver: false, percent: 80, minutes: None });
        assert!(paused(&st, true, false, false));
        st.battery.as_mut().unwrap().plugged = true;
        assert!(!paused(&st, true, false, false));
    }
}
