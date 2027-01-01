//! Local editor shared by Opaline's rest preview and the still Win+L export.
//! The gallery selector never calls the desktop wallpaper path.
use super::{act, local, Pick, Step as WallStep};
use crate::app::App;
use crate::jobs::Msg;
use crate::state::State;
use crate::ui::{g, Kind, Ui};
use crate::views::topic;
use smooth_compose::Bitmap;
use smooth_core::date::{self, Date};
use smooth_core::{rect, Rect};
use smooth_extras::kept::rest::{self as model, Composition, Image, Layout, Percent, Rest, Zoom};
use smooth_extras::walls::{self, Trouble};
use smooth_platform::image::Pixels;
use smooth_platform::util;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use windows::core::HSTRING;
use windows::Storage::StorageFile;
use windows::System::UserProfile::UserProfilePersonalizationSettings;
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Open,
    Close,
    Destination(usize),
    Gallery(usize),
    Local(usize),
    Slot(usize),
    Screen,
    ResetScreen,
    PlaylistSelect(Option<usize>),
    PlaylistAdd,
    PlaylistMove(i8),
    PlaylistRemove,
    Interval,
    Shuffle,
    Motion,
    Week,
    Back,
    Layout,
    Remove,
    Adjust(Value, i16),
    Clock,
    Date,
    Ratio,
    Save,
    Reopen,
    Cancel,
    Reset,
    Export,
    OpenExport,
    ApplyLock,
    OpenLockSettings,
    EnableRest,
    DisableRest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    Zoom,
    X,
    Y,
    Left,
    Top,
    Right,
    Bottom,
    Veil,
}

pub enum Event {
    Preview(u64, usize, Result<Pixels, Trouble>),
    Exported(u64, Result<PathBuf, Trouble>),
    Applied(u64, PathBuf, LockResult),
    Picked(u64, usize, usize, u64, Option<String>),
    Imported(u64, usize, usize, u64, Result<String, Trouble>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockResult {
    Applied,
    Unsupported,
    Failed,
}

fn lock_result(supported: Result<bool, windows::core::Error>, applied: Result<bool, windows::core::Error>) -> LockResult {
    match supported {
        Ok(false) => LockResult::Unsupported,
        Err(_) => LockResult::Failed,
        Ok(true) => match applied {
            Ok(true) => LockResult::Applied,
            _ => LockResult::Failed,
        },
    }
}

fn apply_lock_png(path: &std::path::Path) -> LockResult {
    let init = unsafe { RoInitialize(RO_INIT_MULTITHREADED) };
    if init.is_err() {
        return LockResult::Failed;
    }
    let supported = UserProfilePersonalizationSettings::IsSupported();
    let result = if matches!(supported, Ok(true)) {
        let applied = (|| {
            let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.to_string_lossy().as_ref()))?.join()?;
            UserProfilePersonalizationSettings::Current()?.TrySetLockScreenImageAsync(&file)?.join()
        })();
        lock_result(supported, applied)
    } else {
        lock_result(supported, Ok(false))
    };
    unsafe { RoUninitialize() };
    result
}

#[derive(Default)]
pub struct Editor {
    mode: u8, // 0: gallery, 1: editor, 2: gallery selector
    at: usize,
    slot: usize,
    selected_playlist: Option<usize>,
    selected_screen: String,
    screen_size: Option<(u32, u32)>,
    validated_rest: Vec<Option<Composition>>,
    failed_rest_screens: Vec<HashMap<String, Vec<Option<String>>>>,
    ratio: usize,
    reset_allowed: [bool; 2],
    failed: [bool; 2],
    draft: Rest,
    preview: [Option<Rc<Bitmap>>; 2],
    generation: [u64; 2],
    rendered: [Option<u64>; 2],
    queued: [bool; 2],
    fetch: [bool; 2],
    busy: Option<(u64, usize)>,
    notice: Option<&'static str>,
    exported: Option<PathBuf>,
    exported_generation: Option<u64>,
    applying: bool,
    pick_serial: u64,
    picker: Option<(u64, usize, usize, u64)>,
}

impl Editor {
    pub fn mode(&self) -> u8 {
        self.mode
    }
    pub fn editing(&self) -> bool {
        self.mode == 1
    }
    pub fn selecting(&self) -> bool {
        self.mode == 2
    }
    pub(super) fn selector_notice(&self) -> Option<&'static str> {
        self.notice
    }
    fn composition(&self, at: usize) -> &Composition {
        if at == 0 {
            self.selected_playlist.and_then(|i| self.draft.screensaver.playlist.get(i)).unwrap_or(&self.draft.screensaver.composition)
        } else {
            &self.draft.lock_screen.composition
        }
    }
    fn composition_mut(&mut self) -> &mut Composition {
        if self.at == 0 {
            if let Some(i) = self.selected_playlist {
                return &mut self.draft.screensaver.playlist[i];
            }
            &mut self.draft.screensaver.composition
        } else {
            &mut self.draft.lock_screen.composition
        }
    }
    fn image(&self) -> &Image {
        let c = self.composition(self.at);
        c.slot(self.slot).unwrap_or(&c.primary)
    }
    fn image_mut(&mut self) -> &mut Image {
        let slot = self.slot;
        let c = self.composition_mut();
        c.slot_mut(slot).expect("selected slot is inside layout")
    }
    fn loaded(&mut self, rest: &Rest) {
        self.pick_serial = self.pick_serial.wrapping_add(1);
        self.draft = rest.clone();
        self.validated_rest = std::iter::once(&rest.screensaver.composition).chain(rest.screensaver.playlist.iter()).map(|composition| composition.complete().then(|| composition.clone())).collect();
        self.failed_rest_screens = vec![HashMap::new(); self.validated_rest.len()];
        self.mode = 1;
        self.slot = 0;
        self.selected_playlist = None;
        self.selected_screen.clear();
        self.screen_size = None;
        self.notice = None;
        self.exported = None;
        self.exported_generation = None;
        self.reset_allowed = [false; 2];
        self.failed = [false; 2];
        self.preview = [None, None];
        self.fetch = [false; 2];
        for at in 0..2 {
            self.queue(at, false);
        }
    }
    fn abandon(&mut self) {
        self.pick_serial = self.pick_serial.wrapping_add(1);
        self.mode = 0;
        self.slot = 0;
        self.selected_playlist = None;
        self.selected_screen.clear();
        self.screen_size = None;
        self.failed_rest_screens.clear();
        self.queued = [false; 2];
        self.fetch = [false; 2];
        self.preview = [None, None];
        self.rendered = [None; 2];
        self.reset_allowed = [false; 2];
        self.notice = None;
        self.exported = None;
        self.exported_generation = None;
        for token in &mut self.generation {
            *token = token.wrapping_add(1);
        }
    }
    fn queue(&mut self, at: usize, allow_fetch: bool) {
        if at == 0 {
            let index = self.selected_playlist.map_or(0, |i| i + 1);
            let current = self.composition(0).clone();
            let sources = source_signature(&current);
            if let Some(validated) = self.validated_rest.get_mut(index) {
                if validated.as_ref() != Some(&current) {
                    *validated = None;
                }
            }
            if let Some(failed) = self.failed_rest_screens.get_mut(index) {
                failed.retain(|_, old_sources| old_sources == &sources);
            }
        }
        self.generation[at] = self.generation[at].wrapping_add(1);
        self.rendered[at] = None;
        self.failed[at] = false;
        self.queued[at] = true;
        self.fetch[at] |= allow_fetch;
        self.notice = None;
        if at == 1 {
            self.exported = None;
            self.exported_generation = None;
        }
        let c = self.composition(at);
        if (0..c.layout.count()).all(|i| c.slot(i).is_none_or(|image| image.id.is_none())) {
            self.preview[at] = None;
            self.rendered[at] = Some(self.generation[at]);
            self.queued[at] = false;
            self.fetch[at] = false;
        }
    }
    fn ready(&self, at: usize) -> bool {
        self.rendered[at] == Some(self.generation[at])
    }
    fn complete(&self, at: usize) -> bool {
        let c = self.composition(at);
        self.reset_allowed[at] || c.complete() && self.ready(at)
    }
    fn current_export(&self) -> Option<&PathBuf> {
        self.exported.as_ref().filter(|_| self.at == 1 && self.exported_generation == Some(self.generation[1]) && self.ready(1))
    }
    fn valid_rest(&self) -> bool {
        let compositions = std::iter::once(&self.draft.screensaver.composition).chain(self.draft.screensaver.playlist.iter());
        self.at == 0
            && !self.reset_allowed[0]
            && self.complete(0)
            && self.validated_rest.len() == self.draft.screensaver.playlist.len() + 1
            && self.failed_rest_screens.len() == self.validated_rest.len()
            && self.failed_rest_screens.iter().all(HashMap::is_empty)
            && compositions.zip(&self.validated_rest).all(|(composition, validated)| composition.complete() && validated.as_ref() == Some(composition))
    }
    fn picker_is_current(&self, token: u64, at: usize, slot: usize, request: u64) -> bool {
        at < 2 && self.picker == Some((token, at, slot, request)) && self.pick_serial == request && self.mode == 1 && self.at == at && self.slot == slot && self.generation[at] == token
    }
}

fn dimensions(ratio: usize, full: bool) -> (u32, u32) {
    match (ratio, full) {
        (1, false) => (360, 640),
        (1, true) => (1080, 1920),
        (2, false) => (768, 324),
        (2, true) => (2560, 1080),
        (_, false) => (640, 360),
        _ => (1920, 1080),
    }
}

