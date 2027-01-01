//! Themes for everything at once: Smooth, the windows of other programs and the colours of Windows, and the mouse pointers.
//! What is done to the windows is in `smooth_extras::panes`.
use super::{Beat, Do, Extra, News};
use crate::app::{App, Tick};
use crate::jobs::Msg;
use crate::state::{Act, State, What};
use crate::ui::{g, Ctx, Kind, Role, Ui};
use crate::views::topic;
use smooth_compose::finish::Finish;
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::config::{Border, Config, Glass, Theme};
use smooth_core::extras::{Bars, Corners, Material, Outline};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_extras::kept::Yours;
use smooth_extras::lang::xt;
use smooth_extras::panes::{cursors, dress::liquid_strength, dress::Want, system, windhawk, Panes};
use smooth_motion::{Motion, Spring, Style};
use smooth_platform::image::Pixels;

const PAD: f32 = 18.0;
const GAP: f32 = 12.0;
const LINE: f32 = 34.0;
const BETWEEN: f32 = 10.0;
const ROUND: f32 = 12.0;
fn columns(width: f32) -> usize {
    if width < 640.0 {
        3
    } else {
        4
    }
}
const HIGH: f32 = 124.0;
/// The row where a theme is given to somebody.
const SHARE: f32 = 44.0;
/// The keys of the pictures of pointers begin with it.
pub const PICTURES: &str = "pointer:";
const PANEL: What = What::Extra(Extra::Themes);

/// A theme that is there already.
#[derive(Debug, PartialEq)]
pub struct Ready {
    material: Material,
    name: &'static str,
    theme: Theme,
    glass: Glass,
    border: Border,
    /// Empty: that of the wallpaper.
    accent: &'static str,
    second: &'static str,
    outline: Outline,
    bars: Bars,
    corners: Corners,
    sheer: u8,
    glass_all: bool,
    glass_shine: u8,
    glass_vivid: u8,
    line_width: u8,
    /// Liquid Glass tint (`""` = crystal, `"auto"` = accent, or `#rrggbb`).
    liquid_tint: &'static str,
    liquid_tint_strength: u8,
    liquid_refract: u8,
    tint: f32,
}
const fn ready(
    name: &'static str,
    (theme, glass, border, tint): (Theme, Glass, Border, f32),
    (accent, second): (&'static str, &'static str),
    (outline, bars, corners): (Outline, Bars, Corners),
    (sheer, glass_all, glass_shine, glass_vivid, line_width, liquid_refract): (u8, bool, u8, u8, u8, u8),
) -> Ready {
    Ready {
        material: Material::Classic,
        name,
        theme,
        glass,
        border,
        accent,
        second,
        outline,
        bars,
        corners,
        sheer,
        glass_all,
        glass_shine,
        glass_vivid,
        line_width,
        liquid_tint: "auto",
        liquid_tint_strength: 50,
        liquid_refract,
        tint,
    }
}
pub static ALL: [Ready; 20] = [
    ready("Liquid Glass", (Theme::Auto, Glass::Live, Border::Clear, 0.30), ("", ""), (Outline::Glass, Bars::Glass, Corners::Round), (14, true, 78, 170, 2, 82)),
    Ready {
        material: Material::Clay,
        ..ready("Soft Clay", (Theme::Light, Glass::Solid, Border::Normal, 0.90), ("#94523f", "#c89073"), (Outline::Thin, Bars::Colour, Corners::Round), (0, false, 0, 100, 1, 0))
    },
    Ready {
        material: Material::Aurora,
        ..ready("Aurora", (Theme::Dark, Glass::Live, Border::Normal, 0.84), ("#62f2ce", "#b594ff"), (Outline::Thick, Bars::Colour, Corners::Round), (0, false, 0, 100, 2, 0))
    },
    Ready {
        material: Material::Obsidian,
        ..ready("Obsidian", (Theme::Dark, Glass::Solid, Border::Normal, 0.95), ("#b1bfce", "#66758a"), (Outline::Thin, Bars::Windows, Corners::Small), (0, false, 0, 100, 1, 0))
    },
    Ready {
        material: Material::Cyberpunk,
        ..ready("Cyberpunk", (Theme::Dark, Glass::Solid, Border::Normal, 0.95), ("#2afaff", "#ff37a9"), (Outline::Thick, Bars::Colour, Corners::Square), (0, false, 0, 100, 3, 0))
    },
    Ready {
        material: Material::Paper,
        ..ready("Paper", (Theme::Light, Glass::Solid, Border::Normal, 0.95), ("#994329", "#ac8660"), (Outline::Thin, Bars::Windows, Corners::Small), (0, false, 0, 100, 1, 0))
    },
    Ready {
        material: Material::Bubble,
        ..ready("Bubble", (Theme::Light, Glass::Live, Border::Normal, 0.91), ("#7735a1", "#e36da3"), (Outline::Thick, Bars::Colour, Corners::Round), (0, false, 0, 114, 2, 0))
    },
    Ready {
        material: Material::FrutigerAero,
        ..ready("Frutiger Aero", (Theme::Light, Glass::Live, Border::Normal, 0.88), ("#005581", "#72b638"), (Outline::Thick, Bars::Colour, Corners::Round), (0, false, 0, 130, 2, 0))
    },
    Ready {
        material: Material::Pixel,
        ..ready("Pixel", (Theme::Dark, Glass::Solid, Border::Normal, 0.95), ("#ffce57", "#b58aff"), (Outline::Thick, Bars::Colour, Corners::Square), (0, false, 0, 100, 3, 0))
    },
    Ready {
        material: Material::Zen,
        ..ready("Zen", (Theme::Light, Glass::Solid, Border::Normal, 0.95), ("#346452", "#86a391"), (Outline::Thin, Bars::Windows, Corners::Small), (0, false, 0, 100, 1, 0))
    },
    ready("Wallpaper", (Theme::Auto, Glass::Live, Border::Normal, 0.62), ("", ""), (Outline::Thick, Bars::Colour, Corners::Windows), (0, false, 65, 155, 3, 0)),
    ready("Neon", (Theme::Dark, Glass::Live, Border::Normal, 0.7), ("#ff4fd8", "#27e0ff"), (Outline::Thick, Bars::Colour, Corners::Windows), (8, false, 65, 155, 3, 0)),
    ready("Night", (Theme::Dark, Glass::Live, Border::Normal, 0.75), ("#6c8cff", "#a56cff"), (Outline::Thick, Bars::Colour, Corners::Windows), (0, false, 65, 155, 3, 0)),
    ready("Sunset", (Theme::Dark, Glass::Live, Border::Normal, 0.65), ("#ff9e64", "#f7567c"), (Outline::Thick, Bars::Colour, Corners::Windows), (0, false, 65, 155, 3, 0)),
    ready("Forest", (Theme::Dark, Glass::Live, Border::Normal, 0.65), ("#8fd18a", "#3fb8a0"), (Outline::Thick, Bars::Colour, Corners::Windows), (0, false, 65, 155, 3, 0)),
    ready("Dracula", (Theme::Dark, Glass::Live, Border::Normal, 0.7), ("#bd93f9", "#ff79c6"), (Outline::Thick, Bars::Colour, Corners::Windows), (0, false, 65, 155, 3, 0)),
    ready("Nord", (Theme::Dark, Glass::Live, Border::Normal, 0.7), ("#88c0d0", "#5e81ac"), (Outline::Thick, Bars::Colour, Corners::Windows), (0, false, 65, 155, 3, 0)),
    ready("Catppuccin", (Theme::Dark, Glass::Live, Border::Normal, 0.65), ("#cba6f7", "#89b4fa"), (Outline::Thick, Bars::Colour, Corners::Windows), (0, false, 65, 155, 3, 0)),
    ready("Daylight", (Theme::Light, Glass::Live, Border::Normal, 0.6), ("#2f6fed", "#7a4ff0"), (Outline::Thin, Bars::Colour, Corners::Windows), (0, false, 65, 155, 2, 0)),
    ready("Rose", (Theme::Light, Glass::Live, Border::Normal, 0.55), ("#d6457f", "#f08a5d"), (Outline::Thin, Bars::Colour, Corners::Windows), (0, false, 65, 155, 2, 0)),
];
/// Curated Liquid Glass tints: `(config value, swatch display name)`.
pub const LIQUID_TINTS: &[(&str, &str)] =
    &[("auto", "Accent"), ("", "Off"), ("#60a5fa", "Ice blue"), ("#38bdf8", "Cyan"), ("#a78bfa", "Amethyst"), ("#f472b6", "Rose"), ("#34d399", "Emerald"), ("#fbbf24", "Amber"), ("#1e293b", "Smoked")];
