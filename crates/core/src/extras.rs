//! What this fork adds to Smooth, as the settings have it. What it does is in `crates/extras`.
use serde::{Deserialize, Serialize};

/// Where the wallpaper of each day comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Daily {
    #[default]
    Off,
    /// The picture of the day from Bing.
    Bing,
    /// Any photo.
    Photos,
    Nature,
    Space,
    City,
    Minimal,
    Calm,
    Anime,
    Ghibli,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Extras {
    /// Space shows what is selected in Explorer or on the desktop.
    pub look: bool,
    /// Videos and music play at once there.
    pub look_plays: bool,
    /// Emojis have a page next to what was copied.
    pub emoji: bool,
    /// Win and the full stop open that page, and not the one of Windows.
    pub emoji_key: bool,
    /// The colour of hands and people: 0 is yellow, 1 the lightest and 5 the darkest.
    pub emoji_tone: u8,
    /// Notes have a page in the home panel.
    pub notes: bool,
    pub daily: Daily,
    /// The bar moves by a few pixels now and then, for screens that remember what stands still.
    pub drift: bool,
    /// Minutes without anybody there after which the bar fades; 0 for never.
    pub fade: u32,
}
impl Default for Extras {
    fn default() -> Self {
        Self { look: true, look_plays: true, emoji: true, emoji_key: false, emoji_tone: 0, notes: true, daily: Daily::Off, drift: false, fade: 0 }
    }
}