fn preview_dimensions(e: &Editor, at: usize) -> (u32, u32) {
    if at == 0 && !e.selected_screen.is_empty() {
        if let Some((w, h)) = e.screen_size.filter(|&(w, h)| w > 0 && h > 0) {
            let scale = 768. / w.max(h) as f32;
            return ((w as f32 * scale).round().max(1.) as u32, (h as f32 * scale).round().max(1.) as u32);
        }
    }
    dimensions(e.ratio, false)
}

fn source_signature(composition: &Composition) -> Vec<Option<String>> {
    (0..composition.layout.count()).map(|slot| composition.slot(slot).and_then(|image| image.id.clone())).collect()
}

fn name(at: usize) -> &'static str {
    if at == 0 {
        local("Opaline rest", "Veille Opaline")
    } else {
        local("Windows lock", "Verrouillage Windows")
    }
}

const BODY_VERTICAL_MARGIN: f32 = 5.;
const BODY_ROW_HEIGHT: f32 = 34.;
const BODY_ROW_GAP: f32 = 5.;

fn body_height(at: usize, exported: bool) -> f32 {
    // Include local-photo, activation, settings and exported-PNG controls in the scroll height.
    let rows = 16 + 8 * usize::from(at == 0) + usize::from(at == 1) + 2 * usize::from(at == 1 && exported);
    rows as f32 * (BODY_ROW_HEIGHT + BODY_ROW_GAP) - BODY_ROW_GAP + 2. * BODY_VERTICAL_MARGIN
}

/// A wheel notch must leave enough overlap to reveal a complete editor row.
pub(crate) fn wheel_distance(turn: crate::win::Wheel, lines: u32, viewport_height: f32) -> f32 {
    let distance = turn.distance(lines, viewport_height);
    if turn.fine {
        distance
    } else {
        let notches = turn.delta.unsigned_abs() / 120;
        let limit = (viewport_height - BODY_ROW_HEIGHT).max(1.) * notches as f32;
        distance.clamp(-limit, limit)
    }
}

pub(crate) fn editing(st: &State) -> bool {
    st.extras.walls.rest.editing()
}

pub fn draw(ui: &mut Ui) {
    let e = &ui.st.extras.walls.rest;
    let c = ui.c;
    let mut a = ui.p.area().inset(14., 12.);
    let mut title = a.cut_top(30.);
    let title_w = (title.w - 52.).max(0.);
    ui.text(local("Rest & lock editor", "Éditeur veille et verrouillage"), title.cut_left(title_w), 17., 600, c.text);
    ui.icon_button(title.cut_right(30.), g::CLOSE, local("Back to wallpapers", "Retour aux fonds"), act(WallStep::Rest(Step::Close)));
    a.cut_top(3.);
    let mut tabs = a.cut_top(34.);
    for at in 0..2 {
        let width = (tabs.w - if at == 0 { 7. } else { 0. }) / (2 - at) as f32;
        ui.button(tabs.cut_left(width), None, name(at), if e.at == at { Kind::Primary } else { Kind::Normal }, act(WallStep::Rest(Step::Destination(at))));
        tabs.cut_left(7.);
    }
    a.cut_top(4.);
    let preview_h = (a.h * 0.32).clamp(72., 200.);
    let p = a.cut_top(preview_h);
    preview(ui, e, p);
    a.cut_top(3.);
    let mut bar = a.cut_top(31.);
    let fourth = (bar.w - 18.) / 4.;
    for (label, step, kind) in [
        (local("Gallery", "Galerie"), Step::Gallery(e.slot), Kind::Primary),
        (local("Save", "Enregistrer"), Step::Save, Kind::Normal),
        (local("Reopen", "Rouvrir"), Step::Reopen, Kind::Normal),
        (local("Cancel", "Annuler"), Step::Cancel, Kind::Quiet),
    ] {
        ui.button(bar.cut_left(fourth), None, label, kind, act(WallStep::Rest(step)));
        bar.cut_left(6.);
    }
    a.cut_top(2.);
    let status = e.notice.unwrap_or(if e.failed[e.at] {
        local("Image unavailable. Last valid preview kept; saving is blocked.", "Image indisponible. Dernier aperçu conservé ; enregistrement bloqué.")
    } else if e.busy.is_some() || e.queued[e.at] {
        local("Preparing preview…", "Préparation de l’aperçu…")
    } else if e.composition(e.at).primary.id.is_none() {
        local("Choose a still picture in the gallery.", "Choisis une image fixe dans la galerie.")
    } else {
        local("Preview only · no Windows setting changed", "Aperçu seul · aucun réglage Windows modifié")
    });
    ui.text(status, a.cut_top(24.), 11.5, 400, c.dim);
    ui.out.body = Some((a, body_height(e.at, e.current_export().is_some()).max(a.h)));
}

fn preview(ui: &mut Ui, e: &Editor, r: Rect) {
    ui.plate(r, 10., ui.c.well);
    let (pw, ph) = preview_dimensions(e, e.at);
    let scale = (r.w / pw as f32).min(r.h / ph as f32);
    let r = r.center(pw as f32 * scale, ph as f32 * scale);
    if let Some(b) = &e.preview[e.at] {
        ui.p.image(b, r, 10., 1.);
    } else {
        ui.p.icon(g::PICTURE, r, 22., ui.c.faint);
    }
    // Text is drawn only for the Opaline preview. Windows supplies its own UI.
    let tint = smooth_core::color::Color::WHITE;
    let pad = (r.w * 0.045).clamp(3., 16.);
    let inner = (r.w - 2. * pad).max(1.);
    if e.at == 0 {
        let now = util::local_now();
        let day = Date::of(now);
        let mut lines = Vec::with_capacity(3);
        if e.draft.screensaver.show_clock {
            lines.push((date::clock(date::minutes(now), util::system_look().h24), (r.h / 9.).clamp(7., 25.), 600));
        }
        if e.draft.screensaver.show_date {
            lines.push((util::short_date(day), (r.h / 17.).clamp(5., 15.), 500));
        }
        if e.draft.screensaver.show_week {
            lines.push((format!("{} {:02}", local("ISO week", "Semaine ISO"), day.iso_week()), (r.h / 17.).clamp(5., 15.), 500));
        }
        let fitted: Vec<_> = lines
            .into_iter()
            .map(|(label, wanted, weight)| {
                let size = wanted * (inner / ui.p.measure(&label, wanted, weight).max(1.)).min(1.);
                (label, size, weight)
            })
            .collect();
        let gap = (r.h / 45.).clamp(1., 4.);
        let total = fitted.iter().map(|(_, size, _)| size * 1.4).sum::<f32>() + gap * fitted.len().saturating_sub(1) as f32;
        let mut top = r.cy() - total / 2.;
        for (label, size, weight) in fitted {
            let height = size * 1.4;
            ui.center(&label, rect(r.x + pad, top, inner, height), size, weight, tint);
            top += height + gap;
        }
    } else {
        let small = r.w < 100.;
        let wanted = if small { 8. } else { 10. };
        let label_inset = if small { 2. } else { 4. };
        let top_label = if small { local("Clock", "Heure") } else { local("Windows clock", "Heure Windows") };
        let bottom_label = if small { local("Sign in", "Connexion") } else { local("Sign-in / controls", "Connexion / contrôles") };
        let label_width = (inner - 2. * label_inset).max(1.);
        let top_size = wanted * (label_width / ui.p.measure(top_label, wanted, 500).max(1.)).min(1.);
        let bottom_size = wanted * (label_width / ui.p.measure(bottom_label, wanted, 500).max(1.)).min(1.);
        let box_height = if small { 17. } else { 24. };
        let top = rect(r.x + pad, r.y + pad, inner, box_height);
        let bottom = rect(r.x + pad, r.bottom() - pad - box_height, inner, box_height);
        ui.p.fill(top, 6., smooth_core::color::Color::BLACK.alpha(0.35));
        ui.p.fill(bottom, 6., smooth_core::color::Color::BLACK.alpha(0.35));
        ui.text(top_label, top.inset(label_inset, 2.), top_size, 500, tint);
        ui.text(bottom_label, bottom.inset(label_inset, 2.), bottom_size, 500, tint);
    }
    ui.p.stroke(r, 10., 1., ui.c.line);
}