impl Ready {
    pub(super) fn put(&self, c: &mut Config) {
        (c.look.theme, c.look.glass, c.look.border, c.look.accent, c.look.tint) = (self.theme, self.glass, self.border, self.accent.into(), self.tint);
        let x = &mut c.extras;
        x.material = self.material;
        (x.outline, x.blend, x.second, x.bars, x.corners, x.sheer, x.glass_all, x.glass_shine, x.glass_vivid, x.line_width, x.liquid_tint, x.liquid_tint_strength, x.liquid_refract) = (
            self.outline,
            true,
            self.second.into(),
            self.bars,
            self.corners,
            self.sheer,
            self.glass_all,
            self.glass_shine,
            self.glass_vivid,
            self.line_width,
            self.liquid_tint.into(),
            self.liquid_tint_strength,
            self.liquid_refract,
        );
        x.follow = true;
    }
    fn on(&self, c: &Config) -> bool {
        let norm = |mut cfg: Config| {
            if self.outline == Outline::Glass && cfg.extras.outline == Outline::Glass {
                (cfg.extras.liquid_tint, cfg.extras.liquid_tint_strength, cfg.extras.liquid_refract) = (String::new(), 0, 0);
            }
            Yours::of(&cfg)
        };
        let mut target = c.clone();
        self.put(&mut target);
        if self.material != Material::Classic && c.look.accent.is_empty() && c.extras.second.is_empty() {
            target.look.accent.clear();
            target.extras.second.clear();
        }
        norm(c.clone()) == norm(target)
    }
}
fn name(t: &Ready) -> &'static str {
    match t.name {
        "Wallpaper" => xt("Like the wallpaper"),
        "Neon" => xt("Neon"),
        "Night" => xt("Night"),
        "Sunset" => xt("Sunset"),
        "Forest" => xt("Forest"),
        "Daylight" => xt("Daylight"),
        "Rose" => xt("Rose"),
        own => own,
    }
}

#[derive(Clone, Debug)]
pub enum Step {
    /// To the themes, or to the pointers.
    Side(bool),
    MatchWallpaper,
    /// One of those above. `None`: how it was before.
    Wear(Option<usize>),
    /// The code of how it looks now goes to the clipboard.
    Copy,
    /// A code from there is put on.
    Paste,
    /// The last one that came as a code.
    Shared,
    /// One of the sets. `None`: those from before.
    Pointers(Option<usize>),
    AddPointers,
    /// Opt-in Windhawk `OS26 Liquid Glass` Explorer bridge.
    DeepGlass(bool),
}
/// What came of a code.
#[derive(Clone, Copy, Default, PartialEq)]
enum Share {
    #[default]
    Nothing,
    Copied,
    NoCode,
}
/// What there is to see. A part of the state.
#[derive(Default)]
pub struct Themes {
    preview: Option<usize>,
    pub seconds: f32,
    pointers: bool,
    sets: Vec<cursors::Set>,
    now: Option<cursors::Before>,
    trouble: bool,
    share: Share,
    pub windhawk: windhawk::Status,
    pub wh_busy: bool,
    pub wh_err: bool,
    /// Why.
    pub wh_why: String,
}
#[derive(Default)]
pub struct Own {
    panes: Option<(Panes, Want)>,
    told: Option<system::Wish>,
    open: bool,
    probed: bool,
}

