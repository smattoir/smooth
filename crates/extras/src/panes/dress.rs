//! What a window of another program is to look like. Only rules, nothing here asks Windows.
use smooth_core::color::{Color, Palette};
use smooth_core::extras::{Bars, Corners, Extras, Outline};

/// What Windows takes for "as it always is", and for a backdrop and corners.
pub const USUAL: u32 = 0xffff_ffff;
/// No line at all.
const NO_LINE: u32 = 0xffff_fffe;
const ACRYLIC: u32 = 3;
/// How round Windows makes the corners of a window, at 100 % scaling.
const ROUND: f32 = 8.0;

const CAPTION: u32 = 0x00c0_0000;
const THICK: u32 = 0x0004_0000;
const CHILD: u32 = 0x4000_0000;
const TOOL: u32 = 0x80;
const CLICKED_THROUGH: u32 = 0x20;
const NEVER_IN_FRONT: u32 = 0x0800_0000;

/// What is wanted for all windows.
#[derive(Clone, Debug, PartialEq)]
pub struct Want {
    pub dark: bool,
    pub outline: Outline,
    /// The colour of the line, and the one it goes over into.
    pub line: (Color, Color),
    /// The line around the windows that are not in front.
    pub quiet: Color,
    pub bars: Bars,
    pub bar: Color,
    pub text: Color,
    pub corners: Corners,
    pub sheer: u8,
    /// Apply glass to all eligible windows, not only Explorer.
    pub glass_all: bool,
    /// Windhawk handles Explorer's interior glass, so Smooth leaves Explorer's alpha solid.
    pub deep_glass: bool,
    /// Outline stroke thickness at 100 % scaling (1.0..=6.0).
    pub line_width: f32,
    /// Colour saturation factor through the glass blur (1.0..=2.0).
    pub vivid: f32,
    /// Top and bottom of the veil over what is blurred behind a glass window.
    pub tint: (Color, Color),
}
/// Resolve the optional Liquid Glass tint colour (`""` = crystal clear, `"auto"` = accent, `#rrggbb` = custom).
pub fn liquid_color(x: &Extras, p: &Palette) -> Option<Color> {
    let raw = x.liquid_tint.trim();
    if raw.is_empty() {
        None
    } else if raw.eq_ignore_ascii_case("auto") {
        Some(p.accent)
    } else {
        Color::parse(raw)
    }
}

/// How much of the tint is mixed in, 0..=1. A little of it hardly shows on glass, so the low end rises faster.
pub fn liquid_strength(x: &Extras) -> f32 {
    (x.liquid_tint_strength.min(100) as f32 / 100.0).powf(0.7)
}