pub fn body(ui: &mut Ui) {
    let e = &ui.st.extras.walls.rest;
    let mut a = ui.p.area().inset(12., BODY_VERTICAL_MARGIN);
    let w = a.w;
    let row = |a: &mut Rect| {
        let r = a.cut_top(BODY_ROW_HEIGHT);
        a.cut_top(BODY_ROW_GAP);
        r
    };
    let mut ratio = row(&mut a);
    ui.text(local("Preview & export", "Aperçu et export"), ratio.cut_left(115.), 12.5, 600, ui.c.text);
    ui.button(ratio, None, ["16:9", local("Portrait 9:16", "Portrait 9:16"), local("Ultrawide 21:9", "Ultralarge 21:9")][e.ratio], Kind::Normal, act(WallStep::Rest(Step::Ratio)));
    let mut layout = row(&mut a);
    ui.text(local("Layout", "Disposition"), layout.cut_left(100.), 13., 600, ui.c.text);
    ui.button(
        layout,
        None,
        match e.composition(e.at).layout {
            Layout::OneImage => local("One image", "Une image"),
            Layout::TwoImages => local("Two images", "Deux images"),
            Layout::ThreeImages => local("Three images", "Trois images"),
            Layout::FourImages => local("Four images", "Quatre images"),
        },
        Kind::Normal,
        act(WallStep::Rest(Step::Layout)),
    );
    let slots = row(&mut a);
    for (slot, r) in slots.columns(4, 6.).into_iter().enumerate() {
        if slot < e.composition(e.at).layout.count() {
            let image = e.composition(e.at).slot(slot).expect("visible slot");
            let source = if image.id.as_deref().is_some_and(|id| id.starts_with("local-")) {
                local("Local", "Locale")
            } else if image.id.is_some() {
                local("Gallery", "Galerie")
            } else {
                local("Empty", "Vide")
            };
            ui.button(r, None, &format!("{} · {}", slot + 1, source), if e.slot == slot { Kind::Primary } else { Kind::Normal }, act(WallStep::Rest(Step::Slot(slot))));
        }
    }
    let gallery_slots = row(&mut a);
    for (slot, r) in gallery_slots.columns(4, 6.).into_iter().enumerate() {
        if slot < e.composition(e.at).layout.count() {
            ui.button(r, None, &format!("{} {}", local("Gallery", "Galerie"), slot + 1), Kind::Normal, act(WallStep::Rest(Step::Gallery(slot))));
        }
    }
    let local_slots = row(&mut a);
    for (slot, r) in local_slots.columns(4, 6.).into_iter().enumerate() {
        if slot < e.composition(e.at).layout.count() {
            ui.button(r, None, &format!("{} {}", local("Local", "Locale"), slot + 1), Kind::Normal, act(WallStep::Rest(Step::Local(slot))));
        }
    }
    if e.at == 0 {
        let mut scope = row(&mut a);
        let can_reset = !e.selected_screen.is_empty() && e.image().has_framing(&e.selected_screen);
        let reset = can_reset.then(|| {
            let reset = scope.cut_right(154.);
            scope.cut_right(6.);
            reset
        });
        let label = if e.selected_screen.is_empty() {
            local("Framing: all screens", "Cadrage : tous les écrans").to_owned()
        } else {
            let name = ui.st.displays.iter().find(|display| display.key == e.selected_screen).map_or(local("Disconnected screen", "Écran déconnecté"), |display| display.name.as_str());
            format!("{}: {name}", local("Screen", "Écran"))
        };
        ui.button(scope, None, &label, Kind::Normal, act(WallStep::Rest(Step::Screen)));
        if let Some(reset) = reset {
            ui.button(reset, None, local("Use common", "Cadrage commun"), Kind::Quiet, act(WallStep::Rest(Step::ResetScreen)));
        }
        ui.text(local("Source, layout and veil apply to every screen", "Source, disposition et voile communs à tous les écrans"), row(&mut a), 11., 400, ui.c.dim);
    }
    let mut remove = row(&mut a);
    ui.text(local("Selected slot", "Image sélectionnée"), remove.cut_left((w - 124.).max(0.)), 12., 400, ui.c.dim);
    ui.button(remove, None, local("Remove image", "Retirer l’image"), Kind::Quiet, act(WallStep::Rest(Step::Remove)));
    let framing = e.image().framing(if e.at == 0 { &e.selected_screen } else { "" });
    let values = [
        (Value::Zoom, local("Zoom", "Zoom"), framing.zoom.get() as i16, "%"),
        (Value::X, local("Horizontal anchor", "Ancrage horizontal"), framing.position.x.get() as i16, "%"),
        (Value::Y, local("Vertical anchor", "Ancrage vertical"), framing.position.y.get() as i16, "%"),
        (Value::Left, local("Crop left", "Rogner gauche"), framing.crop.left.get() as i16, "%"),
        (Value::Top, local("Crop top", "Rogner haut"), framing.crop.top.get() as i16, "%"),
        (Value::Right, local("Crop right", "Rogner droite"), framing.crop.right.get() as i16, "%"),
        (Value::Bottom, local("Crop bottom", "Rogner bas"), framing.crop.bottom.get() as i16, "%"),
        (Value::Veil, local("Readability veil", "Voile de lisibilité"), e.composition(e.at).veil.get() as i16, "%"),
    ];
    for (field, label, value, suffix) in values {
        let mut r = row(&mut a);
        ui.text(label, r.cut_left((w * 0.43).max(110.)), 12.5, 500, ui.c.text);
        let minus = r.cut_left(32.);
        ui.button(minus, None, "−", Kind::Normal, act(WallStep::Rest(Step::Adjust(field, -5))));
        let plus = r.cut_right(32.);
        ui.button(plus, None, "+", Kind::Normal, act(WallStep::Rest(Step::Adjust(field, 5))));
        ui.center(&format!("{value}{suffix}"), r, 12.5, 600, ui.c.text);
    }
    if e.at == 0 {
        let r = row(&mut a);
        for ((on, label, step), button) in [
            (e.draft.screensaver.show_clock, local("Clock", "Heure"), Step::Clock),
            (e.draft.screensaver.show_date, local("Date", "Date"), Step::Date),
            (e.draft.screensaver.show_week, local("ISO week", "Semaine ISO"), Step::Week),
        ]
        .into_iter()
        .zip(r.columns(3, 6.))
        {
            ui.button(button, None, label, if on { Kind::Primary } else { Kind::Normal }, act(WallStep::Rest(step)));
        }
        let mut interval = row(&mut a);
        ui.text(local("Rotation interval", "Intervalle de rotation"), interval.cut_left((w * 0.45).max(130.)), 12.5, 500, ui.c.text);
        let minutes = e.draft.screensaver.interval_minutes;
        let label = if minutes == 0 { local("Off", "Arrêt").to_string() } else { format!("{minutes} min") };
        ui.button(interval, None, &label, Kind::Normal, act(WallStep::Rest(Step::Interval)));
        let settings = row(&mut a);
        for ((on, label, step), button) in
            [(e.draft.screensaver.shuffle, local("Shuffle", "Aléatoire"), Step::Shuffle), (e.draft.screensaver.motion, local("Soft motion", "Animation douce"), Step::Motion)]
                .into_iter()
                .zip(settings.columns(2, 8.))
        {
            ui.button(button, None, label, if on { Kind::Primary } else { Kind::Normal }, act(WallStep::Rest(step)));
        }
        let count = e.draft.screensaver.playlist.len();
        let selected = e.selected_playlist.map_or(0, |i| i + 1);
        let chooser = row(&mut a);
        let chooser_buttons = chooser.columns(4, 6.);
        let (base, previous, current, next) = (chooser_buttons[0], chooser_buttons[1], chooser_buttons[2], chooser_buttons[3]);
        ui.button(base, None, local("Initial", "Initiale"), if selected == 0 { Kind::Primary } else { Kind::Normal }, act(WallStep::Rest(Step::PlaylistSelect(None))));
        ui.button(previous, None, "◀", Kind::Normal, act(WallStep::Rest(Step::PlaylistSelect(if selected <= 1 { None } else { Some(selected - 2) }))));
        ui.center(&format!("{} {}/{}", local("Composition", "Composition"), selected + 1, count + 1), current, 12., 500, ui.c.text);
        ui.button(next, None, "▶", Kind::Normal, act(WallStep::Rest(Step::PlaylistSelect(if selected < count { Some(selected) } else { e.selected_playlist }))));
        let actions = row(&mut a);
        for (button, (label, step)) in actions.columns(4, 6.).into_iter().zip([
            (local("Add", "Ajouter"), Step::PlaylistAdd),
            (local("Up", "Monter"), Step::PlaylistMove(-1)),
            (local("Down", "Descendre"), Step::PlaylistMove(1)),
            (local("Remove", "Retirer"), Step::PlaylistRemove),
        ]) {
            ui.button(button, None, label, Kind::Normal, act(WallStep::Rest(step)));
        }
        let enabled = ui.st.extras.kept.rest.screensaver.enabled;
        ui.button(
            row(&mut a),
            None,
            if enabled { local("Disable Opaline rest", "Désactiver la veille Opaline") } else { local("Enable Opaline rest", "Activer la veille Opaline") },
            if enabled { Kind::Quiet } else { Kind::Primary },
            act(WallStep::Rest(if enabled { Step::DisableRest } else { Step::EnableRest })),
        );
    }
    let mut actions = row(&mut a);
    let half = (actions.w - 8.) / 2.;
    ui.button(actions.cut_left(half), None, local("Reset this destination", "Réinitialiser cette destination"), Kind::Quiet, act(WallStep::Rest(Step::Reset)));
    actions.cut_left(8.);
    if e.at == 1 {
        ui.button(actions, None, local("Export Win+L PNG", "Exporter PNG Win+L"), Kind::Normal, act(WallStep::Rest(Step::Export)));
    }
    if e.at == 1 {
        ui.button(
            row(&mut a),
            None,
            local("Windows lock screen settings · restore manually", "Réglages verrouillage Windows · retour manuel"),
            Kind::Quiet,
            act(WallStep::Rest(Step::OpenLockSettings)),
        );
    }
    if let Some(path) = e.current_export() {
        ui.button(row(&mut a), Some(g::FOLDER), &format!("{} · {}", local("Open exported PNG", "Ouvrir le PNG exporté"), path.display()), Kind::Normal, act(WallStep::Rest(Step::OpenExport)));
        ui.button(
            row(&mut a),
            None,
            if e.applying { local("Applying Win+L image…", "Application Win+L en cours…") } else { local("Apply exported PNG to Win+L background", "Appliquer le PNG au fond Win+L") },
            Kind::Primary,
            act(WallStep::Rest(Step::ApplyLock)),
        );
    }
    ui.text(
        local(
            if e.at == 0 { "Saving stores the composition; use the separate button to enable rest." } else { "Windows keeps its native clock and sign-in controls." },
            if e.at == 0 { "Enregistrer conserve la composition ; active la veille avec son bouton séparé." } else { "Windows garde son heure et ses contrôles natifs." },
        ),
        row(&mut a),
        11.,
        400,
        ui.c.dim,
    );
}