fn act(s: Step) -> Act {
    Act::Extra(Do::Themes(s))
}
pub fn title() -> String {
    xt("Themes").into()
}
pub fn key(st: &State) -> (String, String) {
    ("themes".into(), st.extras.themes.pointers.to_string())
}
fn count(st: &State) -> usize {
    if st.extras.themes.pointers {
        st.extras.themes.sets.len() + 1
    } else {
        ALL.len() + 1 + st.extras.kept.shared.is_some() as usize
    }
}
pub fn size(ctx: Ctx) -> (f32, f32) {
    let height = PAD * 2.0 + LINE * 3.0 + 46.0 + 38.0 + SHARE + 8.0 + GAP * 5.0 + 3.0 * (HIGH + BETWEEN) - BETWEEN;
    (740.0f32.min(ctx.w - 40.0), height.min((ctx.h - 90.0).max(380.0)).min(ctx.h - 24.0))
}
/// For `render`: `themes`, or `pointers`.
pub fn show(st: &mut State, pointers: bool) {
    let t = &mut st.extras.themes;
    t.pointers = pointers;
    if pointers {
        (t.sets, t.now) = (cursors::sets(), Some(cursors::now()));
    }
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let t = &st.extras.themes;
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut top = a.cut_top(LINE);
    ui.icon_button(top.cut_right(32.0).center(32.0, 32.0), g::CLOSE, xt("Close"), Act::Close);
    top.cut_right(10.0);
    ui.segments(top.cut_right(260.0), &[(xt("Themes").into(), !t.pointers, act(Step::Side(false))), (xt("Mouse pointers").into(), t.pointers, act(Step::Side(true)))]);
    if !t.pointers && top.w >= 240.0 {
        let label = "Smart Match";
        let width = (ui.p.measure(label, 13.0, 600) + 32.0).min(top.w - 100.0);
        top.cut_right(10.0);
        let kind = if st.extras.kept.match_before.is_some() { Kind::Primary } else { Kind::Normal };
        ui.button(top.cut_right(width), None, label, kind, act(Step::MatchWallpaper)).tip = Some(super::workspace::local("Follow wallpaper colors", "Suivre les couleurs du fond d’écran").into());
        top.cut_right(8.0);
    }
    ui.text(if t.pointers { xt("Mouse pointers") } else { xt("Themes") }, top, 18.0, 600, c.text);
    a.cut_top(GAP);
    let mut foot = a.cut_bottom(LINE);
    a.cut_bottom(GAP);
    let (label, to, says) = if t.pointers {
        let says = if t.trouble { xt("No mouse pointers in that folder") } else { xt("Files that end in .cur or .ani") };
        (xt("Add a folder"), act(Step::AddPointers), says)
    } else {
        let hint = match smooth_core::i18n::language_code() {
            "fr" => "Survolez pour essayer, cliquez pour garder l’aperçu",
            "en" => "Hover to preview, click to keep the preview open",
            _ => xt("Smooth, the windows and the colours of Windows change together"),
        };
        (xt("Adjust"), Act::Open(What::Settings(crate::state::Page::Extras)), hint)
    };
    if !t.pointers && st.extras.scenes.trial.is_some() {
        super::scenes::trial_buttons(ui, foot);
    } else {
        if !t.pointers {
            ui.button(foot.cut_right(110.0), None, super::workspace::local("Scenes", "Scènes"), Kind::Normal, Act::Open(What::Extra(Extra::Scenes)));
            foot.cut_right(8.0);
        }
        let wide = ui.p.measure(label, 13.0, 600) + 32.0;
        ui.button(foot.cut_right(wide), None, label, Kind::Normal, to);
        foot.cut_right(12.0);
        if let Some(preset) = t.preview.and_then(|i| ALL.get(i)).filter(|_| !t.pointers && st.contrast.is_none()) {
            // The strip responds immediately. The desktop follows after a short dwell.
            let mut cfg = st.cfg.clone();
            preset.put(&mut cfg);
            let dark = match preset.theme {
                Theme::Auto => c.dark,
                Theme::Dark => true,
                Theme::Light => false,
            };
            let mut sample = Palette::new(dark, Color::parse(preset.accent).unwrap_or(st.accent), preset.tint);
            shine(&cfg, &mut sample);
            let radius = 16.0 * preset.material.rounding();
            ui.p.fill(foot, radius, sample.solid);
            finish(preset.material, &sample).preview(ui.p, foot, radius, &sample, t.seconds);
            ui.p.stroke(foot, radius, 1.0, sample.rim.0);
            let mut row = foot.inset(12.0, 0.0);
            for icon in [g::BRUSH, g::PICTURE, g::LINK] {
                ui.p.icon(icon, row.cut_left(28.0), 15.0, sample.accent);
            }
            row.cut_left(10.0);
            ui.text(name(preset), row, 13.0, 600, sample.text);
        } else {
            ui.text(says, foot, 12.5, 400, c.dim);
        }
    }
    if !t.pointers {
        share(ui, a.cut_bottom(SHARE));
        a.cut_bottom(8.0);
        // Direct shortcut for Windhawk's OS26 Liquid Glass deep Explorer styler right inside Themes.
        let wh = a.cut_bottom(44.0);
        a.cut_bottom(8.0);
        ui.plate(wh, 12.0, c.card);
        let mut wi = wh.inset(12.0, 6.0);
        let (btn_lbl, btn_kind, btn_act, sub) = if t.windhawk.ready() {
            let on = st.cfg.extras.deep_glass && t.windhawk.active();
            let lbl = if t.wh_busy {
                xt("Applying…")
            } else if on {
                xt("Enabled")
            } else {
                xt("Enable")
            };
            let sub = if t.wh_err { trouble(t) } else { xt("Deep glass inside Explorer via Windhawk (asks admin)") };
            (lbl, if on { Kind::Primary } else { Kind::Normal }, act(Step::DeepGlass(!on)), sub)
        } else if t.windhawk.can_add {
            (tr("Install"), Kind::Normal, act(Step::DeepGlass(true)), adding(t))
        } else {
            (xt("Get Windhawk"), Kind::Normal, Act::Url("https://windhawk.net/".into()), xt("Optional: brings OS26 Liquid Glass inside Explorer"))
        };
        let bw = ui.p.measure(btn_lbl, 12.5, 600) + 34.0;
        ui.button(wi.cut_right(bw).center(bw, 30.0), None, btn_lbl, btn_kind, btn_act);
        wi.cut_right(10.0);
        ui.p.icon(g::BRUSH, wi.cut_left(22.0), 15.0, c.accent);
        wi.cut_left(8.0);
        ui.text(xt("OS26 Liquid Glass (Windhawk)"), wi.cut_top(16.0), 12.5, 600, c.text);
        ui.text(sub, wi, 11.5, 400, if t.wh_err { c.warn } else { c.dim });

        // Quick Liquid Glass tint swatches when Liquid Glass (or clear glass border) is active.
        if a.h >= HIGH + 44.0 && (st.cfg.extras.outline == Outline::Glass || st.cfg.look.border == Border::Clear) {
            let bar = a.cut_bottom(36.0);
            a.cut_bottom(8.0);
            ui.plate(bar, 12.0, c.card);
            let mut bi = bar.inset(12.0, 4.0);
            draw_tint_swatches(ui, &mut bi);
            ui.text(xt("Liquid Glass tint"), bi, 12.5, 600, c.text);
        }
    }
    let rows = count(st).div_ceil(columns(a.w));
    ui.out.body = Some((a, rows as f32 * (HIGH + BETWEEN) - BETWEEN));
}
fn share(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.plate(r, 12.0, c.card);
    let mut a = r.inset(12.0, 6.0);
    for (label, step) in [(tr("Paste"), Step::Paste), (tr("Copy"), Step::Copy)] {
        let w = ui.p.measure(label, 12.5, 600) + 34.0;
        ui.button(a.cut_right(w).center(w, 30.0), None, label, Kind::Normal, act(step));
        a.cut_right(8.0);
    }
    ui.p.icon(g::LINK, a.cut_left(22.0), 15.0, c.accent);
    a.cut_left(8.0);
    ui.text(xt("Share this theme"), a.cut_top(16.0), 12.5, 600, c.text);
    let (says, ink) = match st.extras.themes.share {
        Share::Nothing => (xt("Copy its code for a friend, or paste one you were given"), c.dim),
        Share::Copied => (xt("The code is copied. Your friend pastes it here"), c.dim),
        Share::NoCode => (xt("There is no theme code in what you copied"), c.warn),
    };
    ui.text(says, a, 11.5, 400, ink);
}
/// What is said while Windhawk is not there yet.
pub fn adding(t: &Themes) -> &'static str {
    if t.wh_busy {
        xt("Downloading and installing…")
    } else if t.wh_err {
        trouble(t)
    } else {
        xt("Smooth downloads Windhawk from its official site and turns it on (asks admin)")
    }
}
/// Why the switch for Windhawk did nothing.
pub fn trouble(t: &Themes) -> &'static str {
    match t.wh_why.as_str() {
        windhawk::COPIES => xt("Explorer is still copying files"),
        windhawk::NO_FILE => xt("Could not download Windhawk. Nothing was changed"),
        _ => xt("Cancelled or Windhawk could not be updated"),
    }
}
/// Draw clickable circular Liquid Glass tint swatches on the right side of `row`.
pub fn draw_tint_swatches(ui: &mut Ui, row: &mut Rect) {
    let (st, c) = (ui.st, ui.c);
    let cur = st.cfg.extras.liquid_tint.as_str();
    let total = LIQUID_TINTS.len() as f32 * 27.0;
    let q = row.cut_right(total);
    let mut x = q.right();
    for &(hex, label_en) in LIQUID_TINTS.iter().rev() {
        let r = rect(x - 26.0, q.cy() - 12.0, 24.0, 24.0);
        x -= 27.0;
        let on = cur.eq_ignore_ascii_case(hex);
        let col = if hex.is_empty() {
            Color::WHITE.alpha(if st.pal.dark { 0.08 } else { 0.60 })
        } else if hex == "auto" {
            st.accent
        } else {
            Color::parse(hex).unwrap_or(st.accent)
        };
        ui.p.circle(r.cx(), r.cy(), 9.0, col);
        if hex.is_empty() {
            ui.p.ring(r.cx(), r.cy(), 8.8, 1.2, 1.0, c.dim, c.dim);
            ui.p.contours(&[vec![(-6.7, 5.7), (5.7, -6.7), (6.7, -5.7), (-5.7, 6.7)].into_iter().map(|(x, y)| (12.0 + x, 12.0 + y)).collect()], r, c.dim);
        } else if hex == "auto" {
            ui.center("A", r, 10.5, 600, rgb(0x101014));
        }
        if on {
            ui.p.ring(r.cx(), r.cy(), 11.4, 1.8, 1.0, c.text, c.text);
        }
        let v = hex.to_string();
        let name = tint_name(label_en);
        let spot = ui.spot(r, name, 12.0, Act::Set(std::rc::Rc::new(move |cfg: &mut Config| cfg.extras.liquid_tint = v.clone())));
        spot.role = Role::Radio(on);
        spot.tip = Some(name.into());
    }
    row.cut_right(8.0);
}
fn tint_name(en: &str) -> &'static str {
    match en {
        "Accent" => tr("Accent"),
        "Ice blue" => xt("Ice blue"),
        "Cyan" => xt("Cyan"),
        "Amethyst" => xt("Amethyst"),
        "Rose" => xt("Rose"),
        "Emerald" => xt("Emerald"),
        "Amber" => xt("Amber"),
        "Smoked" => xt("Smoked"),
        _ => tr("Off"),
    }
}
/// The tint that is chosen, in words.
pub fn tint_now(cfg: &Config) -> &str {
    let own = cfg.extras.liquid_tint.as_str();
    LIQUID_TINTS.iter().find(|t| t.0.eq_ignore_ascii_case(own)).map_or(own, |t| tint_name(t.1))
}
/// Everything of the fork's settings that the glass of the bar and the panels is drawn with.
pub fn drawn(c: &Config) -> impl PartialEq + use<> {
    let x = &c.extras;
    ((x.material, x.outline, x.blend, x.second.clone()), (x.glass_shine, x.glass_vivid, x.liquid_refract), (x.liquid_tint.clone(), x.liquid_tint_strength), (x.glow, x.glow_strength))
}
pub fn body(ui: &mut Ui) {
    let st = ui.st;
    let a = ui.p.area();
    let across = columns(a.w);
    let one = (a.w - BETWEEN * (across - 1) as f32) / across as f32;
    for i in 0..count(st) {
        let r = rect((i % across) as f32 * (one + BETWEEN), (i / across) as f32 * (HIGH + BETWEEN), one, HIGH);
        // The first one is what was there before.
        let i = i.checked_sub(1);
        if st.extras.themes.pointers {
            pointers(ui, i, r);
        } else {
            // One that somebody sent comes right after it.
            let sent = st.extras.kept.shared.is_some();
            theme(ui, i.map(|i| if !sent { i } else { i.checked_sub(1).unwrap_or(ALL.len()) }), r);
        }
    }
}
/// The frame of a card with what is written on it.
fn card(ui: &mut Ui, r: Rect, label: &str, on: bool, act: Act) {
    let c = ui.c;
    ui.text(label, rect(r.x + 12.0, r.bottom() - 30.0, r.w - 24.0, 22.0), 12.5, if on { 600 } else { 400 }, c.text);
    if on {
        ui.p.stroke(r, ROUND, 2.0, c.accent);
        ui.p.circle(r.right() - 16.0, r.bottom() - 19.0, 8.0, c.accent);
        ui.p.icon(g::CHECK, rect(r.right() - 26.0, r.bottom() - 29.0, 20.0, 20.0), 9.0, c.on_accent);
    }
    let s = ui.spot(r, label, ROUND, act);
    s.role = Role::Radio(on);
}
fn theme(ui: &mut Ui, i: Option<usize>, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let shared = st.extras.kept.shared.as_ref();
    let worn = shared.is_some_and(|y| *y == Yours::of(&st.cfg));
    let on = match i {
        Some(i) => ALL.get(i).map_or(worn, |t| t.on(&st.cfg)),
        None => !worn && !ALL.iter().any(|t| t.on(&st.cfg)),
    };
    ui.plate(r, ROUND, c.card);
    let q = rect(r.x + 1.0, r.y + 1.0, r.w - 2.0, HIGH - 38.0);
    let w = rect(q.x + 22.0, q.y + 14.0, q.w - 44.0, q.h - 24.0);
    // How it would be with it on.
    let with = i.map(|i| {
        let mut c = st.cfg.clone();
        match (ALL.get(i), shared) {
            (Some(t), _) => {
                t.put(&mut c);
                let x = &st.cfg.extras;
                (c.extras.liquid_tint, c.extras.liquid_tint_strength) = (x.liquid_tint.clone(), x.liquid_tint_strength);
            }
            (None, Some(y)) => y.clone().put(&mut c),
            _ => {}
        }
        c
    });
    match &with {
        Some(cfg) => {
            let (l, t) = (&cfg.look, &cfg.extras);
            let dark = match l.theme {
                Theme::Dark => true,
                Theme::Light => false,
                Theme::Auto => st.pal.dark,
            };
            let first = Color::parse(&l.accent).unwrap_or(st.accent);
            let mut p = Palette::new(dark, first, l.tint);
            shine(cfg, &mut p);
            let x = smooth_core::extras::Extras { outline: t.outline, bars: t.bars, second: t.second.clone(), ..Default::default() };
            let want = Want::new(&x, &p);
            let ground = |k: Color| if dark { k.mix(Color::BLACK, 0.58) } else { k.mix(Color::WHITE, 0.52) };
            if t.material != Material::Classic {
                let radius = 10.0 * t.material.rounding();
                ui.p.fill_gradient(q, ROUND - 1.0, &[(0.0, ground(first)), (1.0, ground(want.line.1))], true);
                ui.p.fill(rect(w.x, w.y + 3.0, w.w, w.h), radius, Color::BLACK.alpha(0.24));
                ui.p.fill_gradient(w.inset(-1.5, -1.5), radius + 1.5, &[(0.0, p.rim.0), (1.0, p.rim.1)], true);
                finish(t.material, &p).preview(ui.p, w, radius, &p, st.extras.themes.seconds);
                for k in 0..3 {
                    ui.p.circle(w.x + 10.0 + k as f32 * 7.0, w.y + 9.0, 2.0, p.accent);
                }
            } else if t.outline == Outline::Glass {
                let custom = smooth_extras::panes::dress::liquid_color(t, &p);
                let ts = if custom.is_some() { liquid_strength(t) } else { 0.0 };
                let sky = custom.unwrap_or_else(|| if dark { first.mix(rgb(0x1f3a5f), 0.45) } else { first.mix(rgb(0xdbeafe), 0.55) });
                ui.p.fill_gradient(q, ROUND - 1.0, &[(0.0, ground(first)), (1.0, ground(sky))], true);
                ui.p.fill_gradient(w.inset(-1.8, -1.8), 7.8, &[(0.0, rgb(0x8ae0ff).alpha(0.75)), (0.5, want.line.0), (1.0, rgb(0xf5b2ff).alpha(0.62))], true);
                let base_fill = if dark { sky.mix(Color::WHITE, 0.14).alpha(0.76) } else { Color::WHITE.mix(sky, 0.22).alpha(0.80) };
                let fill = match custom {
                    Some(tc) if ts > 0.01 => base_fill.mix(tc, 0.45 * ts),
                    _ => base_fill,
                };
                ui.p.fill(w, 6.0, fill);
                ui.p.fill(rect(w.x, w.y, w.w, 13.0), 6.0, Color::WHITE.alpha(if dark { 0.22 } else { 0.46 }));
            } else {
                ui.p.fill_gradient(q, ROUND - 1.0, &[(0.0, ground(want.line.0)), (1.0, ground(want.line.1))], true);
                let line = if t.outline == Outline::Thick { 2.5 } else { 1.0 };
                ui.p.fill_gradient(w.inset(-line, -line), 6.0 + line, &[(0.0, want.line.0), (1.0, if t.outline == Outline::Thick { want.line.1 } else { want.line.0 })], true);
                let glass = if t.sheer > 0 { 0.86 } else { 1.0 };
                ui.p.fill(w, 6.0, ground(want.line.0).mix(p.solid, glass));
                ui.p.fill(rect(w.x, w.y, w.w, 13.0), 6.0, if t.bars == Bars::Glass { p.solid.mix(want.line.0, 0.3) } else { want.bar.mix(want.line.0, 0.12) });
            }
            for (k, long) in [(0.0, 0.52), (1.0, 0.36)] {
                ui.p.fill(rect(w.x + 9.0, w.y + 21.0 + k * 9.0, w.w * long, 4.0), 2.0, p.text.alpha(0.4));
            }
            ui.p.fill(rect(w.right() - 26.0, w.bottom() - 13.0, 18.0, 7.0), 3.5, first);
            match i.and_then(|i| ALL.get(i)) {
                Some(t) => card(ui, r, name(t), on, act(Step::Wear(i))),
                None => card(ui, r, xt("From a code"), on, act(Step::Shared)),
            }
        }
        None => {
            ui.p.icon('\u{E70F}', q, 24.0, c.dim);
            card(ui, r, xt("Your own"), on, act(Step::Wear(None)));
        }
    }
}
fn pointers(ui: &mut Ui, i: Option<usize>, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let t = &st.extras.themes;
    let kept = st.extras.kept.pointers.as_ref();
    ui.plate(r, ROUND, c.card);
    let (files, label) = match i {
        // As short as the names of the newer sets.
        Some(i) => (Some(&t.sets[i].files), t.sets[i].name.replace("(extra large)", "XL").replace("(large)", "L")),
        None => (kept.or(t.now.as_ref()).map(|b| &b.files), xt("Your own").to_string()),
    };
    let same = |f: Option<&cursors::Files>| f.zip(t.now.as_ref()).is_some_and(|(f, n)| *f == n.files);
    // Those from before are among the sets as well, mostly.
    let own = kept.is_none() || same(kept.map(|k| &k.files));
    let on = if i.is_none() { own } else { !own && same(files) };
    let q = rect(r.x, r.y + 6.0, r.w, HIGH - 40.0);
    let some = ["Arrow", "Hand", "Wait"].into_iter().filter_map(|k| files?.get(k)).collect::<Vec<_>>();
    // Pointers can be black or white.
    let ground = rect(q.x + 10.0, q.y + 4.0, q.w - 20.0, q.h - 8.0);
    ui.p.fill(ground, 8.0, rgb(0x7c8596));
    for (k, f) in some.iter().enumerate() {
        let at = rect(ground.x + ground.w * (k as f32 + 0.5) / some.len() as f32 - 18.0, ground.cy() - 18.0, 36.0, 36.0);
        if ui.p.sees(at) {
            if let Some(b) = st.icon(&format!("{PICTURES}{f}")) {
                ui.p.image(&b, at, 0.0, 1.0);
            }
        }
    }
    card(ui, r, &label, on, act(Step::Pointers(i)));
}
/// Slow.
pub fn picture(file: &str) -> Option<Pixels> {
    cursors::picture(file)
}
/// Label for the magnifying glass Start button in settings.
pub fn magnifier() -> &'static str {
    xt("Magnifier")
}
/// Optical parameters passed to `smooth_compose::GlassStyle::with_liquid`.
pub fn optics(cfg: &Config, pal: &Palette) -> smooth_compose::LiquidOptics {
    let x = &cfg.extras;
    let liquid_mode = x.outline == Outline::Glass || cfg.look.border == Border::Clear;
    let tint = smooth_extras::panes::dress::liquid_color(x, pal);
    smooth_compose::LiquidOptics {
        vivid: x.glass_vivid.clamp(100, 200) as f32 / 100.0,
        refract: if liquid_mode && pal.edge.is_none() { x.liquid_refract.min(100) as f32 / 100.0 } else { 0.0 },
        shine: x.glass_shine.min(100) as f32 / 100.0,
        tint,
        tint_strength: if tint.is_some() { liquid_strength(x) } else { 0.0 },
        // Half way is what suits most.
        glow: if x.glow { x.glow_strength.min(100) as f32 / 60.0 } else { 0.0 },
    }
}

