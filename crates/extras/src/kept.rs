//! What is remembered from one run to the next, besides the settings.
mod code;
pub mod rest;
pub mod scene;
pub use scene::{Effect, Scene};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WindowSlot {
    pub app: String,
    pub screen: String,
    /// Fractions of the monitor work area.
    pub bounds: [f32; 4],
    pub maximized: bool,
    #[serde(skip)]
    pub live: Option<(isize, u32)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuickAction {
    pub mode: Option<u8>,
    pub layout: Option<u8>,
    pub isolate: bool,
    pub maximize: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mode {
    pub privacy: bool,
    pub output: Option<(String, u8)>,
    pub microphone: Option<String>,
    /// Dedicated default communication endpoints, when this mode owns them.
    pub communication_output: Option<String>,
    pub communication_microphone: Option<String>,
    /// Executable path to volume in percent. Mute is never stored.
    pub application_volumes: std::collections::BTreeMap<String, u8>,
    pub focus_audio: bool,
    pub app: Option<String>,
    pub games: bool,
    pub calm: bool,
    pub quiet: bool,
    pub hide: bool,
    /// Local opt-ins, never enabled by a shared mode code.
    pub restore_layout: bool,
    pub start_focus: bool,
    pub show_obs: bool,
    pub detect_obs: bool,
}

use crate::panes::{cursors, system, windhawk};
use crate::sound::Pad;
use serde::{Deserialize, Serialize};
use smooth_core::config::{Border, Config, Glass, Theme};
use smooth_core::extras::{Bars, Corners, Material, Outline};

/// Fractions of the available movement on the selected monitor.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Placement {
    pub screen: String,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Widget {
    Clock,
    Weather,
    Music,
    System,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// Local, independent compositions for the screensaver and Windows lock background.
    #[serde(default, deserialize_with = "rest::deserialize_or_default")]
    pub rest: rest::Rest,
    pub auto_sort_downloads: bool,
    pub library: scene::Library,
    pub community: Vec<Scene>,
    pub effect: Effect,
    pub reactive: bool,
    pub dim: bool,
    pub match_before: Option<(String, String)>,
    pub widgets: std::collections::BTreeMap<Widget, Placement>,
    pub widgets_locked: bool,
    pub classic_pill: bool,
    pub privacy_on_share: bool,
    pub quick_default: QuickAction,
    pub quick_apps: std::collections::BTreeMap<String, QuickAction>,
    /// Opt-in, local app-specific arrangements of taskbar pins.
    pub dock_auto: bool,
    pub dock_apps: std::collections::BTreeMap<String, Vec<String>>,
    pub modes: std::collections::BTreeMap<u8, Mode>,
    /// Local only. Never included in theme codes.
    pub workspaces: std::collections::BTreeMap<u8, Vec<WindowSlot>>,
    /// The emojis used last, the newest first.
    pub signs: Vec<String>,
    /// How everything looked before the first theme.
    pub yours: Option<Yours>,
    /// The last theme that came as a code.
    pub shared: Option<Yours>,
    /// A local theme paired with a favorite wallpaper ID.
    pub scenes: std::collections::BTreeMap<String, Yours>,
    /// The colours of Windows from before it took over ours.
    pub colours: Option<system::Colours>,
    /// The mouse pointers from before.
    pub pointers: Option<cursors::Before>,
    /// Windhawk's Explorer styler state from before Smooth turned on `OS26 Liquid Glass`.
    pub windhawk: Option<windhawk::Before>,
    /// Soundboard audio clips saved by the user.
    pub pads: Vec<Pad>,
}

/// All that a theme changes, as it was before the first one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Yours {
    material: Material,
    theme: Theme,
    glass: Glass,
    border: Border,
    accent: String,
    tint: f32,
    outline: Outline,
    blend: bool,
    second: String,
    bars: Bars,
    corners: Corners,
    sheer: u8,
    glass_all: bool,
    glass_shine: u8,
    glass_vivid: u8,
    line_width: u8,
    liquid_tint: String,
    liquid_tint_strength: u8,
    liquid_refract: u8,
    follow: bool,
}
impl Yours {
    pub fn of(c: &Config) -> Yours {
        let (l, x) = (&c.look, &c.extras);
        Yours {
            material: x.material,
            theme: l.theme,
            glass: l.glass,
            border: l.border,
            accent: l.accent.clone(),
            tint: l.tint,
            outline: x.outline,
            blend: x.blend,
            second: x.second.clone(),
            bars: x.bars,
            corners: x.corners,
            sheer: x.sheer,
            glass_all: x.glass_all,
            glass_shine: x.glass_shine,
            glass_vivid: x.glass_vivid,
            line_width: x.line_width,
            liquid_tint: x.liquid_tint.clone(),
            liquid_tint_strength: x.liquid_tint_strength,
            liquid_refract: x.liquid_refract,
            follow: x.follow,
        }
    }
    pub fn put(self, c: &mut Config) {
        c.extras.material = self.material;
        (c.look.theme, c.look.glass, c.look.border, c.look.accent, c.look.tint) = (self.theme, self.glass, self.border, self.accent, self.tint);
        let x = &mut c.extras;
        (x.outline, x.blend, x.second, x.bars, x.corners, x.sheer, x.glass_all, x.glass_shine, x.glass_vivid, x.line_width, x.liquid_tint, x.liquid_tint_strength, x.liquid_refract, x.follow) = (
            self.outline,
            self.blend,
            self.second,
            self.bars,
            self.corners,
            self.sheer,
            self.glass_all,
            self.glass_shine,
            self.glass_vivid,
            self.line_width,
            self.liquid_tint,
            self.liquid_tint_strength,
            self.liquid_refract,
            self.follow,
        );
    }
}

#[test]
fn quick_shortcuts_are_optional_and_survive_a_local_save() {
    let mut kept: Kept = serde_json::from_str("{}").unwrap();
    assert_eq!(kept.quick_default, QuickAction::default());
    assert!(kept.quick_apps.is_empty());
    kept.quick_default.mode = Some(2);
    kept.quick_apps.insert("editor".into(), QuickAction { mode: Some(0), layout: Some(4), ..Default::default() });
    let encoded = serde_json::to_string(&kept).unwrap();
    assert_eq!(serde_json::from_str::<Kept>(&encoded).unwrap(), kept);
}

#[test]
fn smart_dock_is_opt_in_and_survives_a_local_save() {
    let mut kept: Kept = serde_json::from_str("{}").unwrap();
    assert!(!kept.dock_auto);
    assert!(kept.dock_apps.is_empty());
    kept.dock_auto = true;
    kept.dock_apps.insert("editor".into(), vec!["notes".into(), "browser".into()]);
    let encoded = serde_json::to_string(&kept).unwrap();
    assert_eq!(serde_json::from_str::<Kept>(&encoded).unwrap(), kept);
}

#[test]
fn desktop_placement_is_local_and_optional() {
    let mut kept: Kept = serde_json::from_str("{}").unwrap();
    assert!(kept.widgets.is_empty() && !kept.widgets_locked);
    kept.widgets.insert(Widget::Clock, Placement { screen: "display 2".into(), x: 0.25, y: 0.75 });
    kept.widgets_locked = true;
    kept.classic_pill = true;
    let encoded = serde_json::to_string(&kept).unwrap();
    assert_eq!(serde_json::from_str::<Kept>(&encoded).unwrap(), kept);
}
