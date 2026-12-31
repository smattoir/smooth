//! Emojis, signs that are on few keyboards, and faces made of letters: which there are, finding one, and typing it where the
//! user was writing. The lists come from Unicode, see `data/make.py`.
use smooth_core::i18n;
use smooth_core::search::fold;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use windows::core::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

include!(concat!(env!("OUT_DIR"), "/names.rs"));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    /// Those used last.
    Recent,
    Smileys,
    People,
    Nature,
    Food,
    Travel,
    Activities,
    Objects,
    Symbols,
    Flags,
    /// Quotation marks, arrows, letters with accents.
    Signs,
    /// Faces made of letters.
    Faces,
}
impl Group {
    pub const ALL: [Group; 12] =
        [Group::Recent, Group::Smileys, Group::People, Group::Nature, Group::Food, Group::Travel, Group::Activities, Group::Objects, Group::Symbols, Group::Flags, Group::Signs, Group::Faces];
    fn of(name: &str) -> Option<Group> {
        Group::ALL.into_iter().find(|g| format!("{g:?}").to_lowercase() == name)
    }
}

pub struct Sign {
    pub text: &'static str,
    pub group: Group,
    /// The version of Unicode it came with. Older versions of Windows cannot draw the newest.
    version: u8,
    /// With `*` where a colour of skin goes.
    toned: Option<&'static str>,
    /// What to find it by, for those that Unicode has no name for.
    words: &'static str,
}
impl Sign {
    /// Whether it comes in several colours of skin.
    pub fn tones(&self) -> bool {
        self.toned.is_some()
    }
    /// With a colour of skin: 0 is yellow, 1 the lightest and 5 the darkest.
    pub fn with(&self, tone: u8) -> String {
        match (self.toned, char::from_u32(0x1f3fa + tone as u32)) {
            (Some(t), Some(skin)) if (1..=5).contains(&tone) => t.replace('*', skin.encode_utf8(&mut [0; 4])),
            _ => self.text.into(),
        }
    }
}

/// All of them, in the order of Unicode. A place in this list is what the rest of the program calls them by.
pub fn all() -> &'static [Sign] {
    static ALL: OnceLock<Vec<Sign>> = OnceLock::new();
    ALL.get_or_init(|| {
        let (mut all, mut group) = (vec![], Group::Smileys);
        for l in include_str!("../data/signs.txt").lines().filter(|l| !l.starts_with("# ") && !l.is_empty()) {
            if let Some(g) = l.strip_prefix('@').and_then(Group::of) {
                group = g;
                continue;
            }
            let mut parts = l.split('\t');
            let Some(text) = parts.next() else { continue };
            all.push(Sign { text, group, version: parts.next().and_then(|v| v.parse().ok()).unwrap_or(0), toned: parts.next(), words: "" });
        }
        for l in include_str!("../data/kaomoji.txt").lines().filter(|l| !l.starts_with('#')) {
            let Some((text, words)) = l.split_once('\t') else { continue };
            all.push(Sign { text, group: Group::Faces, version: 0, toned: None, words });
        }
        all
    })
}
/// Which one looks like this, in whatever colour of skin.
pub fn which(text: &str) -> Option<usize> {
    let bare = |s: &str| s.chars().filter(|c| !matches!(c, '\u{fe0f}' | '\u{1f3fb}'..='\u{1f3ff}')).collect::<String>();
    static PLACES: OnceLock<HashMap<String, usize>> = OnceLock::new();
    // The first of two that differ only in the wish for colour is the emoji.
    let places = PLACES.get_or_init(|| all().iter().enumerate().rev().map(|(i, s)| (bare(s.text), i)).collect());
    all().iter().position(|s| s.text == text).or_else(|| places.get(&bare(text)).copied())
}