/// Shared by the Windows compositor, the picker and the offline renderer.
pub fn finish(material: Material, p: &Palette) -> Finish {
    if !native_tones(material, p) {
        return Finish::Plain;
    }
    let (a, b) = p.tint;
    let ink = |hex| rgb(hex).alpha(a.a);
    let stops = match material {
        Material::Aurora => return Finish::Aurora([p.accent, p.rim.1.alpha(1.0)]),
        Material::Paper => vec![(0.0, a), (0.984, b), (0.985, ink(0xdac8ae)), (0.99, a), (1.0, ink(0xdbcdb4))],
        Material::Bubble => vec![(0.0, ink(0xfffdff)), (0.12, a), (0.7, b), (0.94, ink(0xfac8e7)), (1.0, ink(0xffedfa))],
        Material::FrutigerAero => vec![(0.0, a), (0.12, ink(0xb5eeff)), (0.40, ink(0xe4fdff)), (0.415, ink(0x80d4f4)), (0.73, ink(0xaeedee)), (1.0, b)],
        Material::Pixel => vec![(0.0, ink(0x65558c)), (0.009, ink(0x65558c)), (0.01, a), (0.987, a), (0.988, b), (1.0, b)],
        Material::Zen => vec![(0.0, a), (0.5, ink(0xeef3e8)), (1.0, b)],
        _ => return Finish::Plain,
    };
    Finish::Gradient { stops, crisp_edges: material == Material::Pixel }
}