impl Want {
    pub fn new(x: &Extras, p: &Palette) -> Want {
        let second = Color::parse(&x.second).unwrap_or_else(|| beside(p.accent));
        let shine = x.glass_shine.min(100) as f32 / 100.0;
        let vivid = x.glass_vivid.clamp(100, 200) as f32 / 100.0;
        let line_width = x.line_width.clamp(1, 6) as f32;
        let (line, quiet, tint) = if x.outline == Outline::Glass {
            let custom = liquid_color(x, p);
            let ts = liquid_strength(x);
            let rim_tint = custom.unwrap_or(p.accent);
            let line = if p.dark {
                (Color::WHITE.mix(rim_tint, if custom.is_some() { 0.28 * ts } else { 0.0 }).alpha(0.28 + 0.56 * shine), rim_tint.mix(Color::WHITE, 0.55).alpha(0.16 + 0.28 * shine))
            } else {
                (
                    Color::WHITE.mix(rim_tint, if custom.is_some() { 0.22 * ts } else { 0.0 }).alpha(0.55 + 0.42 * shine),
                    custom.map_or(Color::BLACK, |c| c.mix(Color::BLACK, 0.5)).alpha(0.10 + 0.14 * shine),
                )
            };
            let quiet = if p.dark { p.solid.mix(custom.unwrap_or(Color::WHITE), 0.14 + 0.16 * shine) } else { p.solid.mix(custom.unwrap_or(Color::BLACK), 0.10 + 0.08 * shine) };
            let (base_top, base_bot) = if p.dark { (Color::WHITE.alpha(0.04 + 0.16 * shine), p.solid.alpha(0.24)) } else { (Color::WHITE.alpha(0.18 + 0.30 * shine), p.solid.alpha(0.24)) };
            let tint = match custom {
                Some(tc) if ts > 0.01 => (base_top.mix(tc, 0.55 * ts).alpha((base_top.a + 0.18 * ts).min(0.68)), base_bot.mix(tc, 0.60 * ts).alpha((base_bot.a + 0.22 * ts).min(0.72))),
                _ => (base_top, base_bot),
            };
            (line, quiet, tint)
        } else {
            let top = if p.dark { Color::WHITE.alpha(0.03 + 0.10 * shine) } else { Color::WHITE.alpha(0.10 + 0.20 * shine) };
            let tint = if shine > 0.01 { (p.solid.mix(top, 0.45).alpha(0.30), p.solid.alpha(0.35)) } else { (p.solid.alpha(0.35), p.solid.alpha(0.35)) };
            ((p.accent, if x.blend { second } else { p.accent }), p.solid.mix(p.accent, 0.26), tint)
        };
        Want {
            dark: p.dark,
            outline: x.outline,
            line,
            quiet,
            bars: x.bars,
            bar: p.solid.mix(p.accent, if p.dark { 0.10 } else { 0.06 }),
            text: p.text,
            corners: x.corners,
            sheer: x.sheer.min(40),
            glass_all: x.glass_all,
            deep_glass: x.deep_glass,
            line_width,
            vivid,
            tint,
        }
    }
    /// All windows stay as they are.
    pub fn nothing(&self) -> bool {
        self.outline == Outline::Off && self.bars == Bars::Windows && self.corners == Corners::Windows && self.sheer == 0
    }
    /// How round the corners of a window are, in pixels.
    pub fn radius(&self, scale: f32) -> f32 {
        scale
            * match self.corners {
                Corners::Windows | Corners::Round => ROUND,
                Corners::Small => ROUND / 2.0,
                Corners::Square => 0.0,
            }
    }
}
/// A colour that goes with another one: a sixth of the way around.
fn beside(c: Color) -> Color {
    let (h, s, l) = c.hsl();
    Color::from_hsl(h + 60.0, s, l)
}
/// As Windows wants colours: 0x00bbggrr.
pub fn number(c: Color) -> u32 {
    let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u32;
    q(c.r) | q(c.g) << 8 | q(c.b) << 16
}

/// What is known of a window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct About {
    /// Windows draws its title bar.
    pub bar: bool,
    /// A folder.
    pub explorer: bool,
    pub front: bool,
    /// Covers the whole screen (videos, games, presentations).
    pub full: bool,
}
/// What is set for it. `None` is as it was before.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dress {
    pub border: Option<u32>,
    pub caption: Option<u32>,
    pub text: Option<u32>,
    pub dark: Option<bool>,
    pub backdrop: Option<u32>,
    pub corner: Option<u32>,
    /// 255 cannot be seen through.
    pub alpha: Option<u8>,
}
pub fn dress(w: &Want, a: About) -> Dress {
    if a.full {
        return Dress::default();
    }
    let bars = if a.bar { w.bars } else { Bars::Windows };
    // Windows turns the glass of the others into a dull grey.
    let coloured = bars == Bars::Colour || bars == Bars::Glass && !a.front;
    let sheer = w.sheer > 0 && !(a.explorer && w.deep_glass) && (a.explorer || w.glass_all);
    Dress {
        border: (w.outline != Outline::Off).then(|| match (a.front, w.outline) {
            // Thick and Glass are drawn by our window below theirs.
            (true, Outline::Thick | Outline::Glass) => NO_LINE,
            (true, _) => number(w.line.0),
            _ => number(w.quiet),
        }),
        caption: coloured.then(|| number(w.bar)),
        text: coloured.then(|| number(w.text)),
        dark: (bars != Bars::Windows).then_some(w.dark),
        backdrop: (bars == Bars::Glass).then_some(ACRYLIC),
        corner: match w.corners {
            Corners::Windows => None,
            Corners::Square => Some(1),
            Corners::Round => Some(2),
            Corners::Small => Some(3),
        },
        alpha: sheer.then(|| (255.0 * (1.0 - w.sheer as f32 / 100.0)).round() as u8),
    }
}