/// What they are called in one language, and the same made easy to search.
struct Names {
    lines: Vec<&'static str>,
    easy: Vec<String>,
}
fn names(code: &str) -> Option<&'static Names> {
    static READ: Mutex<Vec<(&str, &Names)>> = Mutex::new(vec![]);
    let (code, packed) = NAMES.iter().find(|n| n.0 == code)?;
    let mut read = READ.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(n) = read.iter().find(|n| n.0 == *code) {
        return Some(n.1);
    }
    // They stay for good: whoever wanted them once will again.
    let text = String::from_utf8(miniz_oxide::inflate::decompress_to_vec(packed).ok()?).ok()?;
    let lines: Vec<&'static str> = Box::leak(text.into_boxed_str()).lines().collect();
    let easy = lines.iter().map(|l| easy(l)).collect();
    let names: &'static Names = Box::leak(Box::new(Names { lines, easy }));
    read.push((code, names));
    Some(names)
}
/// What it is called in the language of the interface, in English if it has no name there, or what it looks like.
pub fn name(i: usize) -> &'static str {
    let own = |code: &str| names(code)?.lines.get(i)?.split('|').next().filter(|n| !n.is_empty());
    own(i18n::language_code()).or_else(|| own("en")).unwrap_or_else(|| all().get(i).map_or("", |s| s.text))
}

/// As somebody may type it who leaves out what is hard to type: small letters without accents, and `œ` as two.
pub(crate) fn easy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            'œ' | 'Œ' => out.push_str("oe"),
            'æ' | 'Æ' => out.push_str("ae"),
            'ß' => out.push_str("ss"),
            c => out.push(fold(c)),
        }
    }
    out
}
/// The English name of the one that is called exactly so in that language, if it is a short one. `own`: made easy.
pub(crate) fn english(code: &str, own: &str) -> Option<&'static str> {
    let (from, to) = (names(code)?, names("en")?);
    let i = from.easy.iter().position(|l| l.split('|').next() == Some(own))?;
    to.easy.get(i)?.split('|').next().filter(|n| !n.is_empty() && n.split(' ').count() < 3 && !n.contains(':'))
}
/// How well a word fits a line of names: the name comes first in it.
fn fits(line: &str, word: &str) -> u32 {
    let starts = |t: &str| t.split(|c: char| !c.is_alphanumeric()).any(|w| w.starts_with(word));
    let mut parts = line.split('|');
    let name = parts.next().unwrap_or("");
    match () {
        _ if name == word => 60,
        _ if name.starts_with(word) => 40,
        _ if starts(name) => 30,
        _ => parts
            .map(|k| {
                if k == word {
                    24
                } else if k.starts_with(word) {
                    16
                } else {
                    starts(k) as u32 * 8
                }
            })
            .max()
            .unwrap_or(0),
    }
}
/// Faces as they are typed on a keyboard.
const TYPED: [(&str, &str); 22] = [
    (":)", "🙂"),
    (":-)", "🙂"),
    (":d", "😃"),
    (":-d", "😃"),
    ("xd", "😆"),
    (";)", "😉"),
    (";-)", "😉"),
    (":p", "😛"),
    (":-p", "😛"),
    (";p", "😜"),
    (":o", "😮"),
    (":(", "🙁"),
    (":-(", "🙁"),
    (":'(", "😢"),
    (":/", "😕"),
    (":|", "😐"),
    (":*", "😘"),
    ("b)", "😎"),
    ("<3", "❤️"),
    ("</3", "💔"),
    ("^^", "😊"),
    ("->", "→"),
];
/// Those that people use most, much as Unicode counts them, the first the most. Of several that fit they come first.
const LOVED: &str = "😂❤🤣👍😭🙏😘🥰😍😊🎉😁💕🥺😅🔥🤦🤷🙄😆🤗😉🎂🤔👏🙂😳🥳😎👌😔💪✨👀😋😏😢👉💯🌹🎈😃😡💐🤞😄🙌😀💋💀💔🤩😱😴☀🎁💩✅👋🚗🏠⭐🌙☕🍕🍺⚽🐶🐱";
fn loved(sign: &str) -> u32 {
    // With whatever wish for colour is behind it.
    let mut c = sign.chars().filter(|c| *c != '\u{fe0f}');
    let (Some(first), None) = (c.next(), c.next()) else { return 0 };
    LOVED.chars().position(|l| l == first).map_or(0, |i| 34 - i as u32 / 4)
}
/// Those that have to do with what is looked for, the best first. Understands the language of the interface and English.
pub fn find(query: &str) -> Vec<usize> {
    let q = easy(query.trim());
    if q.is_empty() {
        return vec![];
    }
    if let Some(i) = which(query.trim()) {
        return vec![i];
    }
    let face = TYPED.iter().find(|t| t.0 == q).and_then(|t| which(t.1));
    let words: Vec<&str> = q.split(|c: char| c.is_whitespace() || c == '-' || c == '\'' || c == '’').filter(|w| !w.is_empty()).collect();
    let (own, english) = (names(i18n::language_code()), names("en"));
    let score = |i: usize, s: &Sign| -> u32 {
        if s.group == Group::Faces {
            return words.iter().map(|w| if s.words.split(' ').any(|x| easy(x).starts_with(w)) { 5 } else { 0 }).min().unwrap_or(0);
        }
        let line = |n: Option<&'static Names>| n.and_then(|n| n.easy.get(i)).map_or("", |l| l.as_str());
        let (a, b) = (line(own), line(english));
        // `É` is found by the letter below its accent.
        let letter = (s.group == Group::Signs && s.text.chars().count() == 1 && easy(s.text) == q) as u32 * 50;
        let all = |line: &str| {
            let each: Vec<u32> = words.iter().map(|w| fits(line, w)).collect();
            if each.contains(&0) {
                0
            } else {
                // The whole of it, as in "red heart".
                each.iter().sum::<u32>() + if words.len() > 1 && line.split('|').next() == Some(&q) { 100 } else { 0 }
            }
        };
        match all(a).max((all(b) * 3).div_ceil(4)).max(letter) {
            0 => 0,
            n => n + loved(s.text),
        }
    };
    let mut found: Vec<(u32, usize)> = all().iter().enumerate().map(|(i, s)| (score(i, s), i)).filter(|f| f.0 > 0).collect();
    found.sort_by_key(|f| (std::cmp::Reverse(f.0), f.1));
    face.into_iter().chain(found.into_iter().map(|f| f.1).filter(|i| Some(*i) != face)).collect()
}