fn adjusted(value: u8, delta: i16, max: u8) -> Percent {
    Percent::new((value as i16 + delta).clamp(0, max as i16) as u8)
}

fn adjust(e: &mut Editor, value: Value, delta: i16) -> bool {
    if value == Value::Veil {
        let c = e.composition_mut();
        c.veil = adjusted(c.veil.get(), delta, 100);
        return true;
    }
    let key = if e.at == 0 { e.selected_screen.clone() } else { String::new() };
    let image = e.image_mut();
    let mut framing = image.framing(&key);
    match value {
        Value::Zoom => framing.zoom = Zoom::new((framing.zoom.get() as i16 + delta * 5).clamp(100, 400) as u16),
        Value::X => framing.position.x = adjusted(framing.position.x.get(), delta, 100),
        Value::Y => framing.position.y = adjusted(framing.position.y.get(), delta, 100),
        Value::Left => framing.crop.left = adjusted(framing.crop.left.get(), delta, 99),
        Value::Top => framing.crop.top = adjusted(framing.crop.top.get(), delta, 99),
        Value::Right => framing.crop.right = adjusted(framing.crop.right.get(), delta, 99),
        Value::Bottom => framing.crop.bottom = adjusted(framing.crop.bottom.get(), delta, 99),
        Value::Veil => unreachable!(),
    }
    framing.crop = framing.crop.normalized();
    if image.set_framing(&key, framing) {
        true
    } else {
        e.notice = Some(local("Limit of 16 screens per image reached.", "Limite de 16 écrans par image atteinte."));
        false
    }
}

impl App {
    pub(super) fn rest_step(&mut self, step: Step) {
        let e = &mut self.st.extras.walls.rest;
        let mut changed = false;
        let mut saved = false;
        match step {
            Step::Open => {
                e.loaded(&self.st.extras.kept.rest);
            }
            Step::Close => {
                e.abandon();
            }
            Step::Destination(at) if at < 2 => {
                e.pick_serial = e.pick_serial.wrapping_add(1);
                e.at = at;
                e.slot = 0;
                e.notice = None;
            }
            Step::Destination(_) => return,
            Step::Ratio => {
                e.ratio = (e.ratio + 1) % 3;
                e.exported = None;
                for at in 0..2 {
                    e.queue(at, false);
                }
            }
            Step::Gallery(slot) => {
                if slot >= e.composition(e.at).layout.count() {
                    return;
                }
                e.slot = slot;
                e.pick_serial = e.pick_serial.wrapping_add(1);
                e.mode = 2;
                e.notice = None;
                self.st.extras.walls.manager = false;
            }
            Step::Local(slot) => {
                if e.mode != 1 || slot >= e.composition(e.at).layout.count() {
                    return;
                }
                if e.picker.is_some() {
                    e.notice = Some(local("A local photo selection is already running.", "Une sélection de photo locale est déjà en cours."));
                } else {
                    e.slot = slot;
                    e.pick_serial = e.pick_serial.wrapping_add(1);
                    let request = e.pick_serial;
                    let at = e.at;
                    let token = e.generation[at];
                    e.picker = Some((token, at, slot, request));
                    let post = self.link.post(|n| Msg::Extra(super::super::News::Rest(n)));
                    e.notice = Some(local("Choose a local photo…", "Choisis une photo locale…"));
                    util::thread("rest-pick", move || post(Event::Picked(token, at, slot, request, crate::pick::picture())));
                }
            }
            Step::Back => {
                e.mode = 1;
            }
            Step::Slot(slot) => {
                if slot >= e.composition(e.at).layout.count() {
                    return;
                }
                e.slot = slot;
                e.pick_serial = e.pick_serial.wrapping_add(1);
            }
            Step::Screen => {
                if e.at != 0 {
                    return;
                }
                let current = self.st.displays.iter().position(|display| display.key == e.selected_screen);
                let next = if e.selected_screen.is_empty() { self.st.displays.first() } else { current.and_then(|index| self.st.displays.get(index + 1)) };
                e.selected_screen = next.map_or(String::new(), |display| display.key.clone());
                e.screen_size = next.and_then(|display| {
                    util::monitors().into_iter().find(|monitor| monitor.id == display.monitor && monitor.w > 0 && monitor.h > 0).map(|monitor| (monitor.w as u32, monitor.h as u32))
                });
                e.pick_serial = e.pick_serial.wrapping_add(1);
                changed = true;
            }
            Step::ResetScreen => {
                if e.at != 0 || e.selected_screen.is_empty() {
                    return;
                }
                let key = e.selected_screen.clone();
                e.image_mut().reset_framing(&key);
                changed = true;
            }
            Step::Layout => {
                let c = e.composition_mut();
                c.layout = match c.layout {
                    Layout::OneImage => Layout::TwoImages,
                    Layout::TwoImages => Layout::ThreeImages,
                    Layout::ThreeImages => Layout::FourImages,
                    Layout::FourImages => Layout::OneImage,
                };
                let count = c.layout.count();
                e.slot = e.slot.min(count - 1);
                changed = true;
            }
            Step::Remove => {
                e.image_mut().id = None;
                changed = true;
            }
            Step::Adjust(value, delta) => {
                changed = adjust(e, value, delta);
            }
            Step::Clock => {
                if e.at == 0 {
                    e.draft.screensaver.show_clock ^= true;
                }
            }
            Step::Date => {
                if e.at == 0 {
                    e.draft.screensaver.show_date ^= true;
                }
            }
            Step::Week => {
                if e.at == 0 {
                    e.draft.screensaver.show_week ^= true;
                }
            }
            Step::Interval => {
                if e.at == 0 {
                    const OPTIONS: [u16; 6] = [0, 1, 5, 15, 30, 60];
                    let current = e.draft.screensaver.interval_minutes;
                    let next = OPTIONS.iter().position(|&n| n == current).map_or(0, |i| (i + 1) % OPTIONS.len());
                    e.draft.screensaver.interval_minutes = OPTIONS[next];
                }
            }
            Step::Shuffle => {
                if e.at == 0 {
                    e.draft.screensaver.shuffle ^= true;
                }
            }
            Step::Motion => {
                if e.at == 0 {
                    e.draft.screensaver.motion ^= true;
                }
            }
            Step::PlaylistSelect(index) => {
                if e.at != 0 || index.is_some_and(|i| i >= e.draft.screensaver.playlist.len()) {
                    return;
                }
                if e.selected_playlist != index {
                    e.selected_playlist = index;
                    e.slot = 0;
                    e.pick_serial = e.pick_serial.wrapping_add(1);
                    changed = true;
                }
            }
            Step::PlaylistAdd => {
                if e.at != 0 {
                    return;
                }
                if e.draft.screensaver.playlist.len() >= 24 {
                    e.notice = Some(local("The playlist is full (24 additional compositions).", "Liste pleine (24 compositions supplémentaires)."));
                } else if !e.complete(0) || !e.composition(0).complete() {
                    e.notice = Some(local("Finish the current preview before adding it.", "Termine l’aperçu courant avant de l’ajouter."));
                } else {
                    let item = e.composition(0).clone();
                    e.draft.screensaver.playlist.push(item);
                    e.validated_rest.push(None);
                    e.failed_rest_screens.push(HashMap::new());
                    e.selected_playlist = Some(e.draft.screensaver.playlist.len() - 1);
                    e.slot = 0;
                    changed = true;
                }
            }
            Step::PlaylistMove(delta) => {
                if e.at != 0 {
                    return;
                }
                if let Some(i) = e.selected_playlist {
                    let target = i as isize + delta as isize;
                    if target >= 0 && (target as usize) < e.draft.screensaver.playlist.len() {
                        e.draft.screensaver.playlist.swap(i, target as usize);
                        e.validated_rest.swap(i + 1, target as usize + 1);
                        e.failed_rest_screens.swap(i + 1, target as usize + 1);
                        e.selected_playlist = Some(target as usize);
                        changed = true;
                    }
                }
            }
            Step::PlaylistRemove => {
                if e.at != 0 {
                    return;
                }
                if let Some(i) = e.selected_playlist.filter(|&i| i < e.draft.screensaver.playlist.len()) {
                    e.draft.screensaver.playlist.remove(i);
                    e.validated_rest.remove(i + 1);
                    e.failed_rest_screens.remove(i + 1);
                    e.selected_playlist = None;
                    e.slot = 0;
                    changed = true;
                }
            }
            Step::Save => {
                let at = e.at;
                if !e.complete(at) || at == 0 && !e.reset_allowed[0] && !e.valid_rest() {
                    e.notice = Some(local("Finish every composition and its preview before saving.", "Termine chaque composition et son aperçu avant d’enregistrer."));
                } else {
                    if at == 0 {
                        self.st.extras.kept.rest.screensaver = e.draft.screensaver.clone();
                    } else {
                        self.st.extras.kept.rest.lock_screen = e.draft.lock_screen.clone();
                    }
                    e.notice = Some(local("Local save requested.", "Enregistrement local demandé."));
                    saved = true;
                }
            }
            Step::Reopen => {
                if e.at == 0 {
                    e.draft.screensaver = self.st.extras.kept.rest.screensaver.clone();
                    e.validated_rest =
                        std::iter::once(&e.draft.screensaver.composition).chain(e.draft.screensaver.playlist.iter()).map(|composition| composition.complete().then(|| composition.clone())).collect();
                    e.failed_rest_screens = vec![HashMap::new(); e.validated_rest.len()];
                    if e.selected_playlist.is_some_and(|i| i >= e.draft.screensaver.playlist.len()) {
                        e.selected_playlist = None;
                    }
                } else {
                    e.draft.lock_screen = self.st.extras.kept.rest.lock_screen.clone();
                }
                e.slot = e.slot.min(e.composition(e.at).layout.count() - 1);
                changed = true;
            }
            Step::Cancel => {
                e.draft = self.st.extras.kept.rest.clone();
                e.abandon();
            }
            Step::Reset => {
                if e.at == 0 {
                    e.draft.screensaver = Default::default();
                    e.selected_playlist = None;
                    e.validated_rest = vec![None];
                    e.failed_rest_screens = vec![HashMap::new()];
                } else {
                    e.draft.lock_screen = Default::default();
                }
                e.slot = 0;
                e.reset_allowed[e.at] = true;
                changed = true;
            }
            Step::EnableRest => {
                if e.valid_rest() {
                    e.draft.screensaver.enabled = true;
                    self.st.extras.kept.rest.screensaver = e.draft.screensaver.clone();
                    e.notice = Some(local("Opaline rest enabled after 5 minutes of inactivity.", "Veille Opaline activée après 5 min d’inactivité."));
                    saved = true;
                } else {
                    e.notice = Some(local("A valid Opaline preview is required to enable rest.", "Un aperçu Opaline valide est nécessaire pour activer la veille."));
                }
            }
            Step::DisableRest => {
                if e.at == 0 {
                    e.draft.screensaver.enabled = false;
                    self.st.extras.kept.rest.screensaver.enabled = false;
                    e.notice = Some(local("Opaline rest disabled.", "Veille Opaline désactivée."));
                    saved = true;
                }
            }
            Step::Export => {
                let at = e.at;
                if at != 1 || !e.complete(at) || e.composition(at).primary.id.is_none() {
                    e.notice = Some(local("A valid Windows preview is required for export.", "Un aperçu Windows valide est nécessaire pour exporter."));
                } else {
                    let c = e.composition(at).clone();
                    let post = self.link.post(|n| Msg::Extra(super::super::News::Rest(n)));
                    e.notice = Some(local("Exporting PNG…", "Export PNG en cours…"));
                    let size = dimensions(e.ratio, true);
                    let token = e.generation[at];
                    util::thread("rest-export", move || post(Event::Exported(token, walls::rest::export(&c, size))));
                }
            }
            Step::OpenExport => {
                if let Some(path) = e.current_export().filter(|path| path.is_file()) {
                    util::open(&path.to_string_lossy());
                }
            }
            Step::ApplyLock => {
                if e.applying {
                    e.notice = Some(local("Win+L application is already running.", "Application Win+L déjà en cours."));
                } else if let Some(path) = e.current_export().filter(|path| path.is_file()).cloned() {
                    let token = e.generation[1];
                    let post = self.link.post(|n| Msg::Extra(super::super::News::Rest(n)));
                    e.applying = true;
                    e.notice = Some(local("Applying Win+L background…", "Application du fond Win+L en cours…"));
                    if std::thread::Builder::new()
                        .name("rest-lock".into())
                        .spawn(move || {
                            let result = apply_lock_png(&path);
                            post(Event::Applied(token, path, result));
                        })
                        .is_err()
                    {
                        e.applying = false;
                        e.notice = Some(local("Cannot start Win+L application. PNG kept.", "Impossible de lancer l’application Win+L. PNG conservé."));
                    }
                } else {
                    e.notice = Some(local("Export a current PNG before applying it to Win+L.", "Exporte un PNG à jour avant de l’appliquer à Win+L."));
                }
            }
            Step::OpenLockSettings => {
                if e.at == 1 {
                    util::open("ms-settings:lockscreen");
                }
            }
        }
        if changed {
            if !matches!(step, Step::Reset) {
                e.reset_allowed[e.at] = false;
            }
            e.queue(e.at, false);
        }
        if saved {
            self.keep_extras();
        }
        self.rest_start_render();
        self.dirty |= topic::VIEW;
    }

