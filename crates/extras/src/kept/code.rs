//! A theme as a short code that can be sent to somebody. There are only colours and numbers in it, nothing of whose it is. It comes
//! from strangers, so whatever it says is brought back to what the settings allow.
use super::Yours;
use smooth_core::color::Color;
use smooth_core::config::{Border, Glass, Theme};
use smooth_core::extras::{Bars, Corners, Material, Outline};

const BEGIN: &str = "opaline-";
/// Another number is for another order of what follows.
const FORM: u8 = 1;
const LONG: usize = 30;
const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
// The place in these lists is in the codes that are out there: only add at the end.
// Byte 27 was reserved and always zero in earlier Opaline codes.
const MATERIALS: [Material; 10] =
    [Material::Classic, Material::Clay, Material::Aurora, Material::Obsidian, Material::Cyberpunk, Material::Paper, Material::Bubble, Material::FrutigerAero, Material::Pixel, Material::Zen];
const THEMES: [Theme; 3] = [Theme::Auto, Theme::Dark, Theme::Light];
const GLASSES: [Glass; 3] = [Glass::Live, Glass::Wallpaper, Glass::Solid];
const BORDERS: [Border; 3] = [Border::Normal, Border::Clear, Border::Off];
const OUTLINES: [Outline; 4] = [Outline::Off, Outline::Thin, Outline::Thick, Outline::Glass];
const BARS: [Bars; 3] = [Bars::Windows, Bars::Colour, Bars::Glass];
const CORNERS: [Corners; 4] = [Corners::Windows, Corners::Round, Corners::Small, Corners::Square];

fn place<T: PartialEq>(all: &[T], v: &T) -> u8 {
    all.iter().position(|a| a == v).unwrap_or(0) as u8
}
/// A colour, or a word for where it comes from.
fn colour(s: &str) -> [u8; 4] {
    let q = |v: f32| (v * 255.0).round() as u8;
    match Color::parse(s) {
        Some(c) => [2, q(c.r), q(c.g), q(c.b)],
        None => [s.eq_ignore_ascii_case("auto") as u8, 0, 0, 0],
    }
}
fn sum(b: &[u8]) -> [u8; 2] {
    let n = b.iter().fold(0x811c_9dc5u32, |n, b| (n ^ *b as u32).wrapping_mul(0x0100_0193));
    ((n ^ n >> 16) as u16).to_le_bytes()
}
fn write(b: &[u8]) -> String {
    let mut out = String::from(BEGIN);
    for c in b.chunks(3) {
        let n = (0..3).fold(0u32, |n, i| n << 8 | *c.get(i).unwrap_or(&0) as u32);
        (0..=c.len()).for_each(|i| out.push(SIGNS[(n >> (18 - 6 * i) & 63) as usize] as char));
    }
    out
}
fn read(s: &str) -> Option<Vec<u8>> {
    let mut out = vec![];
    let (mut n, mut bits) = (0u32, 0);
    for c in s.bytes() {
        n = n << 6 & 0xffff | SIGNS.iter().position(|s| *s == c)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
        }
    }
    Some(out)
}