/// Whether it is a window as people know them, and not a menu, a hint, a part of Windows or something above a game.
pub fn takes(class: &str, style: u32, ex: u32, owned: bool) -> bool {
    const NONE: [&str; 9] =
        ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow", "MultitaskingViewFrame", "ForegroundStaging", "Ghost"];
    // Games look after themselves, and nobody shall ask who touched their window.
    const GAMES: [&str; 7] = ["UnrealWindow", "UnityWndClass", "SDL_app", "GLFW30", "Valve001", "CryENGINE", "LaunchUnrealUWindowsClient"];
    let framed = style & CAPTION == CAPTION || style & THICK != 0;
    let dialog = class == "#32770";
    style & CHILD == 0
        && framed
        && ex & (NEVER_IN_FRONT | CLICKED_THROUGH) == 0
        && (dialog || ex & TOOL == 0)
        && (!owned || style & CAPTION == CAPTION)
        && !NONE.contains(&class)
        && !GAMES.contains(&class)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::color::rgb;

    const WINDOW: u32 = 0x00cf_0000;

    fn want(f: impl FnOnce(&mut Extras)) -> Want {
        let mut x = Extras::default();
        f(&mut x);
        Want::new(&x, &Palette::new(true, rgb(0x7aa2f7), 0.7))
    }
    #[test]
    fn nothing_is_touched_unless_somebody_wants_it() {
        let w = want(|_| {});
        assert!(w.nothing());
        for a in [About::default(), About { bar: true, explorer: true, front: true, full: false }] {
            assert_eq!(dress(&w, a), Dress::default());
        }
        assert!(!want(|x| x.sheer = 10).nothing() && !want(|x| x.corners = Corners::Small).nothing());
    }
    #[test]
    fn a_title_bar_is_coloured_only_where_windows_draws_it() {
        let w = want(|x| (x.bars, x.outline) = (Bars::Colour, Outline::Thin));
        let (own, theirs) = (dress(&w, About { bar: true, ..Default::default() }), dress(&w, About::default()));
        assert!(own.caption.is_some() && own.text.is_some() && own.dark == Some(true) && own.backdrop.is_none());
        assert_eq!(theirs, Dress { border: own.border, ..Default::default() });
        let glass = |front| dress(&want(|x| x.bars = Bars::Glass), About { bar: true, front, ..Default::default() });
        assert_eq!((glass(true).caption, glass(true).backdrop), (None, Some(ACRYLIC)));
        assert_eq!((glass(false).caption, glass(false).backdrop), (own.caption, Some(ACRYLIC)));
    }
    #[test]
    fn the_window_in_front_stands_out() {
        let w = want(|x| x.outline = Outline::Thin);
        let line = |front| dress(&w, About { front, ..Default::default() }).border;
        assert_eq!(dress(&want(|x| x.outline = Outline::Thick), About { front: true, ..Default::default() }).border, Some(NO_LINE));
        assert_eq!(line(true), Some(0x00f7_a27a));
        assert_ne!(line(false), line(true));
        assert_ne!(w.line.0, w.line.1);
        assert_eq!(want(|x| x.blend = false).line, (rgb(0x7aa2f7), rgb(0x7aa2f7)));
        assert_eq!(want(|x| x.second = "#ff0000".into()).line.1, rgb(0xff0000));
    }
    #[test]
    fn only_folders_let_something_through() {
        let w = want(|x| x.sheer = 20);
        assert_eq!(dress(&w, About { explorer: true, ..Default::default() }).alpha, Some(204));
        assert_eq!(dress(&w, About::default()).alpha, None);
        assert!(dress(&want(|x| x.sheer = 255), About { explorer: true, ..Default::default() }).alpha > Some(120), "it can still be read");
        let all = want(|x| (x.sheer, x.glass_all, x.outline) = (14, true, Outline::Glass));
        assert_eq!(dress(&all, About::default()).alpha, Some(219));
        assert_eq!(dress(&all, About { front: true, ..Default::default() }).border, Some(NO_LINE));
        // Full-screen windows stay opaque and untouched.
        assert_eq!(dress(&all, About { explorer: true, front: true, full: true, bar: true }), Dress::default());
        // When Windhawk deep glass owns Explorer, Smooth leaves Explorer opaque while still frosting other windows.
        let deep = want(|x| (x.sheer, x.glass_all, x.deep_glass) = (14, true, true));
        assert_eq!(dress(&deep, About { explorer: true, ..Default::default() }).alpha, None);
        assert_eq!(dress(&deep, About::default()).alpha, Some(219));
    }
    #[test]
    fn menus_hints_and_overlays_are_left_alone() {
        assert!(takes("Notepad", WINDOW, 0, false) && takes("CabinetWClass", WINDOW, 0x100, false) && takes("#32770", CAPTION, TOOL, true));
        assert!(!takes("#32768", 0x8000_0000, TOOL, true) && !takes("Progman", WINDOW, 0, false) && !takes("Game", 0x9000_0000, 0, false));
        assert!(!takes("UnrealWindow", WINDOW, 0, false) && !takes("UnityWndClass", WINDOW, 0, false));
        assert!(!takes("Overlay", WINDOW, CLICKED_THROUGH, false) && !takes("Palette", WINDOW, TOOL, false) && !takes("Part", WINDOW | CHILD, 0, false));
    }
}