/// The emojis that the typeface of this Windows does not have. It draws a box in the place of a new one, and several in a row
/// in the place of a new combination. Takes a moment.
pub fn missing() -> HashSet<usize> {
    check().unwrap_or_default()
}
fn check() -> Result<HashSet<usize>> {
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let mut fonts = None;
        factory.GetSystemFontCollection(&mut fonts, false)?;
        let fonts = fonts.ok_or(Error::empty())?;
        let (mut at, mut there) = (0, BOOL(0));
        fonts.FindFamilyName(w!("Segoe UI Emoji"), &mut at, &mut there)?;
        if !there.as_bool() {
            return Ok(HashSet::new());
        }
        let font = fonts.GetFontFamily(at)?.GetFirstMatchingFont(DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)?;
        let format = factory.CreateTextFormat(w!("Segoe UI Emoji"), None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, 20.0, w!("en-us"))?;
        let wide = |t: &str| -> Result<f32> {
            let mut m = DWRITE_TEXT_METRICS::default();
            factory.CreateTextLayout(&t.encode_utf16().collect::<Vec<_>>(), &format, 1e4, 1e4)?.GetMetrics(&mut m)?;
            Ok(m.width)
        };
        let one = wide("😀")?;
        let mut out = HashSet::new();
        for (i, s) in all().iter().enumerate().filter(|(_, s)| !matches!(s.group, Group::Signs | Group::Faces)) {
            let first = s.text.chars().next().unwrap_or(' ');
            let joined = s.text.contains('\u{200d}');
            // Every Windows that Smooth runs on has the older ones.
            if s.version >= 12 && !font.HasCharacter(first as u32)?.as_bool() || joined && wide(s.text)? > one * 1.4 {
                out.insert(i);
            }
        }
        Ok(out)
    }
}

