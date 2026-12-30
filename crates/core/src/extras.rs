//! What this fork adds to Smooth, as the settings have it. What it does is in `crates/extras`.
use serde::{Deserialize, Serialize};

/// Where the wallpaper of each day comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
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

/// The line around the window in front.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outline {
    #[default]
    Off,
    /// A pixel wide, drawn by Windows. The other windows get a quiet one.
    Thin,
    /// Drawn by us below the window. It can have two colours.
    Thick,
    /// A luminous liquid-glass specular rim drawn below the window.
    Glass,
}
/// The title bars that Windows draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Bars {
    #[default]
    Windows,
    Colour,
    Glass,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Corners {
    #[default]
    Windows,
    Round,
    Small,
    Square,
}

/// Text of several lines as it is kept: they end in one way, and there is nothing in it that nobody sees. For `edit::TextBox`.
pub fn lines(s: &str) -> String {
    // A whole log pasted by mistake is longer than this, a note is not.
    const MOST: usize = 200_000;
    s.replace("\r\n", "\n").replace('\r', "\n").chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).take(MOST).collect()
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
    pub outline: Outline,
    /// Two colours in a thick line.
    pub blend: bool,
    /// The second one, `#rrggbb`. Empty: one that goes with the first.
    pub second: String,
    pub bars: Bars,
    pub corners: Corners,
    /// How much of what is behind them glass windows let through, in per cent. At 0 they stay as they are.
    pub sheer: u8,
    /// Whether the glass effect applies to all eligible windows instead of Explorer alone.
    pub glass_all: bool,
    /// Strength of the Liquid Glass specular shine and luminous rim, 0..=100.
    pub glass_shine: u8,
    /// Colour saturation through the glass blur, 100..=200 (per cent).
    pub glass_vivid: u8,
    /// Width of the active window outline (Thick or Glass), 1..=6 px.
    pub line_width: u8,
    /// Opt-in bridge to Windhawk's `OS26 Liquid Glass` Explorer styler.
    pub deep_glass: bool,
    /// Windows takes over light or dark and the accent colour.
    pub follow: bool,
}
impl Default for Extras {
    fn default() -> Self {
        Self {
            look: true,
            look_plays: true,
            emoji: true,
            emoji_key: false,
            emoji_tone: 0,
            notes: true,
            daily: Daily::Off,
            drift: false,
            fade: 0,
            outline: Outline::Off,
            blend: true,
            second: String::new(),
            bars: Bars::Windows,
            corners: Corners::Windows,
            sheer: 0,
            glass_all: false,
            glass_shine: 65,
            glass_vivid: 155,
            line_width: 2,
            deep_glass: false,
            follow: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::edit::{Move, TextBox};

    #[test]
    fn a_page_keeps_its_lines() {
        let mut t = TextBox { lines: true, ..TextBox::new("a") };
        t.insert("\r\nb\rc\u{7}\td\n");
        assert_eq!((t.text.as_str(), t.caret), ("a\nb\nc\td\n", 8));
        t.delete(Move::Left);
        assert_eq!(t.text, "a\nb\nc\td");
        t.select_all();
        t.insert(&"long ".repeat(1000));
        assert_eq!(t.len(), 5000);
        // It is one after every change.
        t.commit_preedit("\n");
        assert!(t.lines && t.text.ends_with('\n'));
        // A line stays one.
        let mut t = TextBox::new("a");
        t.insert("\nb");
        assert_eq!(t.text, "a b");
    }

    #[test]
    fn old_search_key_does_not_break_extras_config() {
        let c = crate::config::Config::parse("[extras]\nsearch = true\noutline = \"thick\"\n[bar]\nstart_button = \"search\"\n");
        assert_eq!(c.extras.outline, crate::extras::Outline::Thick);
        assert_eq!(c.bar.start_button, crate::config::StartButton::Search);
    }
}
