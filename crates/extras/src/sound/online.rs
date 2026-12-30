//! Online Soundboard libraries (Voicemod Tuna with thumbnails + MyInstants FR/Classics),
//! fetched directly over Windows WinHTTP (`smooth_platform::web`) with strict HTTPS host allowlisting.
use super::Pad;
use smooth_platform::image::{self, Pixels};
use smooth_platform::{util, web};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Which online soundboard catalog is being browsed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    #[default]
    Tuna,
    MyInstants,
}

/// Quick browse categories (same curated set as Monolithe).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Category {
    #[default]
    Fr,
    World,
    Games,
    Memes,
    Sfx,
    Anime,
}
impl Category {
    pub const ALL: [Category; 6] = [Category::Fr, Category::World, Category::Games, Category::Memes, Category::Sfx, Category::Anime];
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OnlineSound {
    pub title: String,
    pub mp3_url: String,
    pub color: String,
    pub image_url: Option<String>,
    pub source: Source,
}

const ALLOWED_MP3_HOSTS: &[&str] = &["www.myinstants.com", "*.voicemod.net"];
const ALLOWED_IMAGE_HOSTS: &[&str] = &["*.voicemod.net", "www.myinstants.com"];
const MAX_PAGE_BYTES: usize = 2 << 20;
const MAX_AUDIO_BYTES: usize = 12 << 20;
const MAX_IMAGE_BYTES: usize = 2 << 20;

fn url_encode_query(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => out.push(*b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .trim()
        .to_string()
}

fn truncate_at_char_boundary(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// Validate `https://host/path`: restricted ASCII hostname, no credentials/port, allowlisted host, clean path.
pub fn validate_https_url(url: &str, allowed_hosts: &[&str]) -> Result<String, String> {
    let rest = url.strip_prefix("https://").ok_or_else(|| "https required".to_string())?;
    let slash = rest.find('/').ok_or_else(|| "missing path".to_string())?;
    let host = rest[..slash].to_ascii_lowercase();
    let host_ok = !host.is_empty()
        && host.len() <= 253
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
        && !host.contains("..")
        && host.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-');
    if !host_ok {
        return Err("invalid host".into());
    }
    let raw_path = rest[slash..].split('#').next().unwrap_or("/");
    if raw_path.len() > 2048 || raw_path.chars().any(|c| c.is_control() || c == '\\') {
        return Err("invalid path".into());
    }
    let ok = allowed_hosts.iter().any(|h| match h.strip_prefix("*.") {
        Some(suf) => host == suf || host.ends_with(&format!(".{suf}")),
        None => host == *h,
    });
    if !ok {
        return Err(format!("host not allowed: {host}"));
    }
    let path = raw_path.replace(' ', "%20");
    Ok(format!("https://{host}{path}"))
}

/// Parse MyInstants HTML `<div class="instant">` blocks into sound items.
pub fn parse_myinstants_html(html: &str) -> Vec<OnlineSound> {
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    for chunk in html.split("class=\"instant\"").skip(1) {
        let slice = truncate_at_char_boundary(chunk, 2400);
        let Some(p_idx) = slice.find("play('") else { continue };
        let after_play = &slice[p_idx + 6..];
        let Some(p_end) = after_play.find('\'') else { continue };
        let mp3_path = &after_play[..p_end];
        if !mp3_path.starts_with("/media/sounds/") || !mp3_path.to_ascii_lowercase().ends_with(".mp3") {
            continue;
        }
        let color = slice
            .find("background-color:")
            .and_then(|ci| {
                let s = &slice[ci + 17..];
                let end = s.find([';', '"']).unwrap_or(s.len().min(9));
                let c = truncate_at_char_boundary(s, end).trim();
                (c.starts_with('#') && (c.len() == 4 || c.len() == 7) && c[1..].bytes().all(|b| b.is_ascii_hexdigit())).then(|| c.to_string())
            })
            .unwrap_or_else(|| "#e5533d".into());
        let title = slice
            .find("instant-link")
            .and_then(|ti| {
                let s = &slice[ti..];
                let gt = s.find('>')?;
                let after = &s[gt + 1..];
                let end = after.find("</a>")?;
                Some(decode_html_entities(&after[..end]))
            })
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| mp3_path.rsplit('/').next().unwrap_or("Sound").trim_end_matches(".mp3").replace(['-', '_'], " "));

        let full_url = format!("https://www.myinstants.com{mp3_path}");
        if seen.insert(full_url.clone()) {
            items.push(OnlineSound { title, mp3_url: full_url, color, image_url: None, source: Source::MyInstants });
            if items.len() >= 36 {
                break;
            }
        }
    }
    items
}

/// Parse Voicemod Tuna JSON search response into sound items.
pub fn parse_tuna_json(bytes: &[u8]) -> Result<Vec<OnlineSound>, String> {
    let root: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    const PALETTE: [&str; 6] = ["#e5533d", "#3b82f6", "#10b981", "#f59e0b", "#a855f7", "#ec4899"];
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    if let Some(arr) = root.get("items").and_then(|v| v.as_array()) {
        for (idx, it) in arr.iter().enumerate() {
            let title = it.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
            let mp3 = it.get("path").and_then(|v| v.as_str()).unwrap_or("").trim();
            if title.is_empty() || validate_https_url(mp3, ALLOWED_MP3_HOSTS).is_err() {
                continue;
            }
            if !seen.insert(mp3.to_string()) {
                continue;
            }
            let image_url = it
                .get("thumbnailS")
                .and_then(|v| v.as_str())
                .or_else(|| it.get("thumbnailM").and_then(|v| v.as_str()))
                .or_else(|| it.get("imagePath").and_then(|v| v.as_str()))
                .map(str::trim)
                .filter(|s| validate_https_url(s, ALLOWED_IMAGE_HOSTS).is_ok())
                .map(String::from);
            items.push(OnlineSound { title: title.to_string(), mp3_url: mp3.to_string(), color: PALETTE[idx % PALETTE.len()].to_string(), image_url, source: Source::Tuna });
        }
    }
    Ok(items)
}

/// Search Voicemod Tuna or MyInstants live.
pub fn search(query: &str, category: Category, source: Source) -> Result<Vec<OnlineSound>, String> {
    let q = query.trim();
    match source {
        Source::Tuna => {
            let effective = if !q.is_empty() {
                q
            } else {
                match category {
                    Category::Fr => "french meme",
                    Category::World => "viral",
                    Category::Games => "gaming",
                    Category::Memes => "meme",
                    Category::Sfx => "sound effect",
                    Category::Anime => "anime",
                }
            };
            let url = format!("https://tuna-api.voicemod.net/v1/sounds/search?search={}&sort=downloads&size=30&page=1", url_encode_query(effective));
            let bytes = web::fetch(&url, MAX_PAGE_BYTES, |_| {}).map_err(|e| e.message())?;
            parse_tuna_json(&bytes)
        }
        Source::MyInstants => {
            let path = if !q.is_empty() {
                format!("/en/search/?name={}", url_encode_query(q))
            } else {
                match category {
                    Category::Fr => "/en/index/fr/".into(),
                    Category::World => "/en/index/us/".into(),
                    Category::Games => "/en/categories/games/".into(),
                    Category::Memes => "/en/categories/memes/".into(),
                    Category::Sfx => "/en/categories/sound%20effects/".into(),
                    Category::Anime => "/en/categories/anime%20%26%20manga/".into(),
                }
            };
            let url = format!("https://www.myinstants.com{path}");
            let bytes = web::fetch(&url, MAX_PAGE_BYTES, |_| {}).map_err(|e| e.message())?;
            let html = String::from_utf8_lossy(&bytes);
            Ok(parse_myinstants_html(&html))
        }
    }
}

pub fn sounds_dir() -> PathBuf {
    let d = util::data_dir().join("sounds");
    let _ = std::fs::create_dir_all(d.join("covers"));
    d
}

pub fn slugify(name: &str) -> String {
    let clean: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).take(40).collect();
    let trimmed = clean.trim_matches('_');
    if trimmed.is_empty() {
        "sound".into()
    } else {
        trimmed.to_string()
    }
}

fn short_hash(s: &str) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

fn write_atomic(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let part = dest.with_extension("part");
    std::fs::write(&part, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&part, dest).map_err(|e| e.to_string())
}

/// Download an online clip into the user's local Soundboard library (MP3 + optional cover art).
pub fn download_clip(item: &OnlineSound) -> Result<Pad, String> {
    let url = validate_https_url(&item.mp3_url, ALLOWED_MP3_HOSTS)?;
    let bytes = web::fetch(&url, MAX_AUDIO_BYTES, |_| {}).map_err(|e| e.message())?;
    if bytes.len() < 256 {
        return Err("empty audio".into());
    }
    let stem = format!("{}_{:08x}", slugify(&item.title), (short_hash(&item.mp3_url) & 0xffff_ffff) as u32);
    let dir = sounds_dir();
    let mp3 = dir.join(format!("{stem}.mp3"));
    write_atomic(&mp3, &bytes)?;

    let cover = item.image_url.as_deref().and_then(|u| download_cover_file(u, &dir.join("covers"), &stem).ok()).map(|p| p.to_string_lossy().into_owned());
    Ok(Pad { name: item.title.clone(), path: mp3.to_string_lossy().into_owned(), cover, color: Some(item.color.clone()), favorite: false })
}

/// Download an online clip to a temporary preview file for isolated headphone auditioning.
pub fn fetch_preview(item: &OnlineSound) -> Result<PathBuf, String> {
    let url = validate_https_url(&item.mp3_url, ALLOWED_MP3_HOSTS)?;
    let bytes = web::fetch(&url, MAX_AUDIO_BYTES, |_| {}).map_err(|e| e.message())?;
    if bytes.len() < 256 {
        return Err("empty audio".into());
    }
    let dest = sounds_dir().join(format!("preview_{:08x}.mp3", (short_hash(&item.mp3_url) & 0xffff_ffff) as u32));
    write_atomic(&dest, &bytes)?;
    Ok(dest)
}

fn download_cover_file(image_url: &str, dest_dir: &Path, stem: &str) -> Result<PathBuf, String> {
    let url = validate_https_url(image_url, ALLOWED_IMAGE_HOSTS)?;
    let low_path = url.split('?').next().unwrap_or("").to_ascii_lowercase();
    let ext = if low_path.ends_with(".webp") {
        "webp"
    } else if low_path.ends_with(".jpg") || low_path.ends_with(".jpeg") {
        "jpg"
    } else {
        "png"
    };
    let dest = dest_dir.join(format!("{stem}.{ext}"));
    if dest.is_file() {
        return Ok(dest);
    }
    let bytes = web::fetch(&url, MAX_IMAGE_BYTES, |_| {}).map_err(|e| e.message())?;
    if bytes.len() < 64 {
        return Err("empty image".into());
    }
    write_atomic(&dest, &bytes)?;
    Ok(dest)
}

/// Load a cover thumbnail from a local path or allowlisted HTTPS URL, cached in `sounds/covers/`.
pub fn cover_pixels(src: &str) -> Option<Pixels> {
    if src.starts_with("https://") {
        let stem = format!("thumb_{:016x}", short_hash(src));
        let path = download_cover_file(src, &sounds_dir().join("covers"), &stem).ok()?;
        image::load(&path.to_string_lossy(), 96).ok()
    } else {
        image::load(src, 96).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_allowlist_blocks_unsafe_urls() {
        assert!(validate_https_url("https://cdn.voicemod.net/a/b.png", ALLOWED_IMAGE_HOSTS).is_ok());
        assert!(validate_https_url("https://www.myinstants.com/media/sounds/bruh.mp3", ALLOWED_MP3_HOSTS).is_ok());
        for bad in [
            "http://cdn.voicemod.net/a.mp3",
            "https://evil.example/a.mp3",
            "https://evilvoicemod.net/a.mp3",
            "https://cdn.voicemod.net.evil.example/a.mp3",
            "https://user:pw@cdn.voicemod.net/a.mp3",
            "https://cdn.voicemod.net:8443/a.mp3",
            "https://cdn.voicemod.net",
            "file:///C:/Windows/win.ini",
        ] {
            assert!(validate_https_url(bad, ALLOWED_MP3_HOSTS).is_err(), "{bad}");
        }
    }

    #[test]
    fn myinstants_parser_handles_utf8_and_entities() {
        let html = r#"<div class="instant"><button onclick="play('/media/sounds/bruh-1.mp3')" style="background-color:#12AB34;"></button><a class="instant-link">Bruh &amp; Co</a></div>"#;
        let items = parse_myinstants_html(html);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Bruh & Co");
        assert_eq!(items[0].color, "#12AB34");
        assert_eq!(items[0].mp3_url, "https://www.myinstants.com/media/sounds/bruh-1.mp3");
        // Multi-byte filler around 2400 bytes never panics.
        let filler = "é".repeat(1400);
        let big = format!("<div class=\"instant\" onclick=\"play('/media/sounds/ok.mp3')\" style=\"background-color:#a{filler}");
        let res = parse_myinstants_html(&big);
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].color, "#e5533d");
    }

    #[test]
    fn tuna_parser_filters_invalid_hosts() {
        let json = br#"{"items":[
            {"title":"Airhorn","path":"https://cdn.voicemod.net/s/airhorn.mp3","thumbnailS":"https://cdn.voicemod.net/i/airhorn.png"},
            {"title":"Bad","path":"https://evil.example/bad.mp3","thumbnailS":"https://evil.example/i.png"}
        ]}"#;
        let items = parse_tuna_json(json).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].title, "Airhorn");
        assert_eq!(items[0].image_url.as_deref(), Some("https://cdn.voicemod.net/i/airhorn.png"));
    }

    #[test]
    fn slugify_keeps_safe_ascii() {
        assert_eq!(slugify("Bruh! (Édition #1)"), "bruh____dition__1");
        assert_eq!(slugify("!!!"), "sound");
    }
}