impl Yours {
    /// `accent`: the colour there is now. That of a wallpaper would be another one elsewhere.
    pub fn code(&self, accent: Color) -> String {
        let accent = if Color::parse(&self.accent).is_some() { colour(&self.accent) } else { colour(&accent.hex()) };
        let mut b = vec![
            FORM,
            place(&THEMES, &self.theme),
            place(&GLASSES, &self.glass),
            place(&BORDERS, &self.border),
            (self.tint * 100.0).round() as u8,
            place(&OUTLINES, &self.outline),
            place(&BARS, &self.bars),
            place(&CORNERS, &self.corners),
            self.blend as u8 | (self.glass_all as u8) << 1 | (self.follow as u8) << 2,
            self.sheer,
            self.glass_shine,
            self.glass_vivid,
            self.line_width,
            self.liquid_tint_strength,
            self.liquid_refract,
        ];
        for c in [accent, colour(&self.second), colour(&self.liquid_tint)] {
            b.extend(c);
        }
        b.push(place(&MATERIALS, &self.material));
        b.extend(sum(&b));
        debug_assert_eq!(b.len(), LONG);
        write(&b)
    }
    /// The first one in a text, whatever is written around it.
    pub fn from_code(text: &str) -> Option<Yours> {
        // Everything of the code has one byte for a letter, so a place in one is a place in the other.
        let small = text.to_ascii_lowercase();
        small.match_indices(BEGIN).find_map(|(at, _)| {
            let rest = &text[at + BEGIN.len()..];
            let end = rest.bytes().position(|b| !SIGNS.contains(&b)).unwrap_or(rest.len());
            Self::from_bytes(&read(&rest[..end])?)
        })
    }
    fn from_bytes(b: &[u8]) -> Option<Yours> {
        let (all, check) = b.split_at_checked(LONG - 2)?;
        if check != sum(all) || all[0] != FORM {
            return None;
        }
        let word = |at: usize, auto: &str| match all[at] {
            2 => format!("#{:02x}{:02x}{:02x}", all[at + 1], all[at + 2], all[at + 3]),
            1 => auto.to_string(),
            _ => String::new(),
        };
        Some(Yours {
            // Unknown future surfaces fall back to the original rendering.
            material: MATERIALS.get(all[27] as usize).copied().unwrap_or_default(),
            theme: *THEMES.get(all[1] as usize)?,
            glass: *GLASSES.get(all[2] as usize)?,
            border: *BORDERS.get(all[3] as usize)?,
            tint: all[4].clamp(30, 95) as f32 / 100.0,
            outline: *OUTLINES.get(all[5] as usize)?,
            bars: *BARS.get(all[6] as usize)?,
            corners: *CORNERS.get(all[7] as usize)?,
            blend: all[8] & 1 != 0,
            glass_all: all[8] & 2 != 0,
            follow: all[8] & 4 != 0,
            sheer: all[9].min(40),
            glass_shine: all[10].min(100),
            glass_vivid: all[11].clamp(100, 200),
            line_width: all[12].clamp(1, 6),
            liquid_tint_strength: all[13].min(100),
            liquid_refract: all[14].min(100),
            accent: word(15, ""),
            second: word(19, ""),
            liquid_tint: word(23, "auto"),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::color::rgb;
    use smooth_core::config::Config;

    fn one() -> Yours {
        let mut c = Config::default();
        (c.look.theme, c.look.accent, c.look.tint, c.look.border) = (Theme::Dark, "#ff4fd8".into(), 0.47, Border::Clear);
        (c.extras.outline, c.extras.bars, c.extras.corners, c.extras.sheer, c.extras.follow) = (Outline::Glass, Bars::Glass, Corners::Small, 14, true);
        (c.extras.second, c.extras.liquid_tint) = ("#27e0ff".into(), "#38bdf8".into());
        Yours::of(&c)
    }

    #[test]
    fn a_theme_comes_back_from_its_code() {
        let y = one();
        let code = y.code(rgb(0x112233));
        assert_eq!(code.len(), BEGIN.len() + 40, "{code}");
        assert_eq!(Yours::from_code(&code), Some(y.clone()));
        assert_eq!(Yours::from_code(&format!("Look é: `{code}`, nice!")), Some(y.clone()));
        assert_eq!(Yours::from_code(&format!("opaline-nothing and {code}")), Some(y));
    }
    #[test]
    fn codes_that_are_out_there_stay_good() {
        assert_eq!(one().code(rgb(0)), "opaline-AQEAAS8DAgIFDkGbAjJOAv9P2AIn4P8COL34AAWW");
    }
    #[test]
    fn the_colour_of_the_wallpaper_goes_along() {
        let mut y = one();
        for from in ["", "windows"] {
            y.accent = from.into();
            assert_eq!(Yours::from_code(&y.code(rgb(0x112233))).unwrap().accent, "#112233");
        }
        (y.second, y.liquid_tint) = (String::new(), "auto".into());
        let got = Yours::from_code(&y.code(rgb(0x112233))).unwrap();
        assert_eq!((got.second.as_str(), got.liquid_tint.as_str()), ("", "auto"));
    }
    #[test]
    fn what_is_wrong_is_not_taken() {
        let code = one().code(rgb(0));
        let mut slip = code.clone().into_bytes();
        slip[20] = if slip[20] == b'A' { b'B' } else { b'A' };
        for s in ["", "opaline-", "opaline-AAAA", &code[..code.len() - 2], std::str::from_utf8(&slip).unwrap(), "é opaline-é"] {
            assert_eq!(Yours::from_code(s), None, "{s}");
        }
        // Made by hand, with numbers that no setting has.
        let mut b = vec![255; LONG - 2];
        b[..9].copy_from_slice(&[FORM, 0, 0, 0, 255, 0, 0, 0, 255]);
        b.extend(sum(&b));
        let y = Yours::from_bytes(&b).unwrap();
        assert_eq!(y.material, Material::Classic);
        assert_eq!((y.tint, y.sheer, y.glass_vivid, y.line_width, y.accent.as_str()), (0.95, 40, 200, 6, ""));
        b[1] = 9;
        let n = sum(&b[..LONG - 2]);
        b[LONG - 2..].copy_from_slice(&n);
        assert_eq!(Yours::from_bytes(&b), None);
    }
}