/// Edges on controls are painted into the card itself, never between two
/// dock islands. They cannot leave a seam when islands merge.
pub fn detail(d: &smooth_compose::Painter, material: Material, p: &Palette, r: Rect, radius: f32) {
    if !native_tones(material, p) || r.w < 18.0 || r.h < 18.0 {
        return;
    }
    let inside = r.inset(1.0, 1.0);
    let q = (radius - 1.0).max(0.0);
    match material {
        Material::Paper => {
            d.stroke(r, radius, 1.0, p.accent.alpha(0.18));
            d.fill(rect(r.x + 2.0, r.bottom() - 3.0, r.w - 4.0, 1.0), 0.0, p.accent.alpha(0.11));
        }
        Material::Bubble => {
            d.fill_gradient(inside, q, &[(0.0, Color::WHITE.alpha(0.44)), (0.44, Color::WHITE.alpha(0.0)), (1.0, p.accent.alpha(0.065))], false);
            d.stroke(r, radius, 1.0, Color::WHITE.alpha(0.68));
        }
        Material::FrutigerAero => {
            d.fill_gradient(inside, q, &[(0.0, Color::WHITE.alpha(0.55)), (0.46, Color::WHITE.alpha(0.23)), (0.48, Color::WHITE.alpha(0.0)), (1.0, p.accent.alpha(0.06))], false);
            d.stroke(r, radius, 1.0, p.accent.alpha(0.3));
            d.stroke(inside, q, 1.0, Color::WHITE.alpha(0.72));
        }
        Material::Pixel => {
            d.stroke(r, 0.0, 2.0, p.rim.0.alpha(0.42));
            d.fill(rect(r.x, r.bottom() - 3.0, r.w, 3.0), 0.0, Color::BLACK.alpha(0.45));
            d.fill(rect(r.right() - 3.0, r.y + 2.0, 3.0, r.h - 5.0), 0.0, Color::BLACK.alpha(0.36));
        }
        Material::Zen => d.stroke(r, radius, 1.0, p.accent.alpha(0.14)),
        _ => {}
    }
}

