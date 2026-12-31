//! What is remembered from one run to the next, besides the settings.
mod code;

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
pub struct Mode {
    pub privacy: bool,
    pub output: Option<(String, u8)>,
    pub microphone: Option<String>,
    pub focus_audio: bool,
    pub app: Option<String>,
    pub games: bool,
    pub calm: bool,
    pub quiet: bool,
    pub hide: bool,
}

use crate::panes::{cursors, system, windhawk};
use crate::sound::Pad;
use serde::{Deserialize, Serialize};
use smooth_core::config::{Border, Config, Glass, Theme};
use smooth_core::extras::{Bars, Corners, Material, Outline};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub privacy_on_share: bool,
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