    pub(super) fn rest_select(&mut self, pick: Pick) {
        if !self.st.extras.walls.rest.selecting() {
            return;
        }
        let Pick::Picture(id) = pick else {
            self.st.extras.walls.rest.notice = Some(local("Choose a still gallery image.", "Choisis une image fixe de la galerie."));
            return;
        };
        if ["we-", "sw-", "cv-"].iter().any(|prefix| id.starts_with(prefix)) {
            let path = still_thumbnail(&self.st.extras.walls, &id);
            if path.is_none() {
                self.st.extras.walls.rest.notice = Some(local("No still thumbnail is available for this animated item.", "Aucune vignette fixe disponible pour cet élément animé."));
                return;
            }
            let e = &mut self.st.extras.walls.rest;
            if e.picker.is_some() {
                e.notice = Some(local("A local photo import is already running.", "Un import de photo locale est déjà en cours."));
                return;
            }
            let at = e.at;
            let slot = e.slot;
            let token = e.generation[at];
            e.pick_serial = e.pick_serial.wrapping_add(1);
            let request = e.pick_serial;
            e.mode = 1;
            e.picker = Some((token, at, slot, request));
            e.notice = Some(local("Importing a still thumbnail, not its animation…", "Import de la vignette fixe, sans animation…"));
            let path = path.expect("checked thumbnail");
            let post = self.link.post(|n| Msg::Extra(super::super::News::Rest(n)));
            util::thread("rest-thumbnail", move || post(Event::Imported(token, at, slot, request, walls::rest::import_local(std::path::Path::new(&path)))));
            return;
        }
        if !model::valid_id(&id) || self.st.extras.walls.picture(&id).is_none() {
            self.st.extras.walls.rest.notice = Some(local("This image cannot be used here.", "Cette image ne peut pas être utilisée ici."));
            return;
        }
        let e = &mut self.st.extras.walls.rest;
        e.image_mut().id = Some(id);
        let at = e.at;
        e.mode = 1;
        e.reset_allowed[at] = false;
        e.queue(at, true);
        self.rest_start_render();
    }

    fn rest_start_render(&mut self) {
        let e = &mut self.st.extras.walls.rest;
        if e.busy.is_some() {
            return;
        }
        let at = [e.at, 1 - e.at].into_iter().find(|&at| e.queued[at]);
        let Some(at) = at else { return };
        e.queued[at] = false;
        let allow_fetch = std::mem::take(&mut e.fetch[at]);
        let token = e.generation[at];
        let composition = if at == 0 && !e.selected_screen.is_empty() { e.composition(at).for_display(&e.selected_screen) } else { e.composition(at).clone() };
        e.busy = Some((token, at));
        let post = self.link.post(|n| Msg::Extra(super::super::News::Rest(n)));
        let size = preview_dimensions(e, at);
        util::thread("rest-preview", move || post(Event::Preview(token, at, walls::rest::render(&composition, size, allow_fetch))));
    }

    pub(crate) fn rest_told(&mut self, event: Event) {
        let e = &mut self.st.extras.walls.rest;
        match event {
            Event::Preview(token, at, result) if at < 2 && e.busy == Some((token, at)) => {
                e.busy = None;
                if e.generation[at] == token {
                    match result {
                        Ok(p) => {
                            e.preview[at] = Some(Bitmap::new(p.w, p.h, p.bgra));
                            e.rendered[at] = Some(token);
                            e.failed[at] = false;
                            if at == 0 {
                                let index = e.selected_playlist.map_or(0, |i| i + 1);
                                let composition = e.composition(0).clone();
                                if let Some(validated) = e.validated_rest.get_mut(index) {
                                    *validated = Some(composition);
                                }
                                if let Some(failed) = e.failed_rest_screens.get_mut(index) {
                                    failed.remove(&e.selected_screen);
                                }
                            }
                            if at == e.at {
                                e.notice = None;
                            }
                        }
                        Err(_) => {
                            e.failed[at] = true;
                            if at == 0 {
                                let index = e.selected_playlist.map_or(0, |i| i + 1);
                                let sources = source_signature(e.composition(0));
                                if let Some(validated) = e.validated_rest.get_mut(index) {
                                    *validated = None;
                                }
                                if let Some(failed) = e.failed_rest_screens.get_mut(index) {
                                    failed.insert(e.selected_screen.clone(), sources);
                                }
                            }
                            if at == e.at {
                                e.notice = Some(local("Image unavailable. Last valid preview kept; saving is blocked.", "Image indisponible. Dernier aperçu conservé ; enregistrement bloqué."));
                            }
                        }
                    }
                }
            }
            Event::Preview(..) => return,
            Event::Exported(token, _) if token != e.generation[1] => return,
            Event::Exported(_, result) => match result {
                Ok(path) => {
                    e.exported = Some(path);
                    e.exported_generation = Some(e.generation[1]);
                    if e.at == 1 {
                        e.notice = Some(local("PNG exported. Windows settings unchanged.", "PNG exporté. Réglages Windows inchangés."));
                    }
                }
                Err(_) => {
                    if e.at == 1 {
                        e.notice = Some(local("PNG export failed; composition kept.", "Échec de l’export PNG ; composition conservée."));
                    }
                }
            },
            Event::Applied(token, path, result) => {
                e.applying = false;
                if token == e.generation[1] && e.exported.as_ref() == Some(&path) && e.exported_generation == Some(token) && e.at == 1 {
                    e.notice = Some(match result {
                        LockResult::Applied => local("Windows accepted the Win+L image. Check it on the lock screen.", "Windows a accepté l’image Win+L. Vérifie le rendu au verrouillage."),
                        LockResult::Unsupported => local(
                            "Windows does not support direct application here. Use the PNG and lock screen settings.",
                            "Application directe non prise en charge. Utilise le PNG et les réglages de verrouillage.",
                        ),
                        LockResult::Failed => {
                            local("Windows did not apply the image. PNG kept; use lock screen settings.", "Windows n’a pas appliqué l’image. PNG conservé ; utilise les réglages de verrouillage.")
                        }
                    });
                }
            }
            Event::Picked(token, at, slot, request, path) => {
                if !e.picker_is_current(token, at, slot, request) {
                    if e.picker == Some((token, at, slot, request)) {
                        e.picker = None;
                    }
                } else if let Some(path) = path {
                    let post = self.link.post(|n| Msg::Extra(super::super::News::Rest(n)));
                    e.notice = Some(local("Importing local photo…", "Import de la photo locale…"));
                    util::thread("rest-import", move || post(Event::Imported(token, at, slot, request, walls::rest::import_local(std::path::Path::new(&path)))));
                } else {
                    e.picker = None;
                    e.notice = Some(local("Local photo selection cancelled.", "Sélection de photo locale annulée."));
                }
            }
            Event::Imported(token, at, slot, request, result) => {
                let current = e.picker_is_current(token, at, slot, request);
                if e.picker == Some((token, at, slot, request)) {
                    e.picker = None;
                }
                match (current, result) {
                    (true, Ok(id)) => {
                        e.image_mut().id = Some(id);
                        e.reset_allowed[at] = false;
                        e.queue(at, false);
                        e.notice = Some(local("Local photo copied. Save after the preview is ready.", "Photo locale copiée. Enregistre après l’aperçu."));
                    }
                    (false, Ok(id)) => walls::rest::discard_local(&id),
                    (true, Err(_)) => e.notice = Some(local("Local photo could not be imported. Previous image kept.", "Import impossible. Image précédente conservée.")),
                    (false, Err(_)) => {}
                }
            }
        }
        self.rest_start_render();
        self.dirty |= topic::VIEW;
    }
}