pub fn animate(st: &State, motion: Motion) -> bool {
    !motion.reduced && !st.saving() && !st.extras.scenes.paused && st.pal.edge.is_none() && motion.style != Style::Calm
}

/// Keep the user's speed and calm/reduced preferences. Only the response of the
/// surface changes. The dock continues to calculate contacts from its geometry.
#[derive(Clone, Copy)]
pub struct Response {
    pub lift: f32,
    pub swell: f32,
    speed: f32,
    damping: f32,
}
impl Response {
    pub fn spring(self, motion: Motion, base: Option<Spring>) -> Option<Spring> {
        base.map(|s| if self.damping == 0.0 { s } else { Spring::new(s.omega * self.speed, if motion.style == Style::Calm { 1.0 } else { self.damping }) })
    }
}
pub fn response(material: Material) -> Response {
    let (lift, swell, speed, damping) = match material {
        Material::Paper => (2.0, 0.018, 1.32, 1.0),
        Material::Bubble => (5.0, 0.085, 0.94, 0.55),
        Material::FrutigerAero => (4.0, 0.05, 1.12, 0.74),
        Material::Pixel => (2.0, 0.0, 2.0, 1.0),
        Material::Zen => (1.0, 0.012, 0.68, 1.0),
        Material::Aurora => (3.0, 0.05, 0.92, 0.78),
        _ => (3.0, 0.06, 1.0, 0.0),
    };
    Response { lift, swell, speed, damping }
}

/// In-memory sample for --render. Never applies a theme to Windows.
pub fn sample(st: &mut State, name: &str, seconds: f32) -> bool {
    let Some((index, t)) = ALL.iter().enumerate().find(|(_, t)| t.name.eq_ignore_ascii_case(name)) else { return false };
    t.put(&mut st.cfg);
    st.extras.themes.preview = Some(index);
    st.extras.themes.seconds = seconds;
    let dark = match t.theme {
        Theme::Dark => true,
        Theme::Light => false,
        Theme::Auto => st.pal.dark,
    };
    st.colour(dark, Color::parse(t.accent).unwrap_or(st.accent));
    true
}

fn native_tones(material: Material, p: &Palette) -> bool {
    let light = matches!(material, Material::Clay | Material::Paper | Material::Bubble | Material::FrutigerAero | Material::Zen);
    p.edge.is_none() && p.dark != light
}

/// Adapt Smooth's own bar, panels and menus to the active fork theme (Liquid Glass or coloured outline).
pub fn shine(cfg: &Config, pal: &mut Palette) {
    let x = &cfg.extras;
    if pal.edge.is_some() {
        return;
    }
    if x.material != Material::Classic {
        let a = pal.accent;
        let b = Want::new(x, pal).line.1;
        let (top, bottom, highlight, shade) = match x.material {
            Material::Clay => (rgb(0xfffaf3).mix(a, 0.04), rgb(0xeedcd2).mix(a, 0.08), Color::WHITE, rgb(0xb78d78)),
            Material::Aurora => (rgb(0x031625).mix(a, 0.07), rgb(0x140e32).mix(b, 0.09), a, b),
            Material::Obsidian => (rgb(0x23252a), rgb(0x0d0e10), rgb(0x62666e), rgb(0x34383e)),
            Material::Cyberpunk => (rgb(0x071626), rgb(0x190b23), a, b),
            Material::Paper => (rgb(0xfffaf0), rgb(0xf4e8d1).mix(a, 0.04), rgb(0xfffdf7), b),
            Material::Bubble => (rgb(0xfff1fa).mix(b, 0.06), rgb(0xe4d8ff).mix(a, 0.08), Color::WHITE, b),
            Material::FrutigerAero => (rgb(0xe4fcff), rgb(0xc3eb88).mix(b, 0.22), Color::WHITE, rgb(0x369ac0)),
            Material::Pixel => (rgb(0x211c42).mix(b, 0.06), rgb(0x14132b), b, a),
            Material::Zen => (rgb(0xf5f6ed), rgb(0xd2e3d8).mix(a, 0.05), rgb(0xfafcf6), b),
            Material::Classic => unreachable!(),
        };
        // Changing light/dark manually must not leave light text on a light surface.
        if native_tones(x.material, pal) {
            let opacity = if cfg.look.glass == Glass::Solid { 1.0 } else { cfg.look.tint };
            pal.tint = (top.alpha(opacity), bottom.alpha(opacity));
            pal.solid = top.mix(bottom, 0.5);
            pal.card = match x.material {
                Material::Clay => rgb(0xfffcf8).alpha(0.8),
                Material::Paper => rgb(0xfffdf6).alpha(0.85),
                Material::Bubble | Material::FrutigerAero => Color::WHITE.alpha(0.54),
                Material::Zen => Color::WHITE.alpha(0.42),
                Material::Pixel => b.alpha(0.13),
                Material::Obsidian => Color::WHITE.alpha(0.055),
                _ => a.alpha(0.09),
            };
            pal.glow = a.alpha(0.19);
            pal.line = shade.alpha(0.38);
        }
        // Keep the second sky colour available even with an invisible rim.
        pal.rim = if cfg.look.border == Border::Off { (highlight.alpha(0.0), shade.alpha(0.0)) } else { (highlight, shade) };
        return;
    }
    let s = x.glass_shine.min(100) as f32 / 100.0;
    if x.outline == Outline::Glass || (cfg.look.glass == Glass::Live && cfg.look.border == Border::Clear && s > 0.0) {
        let custom = smooth_extras::panes::dress::liquid_color(x, pal);
        let ts = if custom.is_some() { liquid_strength(x) } else { 0.0 };
        if cfg.look.glass == Glass::Live {
            // Keep Liquid Glass genuinely clear while adding a soft glossy top catchlight and optional tint.
            let clear = if x.outline == Outline::Glass {
                if pal.dark {
                    0.78
                } else {
                    0.82
                }
            } else {
                1.0
            };
            let (mut a0, mut a1) = ((pal.tint.0.a * clear).max(0.15), (pal.tint.1.a * clear).max(0.20));
            let lift = if pal.dark { 0.16 * s } else { 0.28 * s };
            let mut top = pal.tint.0.mix(Color::WHITE, lift);
            let mut bot = pal.tint.1;
            if let Some(tc) = custom.filter(|_| ts > 0.01) {
                top = top.mix(tc, (if pal.dark { 0.60 } else { 0.50 }) * ts);
                bot = bot.mix(tc, (if pal.dark { 0.66 } else { 0.55 }) * ts);
                a0 = (a0 + 0.26 * ts).min(0.72);
                a1 = (a1 + 0.30 * ts).min(0.76);
            }
            pal.tint = (top.alpha(a0), bot.alpha(a1));
            if x.outline == Outline::Glass {
                let card_base = custom.map_or(Color::WHITE, |tc| Color::WHITE.mix(tc, 0.28 * ts));
                pal.card = if pal.dark { card_base.alpha(0.08 + 0.05 * s) } else { card_base.alpha(0.50 + 0.14 * s) };
                pal.line = if pal.dark { card_base.alpha(0.13 + 0.06 * s) } else { card_base.alpha(0.35 + 0.20 * s) };
            }
        }
        if cfg.look.border != Border::Off {
            let rim_col = custom.unwrap_or(pal.accent);
            pal.rim = if pal.dark {
                (Color::WHITE.mix(rim_col, if custom.is_some() { 0.24 * ts } else { 0.0 }).alpha(0.34 + 0.52 * s), rim_col.mix(Color::WHITE, 0.55).alpha(0.20 + 0.26 * s))
            } else {
                (Color::WHITE.mix(rim_col, if custom.is_some() { 0.18 * ts } else { 0.0 }).alpha(0.68 + 0.30 * s), custom.map_or(Color::BLACK, |tc| tc.mix(Color::BLACK, 0.45)).alpha(0.12 + 0.16 * s))
            };
        }
        return;
    }
    if x.outline == Outline::Thick && cfg.look.border != Border::Off {
        let want = Want::new(x, pal);
        pal.rim = (want.line.0.alpha(0.62), want.line.1.alpha(0.45));
    }
}