/// Type it into the window in front, without touching what was copied. `false` if Windows does not take it, as while a program
/// that runs as administrator is there.
pub fn type_out(text: &str) -> bool {
    // As the keys of `platform::keys`: our own hooks let them pass.
    const OURS: usize = 0x534d_4f4f;
    let key = |unit: u16, up: bool| {
        let flags = if up { KEYEVENTF_UNICODE | KEYEVENTF_KEYUP } else { KEYEVENTF_UNICODE };
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wScan: unit, dwFlags: flags, dwExtraInfo: OURS, ..Default::default() } } }
    };
    let all: Vec<INPUT> = text.encode_utf16().flat_map(|u| [key(u, false), key(u, true)]).collect();
    all.is_empty() || unsafe { SendInput(&all, size_of::<INPUT>() as i32) } as usize == all.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(q: &str) -> Vec<&'static str> {
        find(q).into_iter().map(|i| all()[i].text).collect()
    }

    #[test]
    fn every_language_has_a_line_for_every_sign() {
        let n = all().iter().filter(|s| s.group != Group::Faces).count();
        assert!(n > 1800, "{n}");
        assert_eq!(NAMES.len(), i18n::locales().len());
        for (code, _) in NAMES {
            assert!(i18n::find(code).is_some(), "{code}");
            let names = names(code).unwrap();
            assert_eq!((names.lines.len(), names.easy.len()), (n, n), "{code}");
            // Letters have no names, and a few of the newest emojis not in every language.
            let nameless = all().iter().zip(&names.lines).filter(|(s, l)| s.group != Group::Signs && l.split('|').next() == Some("")).count();
            assert!(nameless < 6, "{code}: {nameless}");
        }
        for g in Group::ALL.into_iter().filter(|g| *g != Group::Recent) {
            assert!(all().iter().any(|s| s.group == g), "{g:?}");
        }
    }
    #[test]
    fn they_are_found_by_name_in_two_languages() {
        let _one = crate::lang::ONE_LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        i18n::set_language("fr");
        assert_eq!(found("coeur rouge")[0], "❤️");
        assert_eq!(found("Cœur rouge")[0], "❤️");
        assert_eq!(found("coeur")[0], "❤️", "and not the one that doctors know");
        assert!(found("pouce")[..2].contains(&"👍"));
        assert!(found("chat").iter().take(4).any(|e| *e == "🐈"), "{:?}", &found("chat")[..4]);
        assert_eq!(found("red heart")[0], "❤️", "English is understood too");
        assert!(found("fleche droite").contains(&"→"));
        assert_eq!(found("e")[0..1].len(), 1);
        assert!(found("É").contains(&"É") && found("e").contains(&"É"));
        assert_eq!(found("<3")[0], "❤️");
        assert_eq!(found(":D")[0], "😃");
        assert_eq!(found("👍🏽"), ["👍"]);
        assert!(found("qwrtzpf").is_empty() && found("  ").is_empty());
        assert!(found("ours").contains(&"ʕ•ᴥ•ʔ"));
        assert_eq!(name(which("❤️").unwrap()), "cœur rouge");
        i18n::set_language("en");
        assert_eq!(name(which("❤️").unwrap()), "red heart");
        assert_eq!(name(which("ಠ_ಠ").unwrap()), "ಠ_ಠ");
    }
    #[test]
    fn what_people_use_most_is_among_the_emojis() {
        assert!(LOVED.chars().all(|c| which(&c.to_string()).is_some_and(|i| loved(all()[i].text) > 10)));
        assert!(loved("😂") > loved("🐱") && loved("🫀") == 0);
    }
    #[test]
    fn colours_of_skin() {
        let sign = |s: &str| &all()[which(s).unwrap()];
        assert_eq!(sign("👍").with(0), "👍");
        assert_eq!(sign("👍").with(3), "👍🏽");
        // The wish for colour goes when there is a skin.
        assert_eq!(sign("☝️").with(5), "☝🏿");
        assert_eq!(sign("👩‍❤️‍👨").with(1), "👩🏻‍❤️‍👨🏻");
        assert_eq!(sign("😀").with(3), "😀");
        assert!(sign("👍").tones() && !sign("😀").tones());
        assert_eq!(sign("👍").with(9), "👍");
    }
    #[test]
    fn windows_has_most_of_them() {
        let gone = missing();
        assert!(gone.len() < 400, "{}", gone.len());
        assert!(!gone.contains(&which("😀").unwrap()) && !gone.contains(&which("❤️").unwrap()));
    }
}
