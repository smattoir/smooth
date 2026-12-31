//! What somebody typed, in English: the banks of pictures know little else. A short list of our own has what people look for on
//! wallpapers, and the names of the emojis have a lot of animals and things. Nobody is asked for it, so it works in a moment and
//! nothing is told to anyone. What is in neither, like the name of a game, stays as it is.
use crate::emoji;
use smooth_core::i18n;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The columns of the list after the English one.
const COLUMNS: [&str; 12] = ["fr", "de", "es", "it", "pt", "nl", "pl", "ru", "tr", "ja", "ko", "zh"];
/// Small words that mean nothing to a bank.
const SMALL: &[&str] = &[
    "a", "au", "aux", "avec", "d", "dans", "de", "des", "du", "en", "et", "l", "la", "le", "les", "sur", "un", "une", "am", "an", "auf", "das", "der", "die", "ein", "eine", "im", "in", "mit", "und",
    "vom", "von", "con", "del", "el", "los", "las", "y", "di", "e", "il", "lo", "nel", "da", "do", "dos", "no", "na", "het", "een", "van", "the", "of", "and",
];
/// Whoever looks for that finds nothing: what is shown here is for everybody.
const NEVER: &[&str] = &[
    "nsfw",
    "nude",
    "nudes",
    "nudity",
    "naked",
    "topless",
    "erotic",
    "erotica",
    "hentai",
    "ecchi",
    "porn",
    "porno",
    "xxx",
    "sex",
    "sexy",
    "lingerie",
    "striptease",
    "fetish",
    "bikini",
    "boobs",
    "ass",
    "nue",
    "nus",
    "nues",
    "seins",
    "erotique",
    "nackt",
    "erotik",
    "desnuda",
    "desnudo",
    "nuda",
    "nudo",
    "pelada",
    "naakt",
];
/// The most of what is typed that is looked at.
const LONG: usize = 80;

/// In small letters without accents, only letters and digits, with a space in between. What a bank would take for a command,
/// as `@` or `-`, is gone.
pub fn plain(typed: &str) -> String {
    let easy = emoji::easy(&typed.chars().take(LONG).collect::<String>());
    easy.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}
/// Whether that is something to look for.
pub fn decent(plain: &str) -> bool {
    !plain.is_empty() && !plain.split(' ').any(|w| NEVER.contains(&w))
}

fn column(code: &str) -> Option<usize> {
    let code = if code.starts_with("zh") { "zh" } else { code };
    COLUMNS.iter().position(|c| *c == code)
}
fn list(at: usize) -> &'static HashMap<String, &'static str> {
    static LISTS: [OnceLock<HashMap<String, &'static str>>; COLUMNS.len()] = [const { OnceLock::new() }; COLUMNS.len()];
    LISTS[at].get_or_init(|| {
        let mut all = HashMap::new();
        for l in include_str!("../../data/search.txt").lines().filter(|l| !l.starts_with('#')) {
            let mut parts = l.split('|');
            let Some(english) = parts.next() else { continue };
            for own in parts.nth(at).unwrap_or("").split(',') {
                let own = plain(own);
                if COLUMNS[at] == "de" {
                    // `Wüste` loses its dots where the list has `wueste`.
                    all.entry(own.replace("ae", "a").replace("oe", "o").replace("ue", "u")).or_insert(english);
                }
                all.entry(own).or_insert(english);
            }
        }
        all
    })
}
fn word(code: &str, own: &str) -> Option<&'static str> {
    if code == "fr" && matches!(own, "nebuleuse" | "nebuleuses") {
        return Some("nebula");
    }
    if SMALL.contains(&own) {
        return None;
    }
    let known = |w: &str| column(code).and_then(|c| list(c).get(w).copied());
    known(own).or_else(|| known(own.strip_suffix(['s', 'x'])?)).or_else(|| emoji::english(code, own))
}
/// In English, as far as it is known. `plain`: what `plain` made of it.
pub fn english(typed: &str) -> String {
    english_from(i18n::language_code(), typed)
}
fn english_from(code: &str, plain: &str) -> String {
    if code == "en" {
        return plain.into();
    }
    let words: Vec<&str> = plain.split(' ').collect();
    let (mut out, mut i, mut known) = (vec![], 0, false);
    while i < words.len() {
        // `coucher de soleil` before `soleil`.
        let hit = (1..=4.min(words.len() - i)).rev().find_map(|n| Some((n, word(code, &words[i..i + n].join(" "))?)));
        match hit {
            Some((n, e)) => {
                out.push(e.to_string());
                (i, known) = (i + n, true);
            }
            None => {
                out.push(words[i].into());
                i += 1;
            }
        }
    }
    // A title in another language stays whole.
    if known {
        out.retain(|w| !SMALL.contains(&w.as_str()));
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_has_all_languages() {
        for l in include_str!("../../data/search.txt").lines().filter(|l| !l.starts_with('#')) {
            assert_eq!(l.split('|').count(), COLUMNS.len() + 1, "{l}");
            assert!(l.split('|').all(|p| p.split(',').all(|w| !w.trim().is_empty())), "{l}");
        }
    }
    #[test]
    fn what_people_type_is_said_in_english() {
        let fr = |t: &str| english_from("fr", &plain(t));
        for (own, is) in [
            ("Montagne", "mountain"),
            ("nébuleuse", "nebula"),
            ("forêt", "forest"),
            ("chats", "cat"),
            ("Coucher de soleil sur la mer", "sunset sea"),
            ("voiture rouge", "car red"),
            ("ville la nuit", "city night"),
            ("chute d'eau", "waterfall"),
            ("été", "summer"),
            ("guitare", "guitar"),
            // Names stay as they are, and so does a title nobody knows.
            ("Naruto", "naruto"),
            ("L'Attaque des Titans", "l attaque des titans"),
            ("elden ring", "elden ring"),
        ] {
            assert_eq!(fr(own), is, "{own}");
        }
        assert_eq!((english_from("de", &plain("Wüste")), english_from("de", &plain("Bäume im Schnee"))), ("desert".into(), "tree snow".into()));
        assert_eq!((english_from("ja", &plain("猫")), english_from("zh-tw", &plain("極光")), english_from("ru", &plain("Закат"))), ("cat".into(), "aurora".into(), "sunset".into()));
        assert_eq!(english_from("en", &plain("Red car")), "red car");
    }
    #[test]
    fn commands_of_a_bank_are_only_words_here() {
        assert_eq!(plain("  @someone -women id:37 \"x\"&purity=111 "), "someone women id 37 x purity 111");
        assert!(plain(&"a ".repeat(500)).len() <= LONG);
        assert!(decent("mountain") && !decent("") && !decent("naked mountain"));
    }
}
