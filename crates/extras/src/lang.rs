//! The texts of the additions in all 40 languages supported by Smooth.
//! Each non-English language is compressed at build time in `build.rs` and unpacked only if selected.
use smooth_core::i18n;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

include!(concat!(env!("OUT_DIR"), "/lang.rs"));

type Catalog = HashMap<&'static str, &'static str>;
type Cache = HashMap<String, Option<&'static Catalog>>;

fn unpack(code: &str) -> Option<&'static Catalog> {
    let packed = LANGS.iter().find(|(c, _)| *c == code)?.1;
    let raw = miniz_oxide::inflate::decompress_to_vec(packed).ok()?;
    let text: &'static str = Box::leak(String::from_utf8(raw).ok()?.into_boxed_str());
    let map: Catalog = text.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once(" = ")).map(|(en, own)| (en, own.trim_end())).collect();
    Some(Box::leak(Box::new(map)))
}

fn own(code: &str) -> Option<&'static Catalog> {
    if code == "en" {
        return None;
    }
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let mut guard = cache.lock().unwrap_or_else(|e| e.into_inner());
    *guard.entry(code.to_string()).or_insert_with(|| unpack(code))
}

/// A text of the additions in the language of the interface.
pub fn xt(en: &'static str) -> &'static str {
    own(i18n::language_code()).and_then(|t| t.get(en).copied()).filter(|s| !s.is_empty()).unwrap_or_else(|| i18n::tr(en))
}
/// With something in the place of `{}`.
pub fn xt1(en: &'static str, what: impl std::fmt::Display) -> String {
    xt(en).replacen("{}", &what.to_string(), 1)
}
/// So many of something.
pub fn many(n: usize, one: &'static str, more: &'static str) -> String {
    // French counts nothing as one.
    let single = n == 1 || n == 0 && i18n::language_code() == "fr";
    xt1(if single { one } else { more }, n)
}

/// The language is the same for the whole program, so only one test at a time may choose it.
#[cfg(test)]
pub(crate) static ONE_LANGUAGE: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn find_call(code: &str, call: &str) -> Option<usize> {
        code.match_indices(call).map(|(i, _)| i).find(|&i| !code[..i].chars().next_back().is_some_and(|c| c == '_' || c.is_alphanumeric()))
    }

    /// Every text between `call` and the next quote.
    fn texts(code: &str, call: &str, into: &mut Vec<String>) {
        let mut rest = code;
        while let Some(i) = find_call(rest, call) {
            rest = &rest[i + call.len()..];
            let quoted = rest.trim_start();
            if let Some(q) = quoted.strip_prefix('"') {
                let end = q.char_indices().find(|(i, c)| *c == '"' && !q[..*i].ends_with('\\')).map_or(q.len(), |x| x.0);
                into.push(q[..end].replace("\\\"", "\"").replace("\\\\", "\\"));
            }
        }
    }
    fn sources(dir: &Path, into: &mut Vec<String>) {
        for f in std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()) {
            if f.is_dir() {
                sources(&f, into);
            } else if f.extension().is_some_and(|e| e == "rs") {
                into.push(std::fs::read_to_string(f).unwrap());
            }
        }
    }

    #[test]
    fn all_is_said_in_french() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = vec![];
        sources(&here.join("src"), &mut files);
        sources(&here.join("../shell/src/extras"), &mut files);
        let mut said = vec![];
        for f in &files {
            // Not the tests, this one above all.
            let code = f.split("#[cfg(test)]").next().unwrap_or(f);
            for call in ["xt(", "xt1("] {
                texts(code, call, &mut said);
            }
            // Both forms of a number.
            let mut rest = code;
            while let Some(i) = find_call(rest, "many(") {
                rest = &rest[i + 5..];
                let mut open = 1;
                let end = rest.find(|c| {
                    open += (c == '(') as i32 - (c == ')') as i32;
                    open == 0
                });
                let mut parts = rest[..end.unwrap_or(rest.len())].split('"');
                parts.next();
                while let (Some(t), _) = (parts.next(), parts.next()) {
                    said.push(t.into());
                }
            }
        }
        said.sort();
        said.dedup();
        assert!(said.len() > 20, "found only {}", said.len());
        let french = own("fr").unwrap();
        let missing: Vec<_> = said.iter().filter(|t| !french.contains_key(t.as_str()) && !i18n::known(t)).collect();
        assert!(missing.is_empty(), "not in fr.txt: {missing:#?}");
        let unused: Vec<_> = french.keys().filter(|k| !said.iter().any(|t| t == *k)).collect();
        assert!(unused.is_empty(), "nobody says: {unused:#?}");
        for (en, fr) in french {
            assert_eq!(en.matches("{}").count(), fr.matches("{}").count(), "{en}");
        }
    }

    #[test]
    fn finds_only_calls_at_identifier_boundaries() {
        assert_eq!(find_call("xt(\"start\")", "xt("), Some(0));
        let code = "text(\"no\"); context(\"no\"); next1(\"no\");xt1(\"one\", 1); _xt(\"no\");42xt(\"no\");mod::xt(\"two\"); xt(\"three\");";
        let mut said = vec![];
        texts(code, "xt(", &mut said);
        texts(code, "xt1(", &mut said);
        assert_eq!(said, ["two", "three", "one"]);
        assert!(find_call("somemany(1, \"no\", \"no\")", "many(").is_none());
        let many_code = "somemany(1, \"no\", \"no\");many(2, \"one\", \"many\")";
        assert_eq!(find_call(many_code, "many("), many_code.find(";many(").map(|i| i + 1));
    }

    #[test]
    fn every_packed_language_preserves_placeholders() {
        let french = own("fr").unwrap();
        assert!(LANGS.len() >= 39, "expected all 39 non-English Smooth languages, got {}", LANGS.len());
        for &(code, _) in LANGS {
            let map = own(code).unwrap_or_else(|| panic!("cannot unpack {code}"));
            let missing: Vec<_> = french.keys().filter(|k| !map.contains_key(*k)).collect();
            assert!(missing.is_empty(), "{code}.txt missing {} keys: {missing:?}", missing.len());
            for (en, val) in map {
                assert!(!val.is_empty(), "{code}.txt empty translation for {en}");
                assert_eq!(en.matches("{}").count(), val.matches("{}").count(), "{code}.txt placeholder mismatch for {en}: {val}");
            }
        }
    }

    #[test]
    fn what_smooth_says_already_is_taken_from_there() {
        let _one = ONE_LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        i18n::set_language("de");
        assert_eq!(xt("Close"), i18n::tr("Close"));
        assert_ne!(xt("Close"), "Close");
        assert_ne!(xt("Soundboard button on the bar"), "Soundboard button on the bar");
        i18n::set_language("en");
        assert_eq!(many(1, "{} item", "{} items"), "1 item");
        assert_eq!(many(3, "{} item", "{} items"), "3 items");
    }
}
