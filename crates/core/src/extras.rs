//! What this fork adds to Smooth, as the settings have it. What it does is in `crates/extras`.
use serde::{Deserialize, Serialize};

/// How this fork is called where people see it. Files and folders keep the name of the original.
pub const NAME: &str = "Smooth Opaline";

/// The text of a release with the part of this fork in `lang`: what stands between `<!-- en -->` and `<!-- /en -->` gives way to
/// the lines `<!-- lang: … -->`, where there are any. GitHub does not show those.
pub fn own_words(md: &str, lang: &str) -> String {
    let mark = format!("<!-- {lang}: ");
    let own: Vec<&str> = md.lines().filter_map(|l| l.trim().strip_prefix(&mark)?.strip_suffix("-->")).collect();
    if own.is_empty() {
        return md.into();
    }
    let (mut out, mut english) = (vec![], false);
    for l in md.lines() {
        match l.trim() {
            "<!-- en -->" => {
                english = true;
                out.extend(own.iter().map(|l| l.trim_end()));
            }
            "<!-- /en -->" => english = false,
            _ if !english => out.push(l),
            _ => {}
        }
    }
    out.join("\n")
}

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
    /// A bit of every bank.
    All,
    /// Paintings.
    Art,
    /// What Wallpaper Engine has on this computer.
    Engine,
    /// What `daily_words` are about.
    Words,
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
/// The surface of Opaline panels, independent of the window outline.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Material {
    #[default]
    Classic,
    Clay,
    Aurora,
    Obsidian,
    Cyberpunk,
    Paper,
    Bubble,
    FrutigerAero,
    Pixel,
    Zen,
}
impl Material {
    pub fn rounding(self) -> f32 {
        match self {
            Self::Cyberpunk => 0.12,
            Self::Obsidian => 0.38,
            Self::Aurora => 0.8,
            Self::Paper => 0.23,
            Self::Bubble => 1.24,
            Self::FrutigerAero => 0.68,
            Self::Pixel => 0.0,
            Self::Zen => 0.52,
            _ => 1.0,
        }
    }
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
    /// What the wallpaper of each day is about, if it is one that was searched for.
    pub daily_words: String,
    /// Files have an entry in the menu of Explorer to convert them.
    pub convert_menu: bool,
    /// The bar moves by a few pixels now and then, for screens that remember what stands still.
    pub drift: bool,
    /// Minutes without anybody there after which the bar fades; 0 for never.
    pub fade: u32,
    pub material: Material,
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
    /// Liquid Glass tint colour (`""` = crystal clear, `"auto"` = the accent colour, or `#rrggbb`).
    pub liquid_tint: String,
    /// Liquid Glass tint intensity, 0..=100 %.
    pub liquid_tint_strength: u8,
    /// Liquid Glass optical refraction, chromatic diffraction and cursor-reactive specular strength, 0..=100 %.
    pub liquid_refract: u8,
    /// Whether the glass shines where the pointer is, and how much, 0..=100 %.
    pub glow: bool,
    pub glow_strength: u8,
    /// Opt-in bridge to Windhawk's `OS26 Liquid Glass` Explorer styler.
    pub deep_glass: bool,
    /// Mute master sound automatically if headphones disconnect and Windows falls back to speakers.
    pub private_audio: bool,
    /// Soundboard volume, 0..=100 %.
    pub board_volume: u8,
    /// Also play Soundboard clips on the local monitor output.
    pub board_monitor: bool,
    /// Target device ID for Soundboard microphone output (empty = auto virtual cable or default).
    pub board_device: String,
    /// Output device ID for Soundboard local monitor & online preview (empty = Windows default output).
    pub board_monitor_device: String,
    /// Show a quick-access Soundboard button directly on the bar.
    pub board_bar: bool,
    /// Ctrl + Alt + F1 to F9 play the first sounds, wherever one is.
    pub board_keys: bool,
    /// Alt + Z brings back settings that were just closed.
    pub back_key: bool,
    /// The volume is on a card above the bar, not in the pill.
    pub level_card: bool,
    /// Pinned tray icons are in the island of the clock.
    pub tray_inside: bool,
    /// The wheel over an app was set to its volume once. From then on the choice in the settings counts.
    pub wheel_set: bool,
    /// Our extension gives each window of a browser its own volume.
    pub browser_sound: bool,
    /// Install new Smooth fork releases automatically in the background.
    pub auto_update: bool,
    /// What is new in another language is translated on the internet.
    pub notes_online: bool,
    /// Windows takes over light or dark and the accent colour.
    pub follow: bool,
    /// What is next to an icon that grows makes room, as in a dock.
    pub wave: bool,
    /// Previews come out of their icon and go back into it.
    pub drops: bool,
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
            daily_words: String::new(),
            convert_menu: true,
            drift: false,
            fade: 0,
            material: Material::Classic,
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
            liquid_tint: "auto".into(),
            liquid_tint_strength: 50,
            liquid_refract: 78,
            glow: true,
            glow_strength: 50,
            deep_glass: false,
            private_audio: false,
            board_volume: 80,
            board_monitor: true,
            board_device: String::new(),
            board_monitor_device: String::new(),
            board_bar: true,
            board_keys: false,
            back_key: true,
            level_card: true,
            tray_inside: true,
            wheel_set: false,
            browser_sound: false,
            notes_online: true,
            auto_update: false,
            follow: false,
            wave: true,
            drops: true,
        }
    }
}

/// How much icons grow in a dock.
const DOCK: f32 = 2.0;
impl Extras {
    /// Everything that makes the icons behave as in a dock is on.
    pub fn dock(&self, c: &crate::config::Config) -> bool {
        self.wave && self.drops && c.bar.magnify && c.bar.growth >= DOCK - 0.05 && c.bar.hop && c.bar.labels && c.look.style == crate::config::MotionStyle::Springy
    }
}
/// One switch for all of that. Off again, the icons grow as they do in the original.
pub fn set_dock(c: &mut crate::config::Config, on: bool) {
    c.extras.wave = on;
    if on {
        c.extras.drops = true;
        (c.bar.magnify, c.bar.growth, c.bar.hop, c.bar.labels) = (true, DOCK, true, true);
        c.look.style = crate::config::MotionStyle::Springy;
    } else {
        c.bar.growth = 1.4;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn one_switch_makes_a_dock_and_takes_it_back() {
        let mut c = crate::config::Config::default();
        assert!(!c.extras.dock(&c));
        super::set_dock(&mut c, true);
        assert!(c.extras.dock(&c) && c.bar.growth == 2.0);
        super::set_dock(&mut c, false);
        assert!(!c.extras.dock(&c) && c.bar.magnify && c.bar.growth == 1.4);
    }

    use crate::edit::{Move, TextBox};

    #[test]
    fn a_release_speaks_the_language_of_the_reader() {
        let md = "### Smooth Opaline 1\n<!-- en -->\n- New\n<!-- /en -->\n<!-- fr: - Nouveau -->\n<!-- fr:  -->\n### Smooth original\n- Old";
        let fr = super::own_words(md, "fr");
        assert!(fr.contains("- Nouveau\n") && !fr.contains("- New") && fr.contains("- Old"));
        assert_eq!(super::own_words(md, "de"), md);
    }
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
