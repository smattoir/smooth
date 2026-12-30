//! Translates GitHub release notes (both Fork Smooth and Original Smooth sections) into the active UI language
//! across all 40 languages supported by Smooth, with deterministic offline heading translation and on-disk caching.
use crate::lang::xt;
use smooth_core::release::{Note, Version};
use smooth_platform::{util, web};
use std::collections::HashMap;
use std::path::PathBuf;

const CACHE_FILE: &str = "notes-cache.json";
const MAX_API_BYTES: usize = 64 << 10;

fn cache_path() -> PathBuf {
    util::data_dir().join(CACHE_FILE)
}

fn load_cache() -> HashMap<String, Vec<CachedNote>> {
    std::fs::read(cache_path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_cache(map: &HashMap<String, Vec<CachedNote>>) {
    let p = cache_path();
    if let Some(parent) = p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec(map) {
        let part = p.with_extension("part");
        if std::fs::write(&part, &bytes).is_ok() {
            let _ = std::fs::rename(&part, &p);
        }
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
enum CachedNote {
    Head(String),
    Item(String),
    Text(String),
}
impl CachedNote {
    fn from_note(n: &Note) -> Self {
        match n {
            Note::Head(s) => Self::Head(s.clone()),
            Note::Item(s) => Self::Item(s.clone()),
            Note::Text(s) => Self::Text(s.clone()),
        }
    }
    fn into_note(self) -> Note {
        match self {
            Self::Head(s) => Note::Head(s),
            Self::Item(s) => Note::Item(s),
            Self::Text(s) => Note::Text(s),
        }
    }
}

/// Map Smooth language codes to standard BCP-47 / MyMemory language tags.
pub fn api_lang(code: &str) -> &'static str {
    match code {
        "zh-cn" => "zh-CN",
        "zh-tw" => "zh-TW",
        "nb" => "no",
        "ar" => "ar",
        "bg" => "bg",
        "bn" => "bn",
        "ca" => "ca",
        "cs" => "cs",
        "da" => "da",
        "de" => "de",
        "el" => "el",
        "en" => "en",
        "es" => "es",
        "et" => "et",
        "fa" => "fa",
        "fi" => "fi",
        "fr" => "fr",
        "hi" => "hi",
        "hr" => "hr",
        "hu" => "hu",
        "id" => "id",
        "it" => "it",
        "ja" => "ja",
        "kk" => "kk",
        "ko" => "ko",
        "lt" => "lt",
        "lv" => "lv",
        "nl" => "nl",
        "pl" => "pl",
        "pt" => "pt",
        "ro" => "ro",
        "ru" => "ru",
        "sk" => "sk",
        "sl" => "sl",
        "sr" => "sr",
        "sv" => "sv",
        "th" => "th",
        "tr" => "tr",
        "uk" => "uk",
        "vi" => "vi",
        _ => "en",
    }
}

/// Instant deterministic translation of standard changelog section headings via our 40-language UI catalog.
pub fn heading(raw: &str) -> Option<String> {
    let t = raw.trim();
    let low = t.to_lowercase();
    match low.as_str() {
        "new" | "nouveau" => Some(xt("New").into()),
        "fixed" | "corrigé" | "corrige" => Some(xt("Fixed").into()),
        "improved" | "better" | "amélioré" | "ameliore" => Some(xt("Improved").into()),
        "changed" | "modifié" | "modifie" => Some(xt("Changed").into()),
        "in short" | "en bref" => Some(xt("In short").into()),
        _ => {
            if t.starts_with(smooth_core::extras::NAME) {
                Some(t.into())
            } else if let Some(ver) = t.strip_prefix("Fork Smooth ").or_else(|| t.strip_prefix("fork smooth ")) {
                Some(format!("{} {}", xt("Fork Smooth"), ver.trim()))
            } else if let Some(ver) = t.strip_prefix("Smooth original ").or_else(|| t.strip_prefix("Original Smooth ")) {
                Some(format!("{} {}", xt("Original Smooth"), ver.trim()))
            } else if let Some(ver) = t.strip_prefix("Smooth ") {
                if ver.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                    Some(format!("{} {}", xt("Original Smooth"), ver.trim()))
                } else {
                    None
                }
            } else {
                None
            }
        }
    }
}

/// Heuristic detection of whether a release note line is written in French (`"fr"`) or English (`"en"`).
pub fn detect_source(section_hint: Option<&'static str>, text: &str) -> &'static str {
    if let Some(h) = section_hint {
        return h;
    }
    let has_fr_char = text.chars().any(|c| matches!(c, 'é' | 'è' | 'ê' | 'à' | 'ç' | 'ù' | 'ô' | 'î' | 'œ'));
    let low = format!(" {} ", text.to_lowercase());
    let has_fr_word = [" les ", " des ", " une ", " dans ", " pour ", " avec ", " mise à jour ", " fenêtre ", " barre "].iter().any(|w| low.contains(w));
    if has_fr_char || has_fr_word {
        "fr"
    } else {
        "en"
    }
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(*b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Parse the `responseData.translatedText` field from MyMemory's JSON response.
pub fn parse_mymemory(bytes: &[u8]) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let status = v.get("responseStatus").and_then(|s| s.as_u64().or_else(|| s.as_str()?.parse().ok())).unwrap_or(200);
    if status != 200 {
        return None;
    }
    let text = v.get("responseData")?.get("translatedText")?.as_str()?.trim();
    if text.is_empty() || text.contains("MYMEMORY WARNING") {
        return None;
    }
    Some(text.replace('\u{00A0}', " "))
}

fn translate_line(text: &str, src: &str, dst: &str, online: bool) -> Option<String> {
    if !online {
        return None;
    }
    if text.trim().is_empty() || src == dst {
        return Some(text.to_string());
    }
    // MyMemory caps query length around 500 bytes; split gently if a bullet is very long.
    if text.len() > 440 {
        let mut parts = vec![];
        for sent in text.split_inclusive(". ") {
            parts.push(translate_chunk(sent.trim(), src, dst).unwrap_or_else(|| sent.trim().to_string()));
        }
        return Some(parts.join(" "));
    }
    translate_chunk(text, src, dst)
}

fn translate_chunk(text: &str, src: &str, dst: &str) -> Option<String> {
    let url = format!("https://api.mymemory.translated.net/get?q={}&langpair={src}|{dst}", url_encode(text));
    let bytes = web::fetch(&url, MAX_API_BYTES, |_| {}).ok()?;
    parse_mymemory(&bytes)
}

/// Translate `notes` into `lang_code` (Smooth language code), using local headings, disk cache, and
/// live HTTPS translation only for lines whose source language differs from `lang_code`.
pub fn translate_notes(version: Version, lang_code: &str, notes: &[Note], online: bool) -> Vec<Note> {
    if notes.is_empty() {
        return vec![];
    }
    let key = format!("{version}:{lang_code}");
    let mut cache = load_cache();
    if let Some(hit) = cache.get(&key) {
        if hit.len() == notes.len() {
            return hit
                .iter()
                .map(|n| {
                    CachedNote::from_note(&match n {
                        CachedNote::Head(s) => Note::Head(s.clone()),
                        CachedNote::Item(s) => Note::Item(s.clone()),
                        CachedNote::Text(s) => Note::Text(s.clone()),
                    })
                    .into_note()
                })
                .collect();
        }
    }

    let dst = api_lang(lang_code);
    let mut section_hint: Option<&'static str> = None;
    let mut out = Vec::with_capacity(notes.len());
    let mut all_ok = true;

    for n in notes {
        match n {
            Note::Head(t) => {
                let low = t.trim().to_lowercase();
                if low.starts_with("smooth opaline") {
                    section_hint = None;
                } else if low.starts_with("fork smooth") || matches!(low.as_str(), "nouveau" | "corrigé" | "amélioré" | "modifié") {
                    section_hint = Some("fr");
                } else if low.starts_with("smooth ") || low.starts_with("original smooth") || matches!(low.as_str(), "new" | "fixed" | "better" | "improved" | "changed" | "in short") {
                    section_hint = Some("en");
                }
                if let Some(local) = heading(t) {
                    out.push(Note::Head(local));
                } else {
                    let src = detect_source(section_hint, t);
                    match translate_line(t, src, dst, online) {
                        Some(tr) => out.push(Note::Head(tr)),
                        None => {
                            all_ok = false;
                            out.push(Note::Head(t.clone()));
                        }
                    }
                }
            }
            Note::Item(t) => {
                let src = detect_source(section_hint, t);
                match translate_line(t, src, dst, online) {
                    Some(tr) => out.push(Note::Item(tr)),
                    None => {
                        all_ok = false;
                        out.push(Note::Item(t.clone()));
                    }
                }
            }
            Note::Text(t) => {
                let src = detect_source(section_hint, t);
                match translate_line(t, src, dst, online) {
                    Some(tr) => out.push(Note::Text(tr)),
                    None => {
                        all_ok = false;
                        out.push(Note::Text(t.clone()));
                    }
                }
            }
        }
    }

    if all_ok {
        // Keep cache compact (at most 12 entries).
        if cache.len() >= 12 {
            cache.clear();
        }
        cache.insert(key, out.iter().map(CachedNote::from_note).collect());
        save_cache(&cache);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::i18n;

    #[test]
    fn standard_headings_translate_locally() {
        let _one = crate::lang::ONE_LANGUAGE.lock().unwrap_or_else(|e| e.into_inner());
        i18n::set_language("fr");
        assert_eq!(heading("Fixed").as_deref(), Some("Corrigé"));
        assert_eq!(heading("New").as_deref(), Some("Nouveau"));
        assert_eq!(heading("Better").as_deref(), Some("Amélioré"));
        assert_eq!(heading("Smooth 0.7.1").as_deref(), Some("Smooth original 0.7.1"));
        assert_eq!(heading("Smooth Opaline 0.7.112").as_deref(), Some("Smooth Opaline 0.7.112"));
        assert_eq!(heading("Fork Smooth 0.7.111").as_deref(), Some("Fork Smooth 0.7.111"));
        i18n::set_language("en");
        assert_eq!(heading("Corrigé").as_deref(), Some("Fixed"));
        assert_eq!(heading("Nouveau").as_deref(), Some("New"));
        assert_eq!(heading("Amélioré").as_deref(), Some("Improved"));
        assert_eq!(heading("Smooth original 0.7.1").as_deref(), Some("Original Smooth 0.7.1"));
    }

    #[test]
    fn detects_french_vs_english_lines() {
        assert_eq!(detect_source(None, "Notifications show in the pill at once again."), "en");
        assert_eq!(detect_source(None, "Fenêtre des nouveautés après chaque mise à jour."), "fr");
        assert_eq!(detect_source(Some("en"), "Simple line"), "en");
    }

    #[test]
    fn parses_mymemory_json_and_rejects_warnings() {
        let ok = br#"{"responseData":{"translatedText":"Les notifications s'affichent."},"responseStatus":200}"#;
        assert_eq!(parse_mymemory(ok).as_deref(), Some("Les notifications s'affichent."));
        let warn = br#"{"responseData":{"translatedText":"MYMEMORY WARNING: YOU USED ALL AVAILABLE FREE TRANSLATIONS"},"responseStatus":200}"#;
        assert_eq!(parse_mymemory(warn), None);
        let err = br#"{"responseData":{"translatedText":"x"},"responseStatus":403}"#;
        assert_eq!(parse_mymemory(err), None);
    }
}