fn still_thumbnail(walls: &super::Walls, id: &str) -> Option<String> {
    walls.picture(id)?;
    walls.small.get(&Pick::Picture(id.to_owned())).filter(|path| std::path::Path::new(path).is_file()).cloned()
}

/// Local deterministic samples used by `--render walls=rest|lock[-portrait|-ultrawide|-three|-four|-week|-screen]`.
pub fn pose(st: &mut State, what: &str) {
    let pose_screen = if what == "rest-screen" {
        if st.displays.is_empty() {
            st.displays = vec![crate::state::Display { monitor: 1, key: "pose-screen".into(), name: "Sample screen".into() }];
        }
        st.displays[0].key.clone()
    } else {
        String::new()
    };
    let e = &mut st.extras.walls.rest;
    e.mode = 1;
    let (destination, ratio) = what.split_once('-').unwrap_or((what, ""));
    e.at = usize::from(destination == "lock");
    e.ratio = match ratio {
        "portrait" => 1,
        "ultrawide" => 2,
        _ => 0,
    };
    e.draft = Rest::default();
    e.draft.screensaver.show_week = ratio == "week";
    e.draft.screensaver.composition.primary.id = Some("ps-1".into());
    if ratio == "screen" && e.at == 0 {
        e.selected_screen = pose_screen.clone();
        e.screen_size = Some((1200, 1920));
        let mut framing = e.draft.screensaver.composition.primary.framing("");
        framing.zoom = Zoom::new(130);
        e.draft.screensaver.composition.primary.set_framing(&pose_screen, framing);
    }
    e.draft.lock_screen.composition.primary.id = Some("ps-2".into());
    e.draft.lock_screen.composition.layout = Layout::TwoImages;
    e.draft.lock_screen.composition.secondary.id = Some("ps-4".into());
    e.draft.lock_screen.composition.veil = Percent::new(18);
    let sample_layout = match ratio {
        "three" => Some(Layout::ThreeImages),
        "four" => Some(Layout::FourImages),
        _ => None,
    };
    if let Some(layout) = sample_layout {
        let composition = e.composition_mut();
        composition.layout = layout;
        for (index, id) in ["ps-1", "ps-2", "ps-3", "ps-4"].into_iter().enumerate().take(layout.count()) {
            composition.slot_mut(index).expect("pose slot").id = Some(id.into());
        }
    }
    for at in 0..2 {
        let (w, h) = preview_dimensions(e, at);
        let layout = e.composition(at).layout;
        let mut bgra = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let (index, zone_x, zone_y, zone_w, zone_h) = pose_zone(layout, w, h, x, y);
                let fy = zone_y as f32 / zone_h as f32;
                let ridge = 0.60 + (zone_x as f32 / zone_w as f32 * 8.).sin() * 0.035;
                let colors = [(29, 48, 91), (178, 93, 75), (59, 129, 117), (115, 77, 156)];
                let (r0, g0, b0): (u8, u8, u8) = colors[index];
                let (r, g, b) = if fy < ridge { (r0.saturating_add((fy * 70.) as u8), g0.saturating_add((fy * 45.) as u8), b0.saturating_add((fy * 35.) as u8)) } else { (r0 / 2, g0 / 2, b0 / 2) };
                let (r, g, b) = if at == 1 { ((u16::from(r) * 82 / 100) as u8, (u16::from(g) * 82 / 100) as u8, (u16::from(b) * 82 / 100) as u8) } else { (r, g, b) };
                bgra.extend([b, g, r, 255]);
            }
        }
        e.preview[at] = Some(Bitmap::new(w, h, bgra));
        e.rendered[at] = Some(e.generation[at]);
    }
}