impl App {
    /// After every painting: see that the windows and the colours of Windows are as they should be.
    pub fn mind_themes(&mut self) {
        let ours = !self.run.trial && !self.run.hands_off;
        if !std::mem::replace(&mut self.extras.themes.probed, true) {
            windhawk::check(self.post_windhawk());
        }
        let snapshot = super::scenes::enter(&mut self.st);
        let x = &self.st.cfg.extras;
        let want = Some(Want::new(x, &self.st.pal)).filter(|w| ours && self.st.contrast.is_none() && !w.nothing());
        super::scenes::leave(&mut self.st, snapshot);
        let own = &mut self.extras.themes;
        match (want, &mut own.panes) {
            (None, p) => *p = None,
            (Some(w), Some((panes, had))) => {
                if w != *had {
                    panes.set(w.clone());
                    *had = w;
                }
            }
            (Some(w), p) => *p = Panes::start(w.clone(), None).map(|h| (h, w)),
        }
        if ours && (self.wish() != self.extras.themes.told || self.wish().is_none() && self.st.extras.kept.colours.is_some()) && !self.waiting(Tick::Extra(Beat::Colours)) {
            // The colour of the wallpaper is known a moment after the start.
            self.after(Tick::Extra(Beat::Colours), 1500);
        }
        let open = self.panel() == Some(&PANEL);
        if open && !std::mem::replace(&mut self.extras.themes.open, open) {
            cursors::look(self.post_pointers());
        } else if !open && self.extras.themes.open {
            self.st.extras.themes.preview = None;
            self.extras.themes.open = false;
            self.st.icons.borrow_mut().retain(|k, _| !k.starts_with(PICTURES));
        }
    }
    fn post_pointers(&self) -> smooth_platform::Post<cursors::News> {
        self.link.post(|n| Msg::Extra(News::Pointers(n)))
    }
    fn post_windhawk(&self) -> smooth_platform::Post<windhawk::Done> {
        self.link.post(|d| Msg::Extra(News::Windhawk(d)))
    }
    fn wish(&self) -> Option<system::Wish> {
        let l = &self.st.cfg.look;
        let dark = match l.theme {
            Theme::Dark => Some(true),
            Theme::Light => Some(false),
            Theme::Auto => None,
        };
        // Not what comes from there.
        let accent = (l.accent != "windows").then_some(self.st.pal.accent);
        (self.st.cfg.extras.follow && self.st.contrast.is_none()).then_some(system::Wish { dark, accent })
    }
    pub fn tell_windows(&mut self) {
        let wish = self.wish();
        self.extras.themes.told = wish;
        match wish {
            Some(w) => {
                if self.st.extras.kept.colours.is_none() {
                    self.st.extras.kept.colours = Some(system::Colours::now());
                    // To the disk before anything changes.
                    self.extras.changed = true;
                    self.save_extras(false);
                }
                system::follow(w);
            }
            None => {
                if let Some(c) = self.st.extras.kept.colours.take() {
                    self.keep_extras();
                    system::give_back(c, false);
                }
            }
        }
    }
    /// The program ends: everything of Windows is as it was before.
    pub fn leave_extras(&mut self) {
        self.extras.themes.panes = None;
        // The next version goes on where this one stops.
        if matches!(self.st.update.stage, crate::state::Stage::Ready) {
            return;
        }
        if let Some(c) = self.st.extras.kept.colours.take() {
            self.extras.changed = true;
            system::give_back(c, true);
        }
    }
    pub fn preview_theme(&mut self, action: Option<&Act>) {
        self.hover_scene(action);
        let over = match action {
            Some(Act::Extra(Do::Themes(Step::Wear(Some(i))))) => Some(*i),
            _ => None,
        };
        if std::mem::replace(&mut self.st.extras.themes.preview, over) != over {
            self.dirty |= topic::VIEW;
        }
    }
    pub(super) fn keep_yours(&mut self) {
        if self.st.extras.kept.yours.is_none() {
            self.st.extras.kept.yours = Some(Yours::of(&self.st.cfg));
            self.keep_extras();
        }
    }
    pub fn themes_step(&mut self, s: Step) {
        self.hover_scene(None);
        self.st.extras.themes.share = Share::Nothing;
        match s {
            Step::Copy => {
                let code = self.st.extras.scenes.trial.as_ref().map(|s| s.theme.clone()).unwrap_or_else(|| Yours::of(&self.st.cfg)).code(self.st.pal.accent);
                if self.copy(&code) {
                    self.st.extras.themes.share = Share::Copied;
                }
            }
            Step::Paste => match self.pasted().and_then(|t| Yours::from_code(&t)) {
                Some(y) => {
                    self.st.extras.kept.shared = Some(y);
                    self.keep_extras();
                    self.themes_step(Step::Shared);
                }
                None => self.st.extras.themes.share = Share::NoCode,
            },
            Step::Shared => {
                if let Some(y) = self.st.extras.kept.shared.clone() {
                    self.try_theme(y);
                }
            }
            Step::MatchWallpaper => {
                self.st.extras.walls.cancel_pending_scene();
                self.keep_yours();
                self.st.extras.scenes.dismiss();
                if let Some((a, b)) = self.st.extras.kept.match_before.take() {
                    let a = if a.is_empty() { self.st.pal.accent.hex() } else { a };
                    self.set(|c| (c.look.accent, c.extras.second) = (a, b));
                } else {
                    self.st.extras.kept.match_before = Some((self.st.cfg.look.accent.clone(), self.st.cfg.extras.second.clone()));
                    self.set(|c| {
                        c.look.accent.clear();
                        c.extras.second.clear();
                    });
                }
                self.keep_extras();
            }
            Step::Side(pointers) => {
                self.st.extras.scenes.dismiss();
                (self.st.extras.themes.pointers, self.st.extras.themes.trouble) = (pointers, false);
            }
            Step::Wear(Some(i)) => {
                if let Some(preset) = ALL.get(i) {
                    let mut cfg = self.st.cfg.clone();
                    preset.put(&mut cfg);
                    self.try_theme(Yours::of(&cfg));
                }
            }
            Step::Wear(None) => {
                self.st.extras.walls.cancel_pending_scene();
                self.st.extras.scenes.dismiss();
                self.st.extras.kept.match_before = None;
                // Without one it was never different.
                if let Some(y) = self.st.extras.kept.yours.take() {
                    self.keep_extras();
                    self.set(|c| y.put(c));
                }
                if self.st.cfg.extras.deep_glass {
                    self.toggle_deep_glass(false);
                }
            }
            Step::Pointers(Some(i)) => {
                if let Some(s) = self.st.extras.themes.sets.get(i).cloned() {
                    if self.st.extras.kept.pointers.is_none() {
                        self.st.extras.kept.pointers = Some(cursors::now());
                        self.keep_extras();
                    }
                    cursors::wear(self.post_pointers(), s);
                }
            }
            Step::Pointers(None) => {
                if let Some(b) = self.st.extras.kept.pointers.take() {
                    self.keep_extras();
                    cursors::back(self.post_pointers(), b);
                }
            }
            Step::AddPointers => cursors::add(self.post_pointers()),
            Step::DeepGlass(on) => self.toggle_deep_glass(on),
        }
        self.dirty |= topic::VIEW;
    }
    fn toggle_deep_glass(&mut self, on: bool) {
        if self.st.extras.themes.wh_busy {
            return;
        }
        self.st.extras.themes.wh_busy = true;
        self.st.extras.themes.wh_err = false;
        self.st.extras.themes.wh_why.clear();
        if on {
            let kept = self.st.extras.kept.windhawk.clone();
            windhawk::enable(self.post_windhawk(), kept);
        } else {
            let before = self.st.extras.kept.windhawk.clone().unwrap_or_default();
            windhawk::disable(self.post_windhawk(), before);
        }
    }
    pub fn windhawk_told(&mut self, d: windhawk::Done) {
        let t = &mut self.st.extras.themes;
        match d {
            windhawk::Done::Status(s) => t.windhawk = s,
            windhawk::Done::Enabled(res, s) => {
                t.wh_busy = false;
                t.windhawk = s;
                match res {
                    Ok(before) => {
                        if self.st.extras.kept.windhawk.is_none() {
                            self.st.extras.kept.windhawk = Some(before);
                            self.keep_extras();
                        }
                        self.set(|c| c.extras.deep_glass = true);
                    }
                    Err(e) => {
                        self.st.extras.themes.wh_err = true;
                        self.st.extras.themes.wh_why = e;
                        self.set(|c| c.extras.deep_glass = false);
                    }
                }
            }
            windhawk::Done::Disabled(res, s) => {
                t.wh_busy = false;
                t.windhawk = s;
                match res {
                    Ok(()) => {
                        self.st.extras.kept.windhawk = None;
                        self.keep_extras();
                        self.set(|c| c.extras.deep_glass = false);
                    }
                    Err(e) => {
                        self.st.extras.themes.wh_err = true;
                        self.st.extras.themes.wh_why = e;
                    }
                }
            }
        }
        self.dirty |= topic::VIEW;
    }
    pub fn pointers_told(&mut self, n: cursors::News) {
        let t = &mut self.st.extras.themes;
        t.trouble = matches!(n, cursors::News::NoSet);
        if let cursors::News::Sets(s, now) = n {
            (t.sets, t.now) = (s, Some(now));
        }
        self.dirty |= topic::VIEW;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn materials_travel_with_codes_and_keep_text_readable() {
        for preset in &ALL {
            let mut c = Config::default();
            preset.put(&mut c);
            let mut p = Palette::new(c.look.theme != Theme::Light, Color::parse(&c.look.accent).unwrap_or(rgb(0x67aaff)), c.look.tint);
            shine(&c, &mut p);
            let code = Yours::of(&c).code(p.accent);
            let mut restored = Config::default();
            Yours::from_code(&code).unwrap().put(&mut restored);
            assert_eq!(restored.extras.material, preset.material);
            if preset.material != Material::Classic {
                for base in [p.tint.0, p.tint.1, p.solid] {
                    assert!(p.text.contrast(base) >= 4.5, "{}", preset.name);
                }
                if let Finish::Gradient { stops, .. } = finish(preset.material, &p) {
                    let behind = if p.dark { Color::WHITE } else { Color::BLACK };
                    for (_, col) in stops {
                        assert!(p.text.contrast(behind.mix(col, col.a)) >= 4.5, "{}", preset.name);
                    }
                }
            }
        }
    }

    #[test]
    fn material_colours_yield_to_contrast_and_a_manual_change_of_brightness() {
        for t in ALL.iter().filter(|t| t.material != Material::Classic) {
            let mut cfg = Config::default();
            t.put(&mut cfg);
            let mut p = Palette::new(t.theme == Theme::Light, rgb(0x83aaff), cfg.look.tint);
            let base = p;
            shine(&cfg, &mut p);
            assert_eq!(p.tint, base.tint, "{}", t.name);
            assert!(matches!(finish(t.material, &p), Finish::Plain));
            let mut p = Palette::new(t.theme == Theme::Dark, rgb(0x83aaff), cfg.look.tint);
            p.edge = Some(p.text);
            let base = p;
            shine(&cfg, &mut p);
            assert_eq!(p, base, "{}", t.name);
            assert!(matches!(finish(t.material, &p), Finish::Plain));
        }
    }

    #[test]
    fn aurora_respects_motion_preferences_and_keeps_its_colour_without_a_border() {
        use smooth_core::config::Saving;
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Config::default(), look);
        assert!(sample(&mut st, "Aurora", 0.0));
        st.cfg.look.border = Border::Off;
        st.cfg.extras.second = "#ff5577".into();
        st.colour(true, st.pal.accent);
        assert_eq!(st.pal.rim.1.a, 0.0);
        let Finish::Aurora([_, second]) = finish(st.cfg.extras.material, &st.pal) else { panic!("missing sky") };
        assert_eq!(second, rgb(0xff5577));
        let m = Motion::default();
        assert!(animate(&st, m));
        assert!(!animate(&st, Motion { reduced: true, ..m }));
        assert!(!animate(&st, Motion { style: Style::Calm, ..m }));
        st.cfg.look.saving = Saving::Always;
        assert!(!animate(&st, m));
        st.cfg.look.saving = Saving::Never;
        st.pal.edge = Some(Color::WHITE);
        assert!(!animate(&st, m));
    }

