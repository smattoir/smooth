//! What is remembered from one run to the next, besides the settings.
use crate::panes::{cursors, system};
use serde::{Deserialize, Serialize};
use smooth_core::config::{Border, Config, Glass, Theme};
use smooth_core::extras::{Bars, Corners, Outline};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    /// The emojis used last, the newest first.
    pub signs: Vec<String>,
    /// How everything looked before the first theme.
    pub yours: Option<Yours>,
    /// The colours of Windows from before it took over ours.
    pub colours: Option<system::Colours>,
    /// The mouse pointers from before.
    pub pointers: Option<cursors::Before>,
}

/// All that a theme changes, as it was before the first one.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Yours {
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
    follow: bool,
}
impl Yours {
    pub fn of(c: &Config) -> Yours {
        let (l, x) = (&c.look, &c.extras);
        Yours {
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
            follow: x.follow,
        }
    }
    pub fn put(self, c: &mut Config) {
        (c.look.theme, c.look.glass, c.look.border, c.look.accent, c.look.tint) = (self.theme, self.glass, self.border, self.accent, self.tint);
        let x = &mut c.extras;
        (x.outline, x.blend, x.second, x.bars, x.corners, x.sheer, x.glass_all, x.follow) = (self.outline, self.blend, self.second, self.bars, self.corners, self.sheer, self.glass_all, self.follow);
    }
}