fn pose_zone(layout: Layout, w: u32, h: u32, x: u32, y: u32) -> (usize, u32, u32, u32, u32) {
    let left = w / 2;
    let top = h / 2;
    match layout {
        Layout::OneImage => (0, x, y, w, h),
        Layout::TwoImages if w >= h && x >= left => (1, x - left, y, w - left, h),
        Layout::TwoImages if w >= h => (0, x, y, left, h),
        Layout::TwoImages if y >= top => (1, x, y - top, w, h - top),
        Layout::TwoImages => (0, x, y, w, top),
        Layout::ThreeImages if x < left => (0, x, y, left, h),
        Layout::ThreeImages if y < top => (1, x - left, y, w - left, top),
        Layout::ThreeImages => (2, x - left, y - top, w - left, h - top),
        Layout::FourImages if x < left && y < top => (0, x, y, left, top),
        Layout::FourImages if y < top => (1, x - left, y, w - left, top),
        Layout::FourImages if x < left => (2, x, y - top, left, h - top),
        Layout::FourImages => (3, x - left, y - top, w - left, h - top),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::{screen, state, Easel};
    use crate::ui::Ctx;

    #[test]
    fn drafts_and_selector_keep_destinations_independent() {
        let mut e = Editor::default();
        e.loaded(&Rest::default());
        e.draft.screensaver.composition.primary.id = Some("ps-231".into());
        e.at = 1;
        e.draft.lock_screen.composition.primary.id = Some("cl-1984.59".into());
        e.at = 0;
        e.queue(0, true);
        assert_eq!(e.draft.lock_screen.composition.primary.id.as_deref(), Some("cl-1984.59"));
        assert!(e.fetch[0] && !e.fetch[1]);
        assert!(!model::valid_id("cv-video"));
    }

    #[test]
    fn abandoned_two_image_draft_cannot_leak_into_offline_reopen() {
        let mut e = Editor::default();
        let mut saved = Rest::default();
        saved.screensaver.composition.primary.id = Some("ps-23".into());
        e.loaded(&saved);
        e.draft.screensaver.composition.layout = Layout::TwoImages;
        e.slot = 1;
        e.fetch[0] = true;
        e.preview[0] = Some(Bitmap::new(1, 1, vec![0, 0, 0, 255]));
        let old_token = e.generation[0];
        e.abandon();
        e.loaded(&saved);
        assert_eq!(e.slot, 0);
        assert_eq!(e.image().id.as_deref(), Some("ps-23"));
        assert_eq!(e.composition(0).layout, Layout::OneImage);
        assert!(e.fetch.iter().all(|allow| !allow));
        assert!(e.preview.iter().all(Option::is_none));
        assert_ne!(e.generation[0], old_token);
        assert!(e.queued[0]);
    }

    #[test]
    fn rest_render_keeps_lock_export_link() {
        let mut e = Editor::default();
        e.draft.screensaver.composition.primary.id = Some("ps-1".into());
        e.exported = Some(PathBuf::from("composition.png"));
        e.queue(0, false);
        assert_eq!(e.exported.as_deref(), Some(std::path::Path::new("composition.png")));
        e.queue(1, false);
        assert!(e.exported.is_none());
    }

    #[test]
    fn stale_export_is_not_eligible_and_apply_stays_busy_until_completion() {
        let mut e = Editor { at: 1, ..Default::default() };
        e.draft.lock_screen.composition.primary.id = Some("ps-1".into());
        e.rendered[1] = Some(e.generation[1]);
        e.exported = Some(PathBuf::from("composition.png"));
        e.exported_generation = Some(e.generation[1]);
        assert!(e.current_export().is_some());
        e.applying = true;
        e.queue(1, false);
        assert!(e.current_export().is_none());
        assert!(e.applying);
        e.abandon();
        e.loaded(&Rest::default());
        assert!(e.applying);
    }

    #[test]
    fn rest_activation_requires_valid_preview_but_deactivation_can_ignore_draft() {
        let mut e = Editor::default();
        e.draft.screensaver.composition.primary.id = Some("ps-1".into());
        assert!(!e.valid_rest());
        e.rendered[0] = Some(e.generation[0]);
        e.validated_rest = vec![Some(e.draft.screensaver.composition.clone())];
        e.failed_rest_screens = vec![HashMap::new()];
        assert!(e.valid_rest());
        e.draft.screensaver.composition.primary.id = None;
        e.reset_allowed[0] = true;
        assert!(!e.valid_rest());
    }

    #[test]
    fn whole_rest_draft_must_be_complete_and_rendered_before_save_or_enable() {
        let mut e = Editor::default();
        let mut saved = Rest::default();
        saved.screensaver.composition.primary.id = Some("ps-1".into());
        saved.screensaver.playlist.push(saved.screensaver.composition.clone());
        e.loaded(&saved);
        e.rendered[0] = Some(e.generation[0]);
        e.validated_rest[0] = Some(e.draft.screensaver.composition.clone());
        assert!(e.valid_rest());

        e.draft.screensaver.composition.primary.id = None;
        e.selected_playlist = Some(0);
        e.queue(0, false);
        e.rendered[0] = Some(e.generation[0]);
        e.validated_rest[1] = Some(e.draft.screensaver.playlist[0].clone());
        assert!(!e.valid_rest()); // Initial composition remains incomplete.

        e.draft.screensaver.composition.primary.id = Some("ps-1".into());
        e.draft.screensaver.playlist[0].primary.id = Some("ps-2".into());
        assert!(!e.valid_rest()); // Changed item has not rendered.
        e.validated_rest[1] = Some(e.draft.screensaver.playlist[0].clone());
        assert!(e.valid_rest());
        e.validated_rest[1] = None; // A failed preview cannot be bypassed by selecting initial.
        e.selected_playlist = None;
        e.rendered[0] = Some(e.generation[0]);
        assert!(!e.valid_rest());
        e.draft.screensaver.playlist.clear();
        e.validated_rest.pop(); // Removing the defective entry restores a valid draft.
        e.failed_rest_screens.pop();
        assert!(e.valid_rest());
    }

    #[test]
    fn rapid_playlist_navigation_preserves_unchanged_validation_but_failure_invalidates_it() {
        let mut saved = Rest::default();
        saved.screensaver.composition.primary.id = Some("ps-1".into());
        let mut next = saved.screensaver.composition.clone();
        next.primary.id = Some("ps-2".into());
        saved.screensaver.playlist.push(next);
        let mut e = Editor::default();
        e.loaded(&saved);
        assert!(e.validated_rest[0].is_some());
        e.selected_playlist = Some(0);
        e.queue(0, false);
        assert!(e.validated_rest[1].is_some());
        e.selected_playlist = None;
        e.queue(0, false);
        assert!(e.validated_rest.iter().all(Option::is_some));
        e.rendered[0] = Some(e.generation[0]);
        assert!(e.valid_rest());

        e.failed_rest_screens[1].insert("broken-screen".into(), source_signature(&e.draft.screensaver.playlist[0]));
        assert!(!e.valid_rest()); // Rendering the common view cannot hide a known screen error.
        e.failed_rest_screens[1].clear();
        assert!(e.valid_rest());

        e.selected_playlist = Some(0);
        e.queue(0, false);
        e.validated_rest[1] = None; // The selected preview failed.
        e.selected_playlist = None;
        e.queue(0, false);
        e.rendered[0] = Some(e.generation[0]);
        assert!(!e.valid_rest());
        e.draft.screensaver.playlist[0].primary.id = Some("ps-3".into());
        assert!(!e.valid_rest());
    }

    #[test]
    fn tab_switch_keeps_screen_render_ratio_and_unchanged_lock_export() {
        let mut editor = Editor { selected_screen: "screen-a".into(), screen_size: Some((1200, 1920)), ..Default::default() };
        editor.draft.screensaver.composition.primary.id = Some("ps-1".into());
        editor.draft.lock_screen.composition.primary.id = Some("ps-2".into());
        editor.rendered[1] = Some(editor.generation[1]);
        editor.exported = Some(PathBuf::from("composition.png"));
        editor.exported_generation = Some(editor.generation[1]);
        let rest_size = preview_dimensions(&editor, 0);
        assert!(rest_size.1 > rest_size.0);
        editor.at = 1; // Destination only; no new queue or generation.
        assert_eq!(preview_dimensions(&editor, 0), rest_size);
        assert_eq!(preview_dimensions(&editor, 1), dimensions(editor.ratio, false));
        assert!(editor.current_export().is_some());
        editor.at = 0;
        assert_eq!(editor.selected_screen, "screen-a");
        assert_eq!(editor.exported_generation, Some(editor.generation[1]));
    }

    #[test]
    fn new_source_clears_old_screen_failures_but_same_source_does_not() {
        let mut saved = Rest::default();
        saved.screensaver.composition.primary.id = Some("ps-1".into());
        let mut editor = Editor::default();
        editor.loaded(&saved);
        editor.failed_rest_screens[0].insert("disconnected".into(), source_signature(&editor.draft.screensaver.composition));
        editor.draft.screensaver.composition.primary.zoom = Zoom::new(130);
        editor.queue(0, false);
        assert!(editor.failed_rest_screens[0].contains_key("disconnected"));
        editor.draft.screensaver.composition.primary.id = Some("ps-2".into());
        editor.queue(0, false);
        assert!(editor.failed_rest_screens[0].is_empty());
        assert!(editor.validated_rest[0].is_none());
    }

    #[test]
    fn missing_animated_thumbnail_is_rejected_without_changing_the_image() {
        let mut walls = super::super::Walls::default();
        walls.rest.draft.screensaver.composition.primary.id = Some("ps-1".into());
        assert!(still_thumbnail(&walls, "we-demo").is_none());
        walls.small.insert(Pick::Picture("we-demo".into()), "Z:/missing-still.png".into());
        assert!(still_thumbnail(&walls, "we-demo").is_none());
        assert_eq!(walls.rest.draft.screensaver.composition.primary.id.as_deref(), Some("ps-1"));
    }

    #[test]
    fn picker_result_expires_on_tab_change_and_abandon() {
        let mut e = Editor::default();
        e.loaded(&Rest::default());
        let token = e.generation[0];
        let request = e.pick_serial.wrapping_add(1);
        e.pick_serial = request;
        e.picker = Some((token, 0, 0, request));
        assert!(e.picker_is_current(token, 0, 0, request));
        e.at = 1;
        e.pick_serial = e.pick_serial.wrapping_add(1);
        e.at = 0;
        assert!(!e.picker_is_current(token, 0, 0, request));
        e.abandon();
        assert!(!e.picker_is_current(token, 0, 0, request));
    }

    #[test]
    fn preview_and_export_ratios_match() {
        for ratio in 0..3 {
            let (pw, ph) = dimensions(ratio, false);
            let (ew, eh) = dimensions(ratio, true);
            assert_eq!(u64::from(pw) * u64::from(eh), u64::from(ph) * u64::from(ew));
        }
    }

    #[test]
    fn three_and_four_image_poses_cover_every_slot_without_changing_sources() {
        for (suffix, layout, expected) in [("three", Layout::ThreeImages, 3), ("four", Layout::FourImages, 4)] {
            for destination in ["rest", "lock"] {
                let mut st = state();
                pose(&mut st, &format!("{destination}-{suffix}"));
                let editor = &st.extras.walls.rest;
                let composition = editor.composition(editor.at);
                assert_eq!(composition.layout, layout);
                for slot in 0..expected {
                    assert_eq!(composition.slot(slot).and_then(|image| image.id.as_deref()), Some(["ps-1", "ps-2", "ps-3", "ps-4"][slot]));
                }
                assert!(composition.slot(expected).is_none());
                assert!(editor.preview[editor.at].is_some());
                let easel = Easel::new();
                let ctx = Ctx { w: 683., ..screen(384.) };
                let body_out = easel.draw(&st, ctx, (super::super::size(ctx).0, body_height(editor.at, false)), body);
                for slot in 0..expected {
                    assert!(body_out.spots.iter().any(|spot| matches!(spot.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::Slot(found)))) if found == slot)));
                    assert!(body_out.spots.iter().any(|spot| matches!(spot.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::Gallery(found)))) if found == slot)));
                    assert!(body_out.spots.iter().any(|spot| matches!(spot.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::Local(found)))) if found == slot)));
                }
            }
        }
        for (layout, positions) in [(Layout::ThreeImages, [(0, 0), (3, 0), (3, 3), (3, 3)]), (Layout::FourImages, [(0, 0), (3, 0), (0, 3), (3, 3)])] {
            for (index, (x, y)) in positions.into_iter().enumerate().take(layout.count()) {
                assert_eq!(pose_zone(layout, 4, 4, x, y).0, index);
            }
        }
    }

    #[test]
    fn week_pose_is_enabled_and_small_header_leaves_a_full_body_command() {
        let mut st = state();
        pose(&mut st, "rest-week");
        assert!(st.extras.walls.rest.draft.screensaver.show_week);
        let easel = Easel::new();
        for what in ["rest-week", "rest-portrait", "rest-ultrawide", "lock-three"] {
            pose(&mut st, what);
            let ctx = Ctx { w: 683., ..screen(384.) };
            let out = easel.draw(&st, ctx, super::super::size(ctx), draw);
            let (area, _) = out.body.expect("scrolling editor body");
            assert!(area.h >= BODY_ROW_HEIGHT, "{what}: only {} px of body", area.h);
        }
    }

    #[test]
    fn screen_pose_uses_fictitious_portrait_and_preserves_common_framing() {
        let mut st = state();
        pose(&mut st, "rest-screen");
        let editor = &st.extras.walls.rest;
        assert_eq!(editor.selected_screen, st.displays[0].key);
        let (w, h) = preview_dimensions(editor, 0);
        assert!(h > w);
        let image = &editor.draft.screensaver.composition.primary;
        assert_eq!(image.framing(&editor.selected_screen).zoom.get(), 130);
        assert_ne!(image.framing("").zoom.get(), 130);
        let easel = Easel::new();
        let ctx = Ctx { w: 683., ..screen(384.) };
        let out = easel.draw(&st, ctx, (super::super::size(ctx).0, body_height(0, false)), body);
        assert!(out.spots.iter().any(|spot| matches!(spot.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::Screen))))));
        assert!(out.spots.iter().any(|spot| matches!(spot.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::ResetScreen))))));
    }

    #[test]
    fn screen_adjustments_and_reset_do_not_change_common_framing_or_source() {
        let mut editor = Editor { selected_screen: "fake-screen".into(), screen_size: Some((1200, 1920)), ..Default::default() };
        editor.draft.screensaver.composition.primary.id = Some("ps-1".into());
        let before = editor.image().framing("");
        assert!(adjust(&mut editor, Value::Zoom, 1));
        assert!(adjust(&mut editor, Value::X, 5));
        assert!(editor.image().has_framing("fake-screen"));
        assert_ne!(editor.image().framing("fake-screen"), before);
        assert_eq!(editor.image().framing(""), before);
        assert_eq!(editor.image().id.as_deref(), Some("ps-1"));
        assert!(preview_dimensions(&editor, 0).1 > preview_dimensions(&editor, 0).0);
        editor.image_mut().reset_framing("fake-screen");
        assert!(!editor.image().has_framing("fake-screen"));
        assert_eq!(editor.image().framing("fake-screen"), before);
        editor.screen_size = None;
        assert_eq!(preview_dimensions(&editor, 0), dimensions(editor.ratio, false));
    }

    #[test]
    fn slot_selection_keeps_source_while_framing_can_change() {
        let mut editor = Editor::default();
        editor.draft.screensaver.composition.layout = Layout::FourImages;
        for slot in 0..4 {
            editor.slot = slot;
            editor.image_mut().id = Some(format!("ps-{}", slot + 1));
        }
        editor.slot = 2;
        editor.image_mut().zoom = Zoom::new(145);
        assert_eq!(editor.image().id.as_deref(), Some("ps-3"));
        assert_eq!(editor.draft.screensaver.composition.primary.id.as_deref(), Some("ps-1"));
        assert_eq!(editor.draft.screensaver.composition.quaternary.id.as_deref(), Some("ps-4"));
    }

    #[test]
    fn lock_success_requires_true_from_windows() {
        assert_eq!(lock_result(Ok(false), Ok(true)), LockResult::Unsupported);
        assert_eq!(lock_result(Ok(true), Ok(false)), LockResult::Failed);
        assert_eq!(lock_result(Ok(true), Ok(true)), LockResult::Applied);
    }

    #[test]
    fn body_rows_fit_reference_viewport_and_include_export_row() {
        let first_row_top = BODY_VERTICAL_MARGIN;
        assert_eq!(first_row_top, 5.);
        let last_row_bottom = |rows: f32| BODY_VERTICAL_MARGIN + rows * BODY_ROW_HEIGHT + (rows - 1.) * BODY_ROW_GAP;
        assert_eq!(body_height(0, false), 941.);
        assert_eq!(body_height(1, false), 668.);
        assert_eq!(body_height(1, true), 746.);
        assert_eq!(last_row_bottom(17.) + BODY_VERTICAL_MARGIN, body_height(1, false));
        assert_eq!(last_row_bottom(24.) + BODY_VERTICAL_MARGIN, body_height(0, false));
    }

    #[test]
    fn every_body_button_fits_at_a_real_wheel_position() {
        let easel = Easel::new();
        for what in ["rest", "rest-portrait", "lock", "lock-portrait"] {
            for (w, h) in [(683., 384.), (960., 540.), (1366., 768.)] {
                for exported in [false, true] {
                    if exported && what.starts_with("rest") {
                        continue;
                    }
                    let mut st = state();
                    pose(&mut st, what);
                    if exported {
                        let editor = &mut st.extras.walls.rest;
                        editor.exported = Some(PathBuf::from("composition.png"));
                        editor.exported_generation = Some(editor.generation[1]);
                    }
                    let ctx = Ctx { w, ..screen(h) };
                    let size = super::super::size(ctx);
                    let chrome = easel.draw(&st, ctx, size, draw);
                    let (area, total) = chrome.body.expect("scrolling editor body");
                    let content = easel.draw(&st, ctx, (size.0, total), body);
                    let buttons: Vec<_> = content.spots.iter().filter(|spot| matches!(spot.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(_))))).collect();
                    assert!(!buttons.is_empty(), "{what} {w}x{h} exported={exported}");
                    let mut seen = vec![false; buttons.len()];
                    let turn = crate::win::Wheel { delta: -120, fine: false };
                    let step = wheel_distance(turn, 3, area.h);
                    assert!(step > 0., "{what} {w}x{h}: wheel step must advance");
                    assert_eq!(wheel_distance(crate::win::Wheel { delta: -240, fine: false }, 3, area.h), 2. * step);
                    assert_eq!(wheel_distance(crate::win::Wheel { delta: 120, fine: false }, 3, area.h), -step);
                    assert_eq!(wheel_distance(crate::win::Wheel { delta: 0, fine: false }, 3, area.h), 0.);
                    assert_eq!(wheel_distance(crate::win::Wheel { delta: -120, fine: true }, 3, area.h), turn.distance(3, area.h));
                    if (w, h) == (683., 384.) {
                        assert_eq!(turn.distance(3, area.h), area.h);
                        assert!(step <= area.h - BODY_ROW_HEIGHT);
                    }
                    let limit = (total - area.h).max(0.);
                    let mut scroll = 0.;
                    loop {
                        for (visible, spot) in seen.iter_mut().zip(&buttons) {
                            *visible |= spot.r.y >= scroll && spot.r.bottom() <= scroll + area.h;
                        }
                        if scroll >= limit {
                            break;
                        }
                        scroll = (scroll + step).min(limit);
                    }
                    assert!(seen.iter().all(|visible| *visible), "{what} {w}x{h} exported={exported}: {seen:?}");
                }
            }
        }
    }

    #[test]
    fn editor_controls_fit_small_panels_and_both_poses_are_offline() {
        let easel = Easel::new();
        for what in ["rest", "lock"] {
            for (w, h) in [(683., 384.), (960., 540.), (1366., 768.)] {
                let mut st = state();
                pose(&mut st, what);
                let ctx = Ctx { w, ..screen(h) };
                let out = easel.draw(&st, ctx, super::super::size(ctx), draw);
                assert!(out.body.is_some_and(|(area, total)| total >= body_height(usize::from(what == "lock"), false).max(area.h)));
                assert!(out.spots.iter().any(|s| matches!(s.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::Save))))));
                let below = easel.draw(&st, ctx, (super::super::size(ctx).0, body_height(usize::from(what == "lock"), false)), body);
                assert!(below.spots.iter().any(|s| matches!(s.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::Reset))))));
                let gallery = |slot| below.spots.iter().find(|s| matches!(s.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::Gallery(found)))) if found == slot)).unwrap().r;
                assert!(below.spots.iter().any(|s| matches!(s.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::Local(0)))))));
                if what == "lock" {
                    assert!(gallery(0).w > 0.);
                    assert!(below.spots.iter().any(|s| matches!(s.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::Slot(1)))))));
                    assert!(below.spots.iter().any(|s| matches!(s.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::Local(1)))))));
                    assert!(below.spots.iter().any(|s| matches!(s.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::Export))))));
                    assert!(below.spots.iter().any(|s| matches!(s.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::OpenLockSettings))))));
                    st.extras.walls.rest.exported = Some(std::path::PathBuf::from("composition.png"));
                    st.extras.walls.rest.exported_generation = Some(st.extras.walls.rest.generation[1]);
                    let exported = easel.draw(&st, ctx, super::super::size(ctx), draw);
                    let (_, total) = exported.body.unwrap();
                    assert!(total >= body_height(1, true));
                    let after_export = easel.draw(&st, ctx, (super::super::size(ctx).0, total), body);
                    assert!(after_export
                        .spots
                        .iter()
                        .any(|s| { matches!(s.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::OpenExport)))) && s.r.h > 0. && s.r.bottom() <= total }));
                    assert!(after_export.spots.iter().any(|s| matches!(s.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::ApplyLock)))) && s.r.bottom() <= total));
                } else {
                    assert!(below.spots.iter().any(|s| matches!(s.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::EnableRest))))));
                    let clock = below.spots.iter().find(|s| matches!(s.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::Clock))))).unwrap().r;
                    let date = below.spots.iter().find(|s| matches!(s.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::Date))))).unwrap().r;
                    assert_eq!(clock.w, date.w);
                    st.extras.kept.rest.screensaver.enabled = true;
                    st.extras.walls.rest.draft.screensaver.composition.primary.id = None;
                    let invalid = easel.draw(&st, ctx, (super::super::size(ctx).0, body_height(0, false)), body);
                    assert!(invalid.spots.iter().any(|s| matches!(s.act, crate::state::Act::Extra(crate::extras::Do::Walls(WallStep::Rest(Step::DisableRest))))));
                }
            }
        }
    }
}