    #[test]
    fn material_motion_preserves_calm_reduced_and_classic_behaviour() {
        let m = Motion::default();
        let calm = Motion { style: Style::Calm, ..m };
        let reduced = Motion { reduced: true, ..m };
        for t in &ALL {
            let r = response(t.material);
            assert!(r.spring(reduced, reduced.panel()).is_none());
            assert_eq!(r.spring(calm, calm.panel()).unwrap().zeta, 1.0);
        }
        let spring = |material| response(material).spring(m, m.panel()).unwrap();
        assert_eq!(spring(Material::Classic), m.panel().unwrap());
        assert!(spring(Material::Pixel).omega > spring(Material::Paper).omega);
        assert!(spring(Material::Zen).omega < spring(Material::Aurora).omega);
        assert!(spring(Material::Bubble).zeta < spring(Material::FrutigerAero).zeta);
    }
    #[test]
    fn a_theme_can_be_taken_off_again() {
        let mut c = Config::default();
        (c.look.accent, c.extras.sheer) = ("#123456".into(), 7);
        let was = c.clone();
        let y = Yours::of(&c);
        for t in &ALL {
            t.put(&mut c);
            assert_eq!(ALL.iter().filter(|o| o.on(&c)).count(), 1, "{}", t.name);
            assert!(t.accent.is_empty() || Color::parse(t.accent).is_some() && Color::parse(t.second).is_some());
            c = Config::parse(&toml(&c));
            assert!(t.on(&c), "{} is still on after a new start", t.name);
        }
        y.put(&mut c);
        assert_eq!(Yours::of(&c), Yours::of(&was));
        assert!(!ALL.iter().any(|t| t.on(&c)));
    }
    #[test]
    fn the_tint_is_the_accent_colour_and_every_change_of_it_is_drawn() {
        let c = Config::default();
        let p = Palette::new(true, rgb(0xff8800), 0.3);
        assert_eq!(smooth_extras::panes::dress::liquid_color(&c.extras, &p), Some(p.accent));
        let mut now = c.clone();
        now.extras.liquid_tint = String::new();
        assert!(drawn(&c) != drawn(&now));
        now = c.clone();
        now.extras.liquid_tint_strength += 1;
        assert!(drawn(&c) != drawn(&now));
        assert!(drawn(&c) == drawn(&c.clone()));
    }
    fn toml(c: &Config) -> String {
        c.text().unwrap()
    }
}
