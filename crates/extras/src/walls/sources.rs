//! Where the pictures come from: what each section has on a day, and the addresses. The name of a picture says who has it:
//! `OHR.…` the picture of the day from Bing, `wh-…` Wallhaven, `ps-…` photos from Unsplash through Picsum. None of them is told
//! anything about the user.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use smooth_core::extras::Daily;
use smooth_platform::{web, Result};

const BING: &str = "https://www.bing.com";
/// Bing tells of 8 days at most at a time, beginning up to 7 days ago.
const BING_PAGES: [&str; 2] = ["idx=0&n=8", "idx=7&n=8"];
const WALLHAVEN: &str = "https://wallhaven.cc";
const PICSUM: &str = "https://picsum.photos";
const PHOTOS: i64 = 24;
/// A section goes through so many pages of its best pictures, one a day.
const DAYS: i64 = 30;
/// A picture for the list, where one can ask for a size.
pub const SMALL: (u32, u32) = (480, 270);
/// At least so large, however large the screen is.
const ENOUGH: (u32, u32) = (3840, 2160);

/// All sections, in the order they are shown.
pub const ALL: [Daily; 9] = [Daily::Bing, Daily::Photos, Daily::Nature, Daily::Space, Daily::City, Daily::Minimal, Daily::Calm, Daily::Anime, Daily::Ghibli];

/// In the names of files.
pub fn name(of: Daily) -> &'static str {
    match of {
        Daily::Off => "off",
        Daily::Bing => "bing",
        Daily::Photos => "photos",
        Daily::Nature => "nature",
        Daily::Space => "space",
        Daily::City => "city",
        Daily::Minimal => "minimal",
        Daily::Calm => "calm",
        Daily::Anime => "anime",
        Daily::Ghibli => "ghibli",
    }
}
/// The kind of picture Wallhaven is asked for, 100 for any and 010 for drawn ones, and what is to be on it. Leaving out pictures
/// of women keeps the lists to landscapes.
fn search(of: Daily) -> Option<(&'static str, &'static str)> {
    match of {
        Daily::Nature => Some(("100", "nature landscape -women")),
        Daily::Space => Some(("100", "space -women")),
        Daily::City => Some(("100", "cityscape -women")),
        Daily::Minimal => Some(("100", "minimalism -women")),
        Daily::Calm => Some(("010", "landscape -women")),
        Daily::Anime => Some(("010", "anime -women")),
        Daily::Ghibli => Some(("010", "studio ghibli")),
        Daily::Off | Daily::Bing | Daily::Photos => None,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picture {
    /// Its name here; a file can be called so.
    pub id: String,
    /// What is on it.
    pub title: String,
    /// Who made it.
    pub by: String,
    /// The page about it, for whoever wants to know more.
    pub page: String,
}

/// Only plain names: they become a part of paths and of addresses.
fn plain(id: &str) -> bool {
    let known = ["OHR.", "wh-", "ps-"].iter().any(|p| id.starts_with(p));
    known && id.len() <= 120 && !id.contains("..") && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}
/// `page` counts only if it is on that `host`.
fn picture(id: String, title: &str, by: &str, page: &str, host: &str) -> Option<Picture> {
    let page = if page.starts_with(host) && !page.contains(char::is_whitespace) { page } else { "" };
    plain(&id).then(|| Picture { id, title: title.trim().into(), by: by.trim().into(), page: page.into() })
}
fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v.get(key).and_then(Value::as_array).into_iter().flatten()
}
fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn bing(v: &Value) -> Vec<Picture> {
    let one = |i: &Value| {
        // "An old town, Somewhere (© Someone/Some Agency)"
        let (what, by) = text(i, "copyright").rsplit_once('(').map_or(("", ""), |(what, by)| (what, by.trim_end_matches(')').trim_start_matches('©')));
        let what = if what.trim().is_empty() { text(i, "title") } else { what };
        picture(text(i, "urlbase").strip_prefix("/th?id=")?.into(), what, by, text(i, "copyrightlink"), "https://www.bing.com/")
    };
    list(v, "images").filter_map(one).collect()
}
/// Only those that everybody may see, and how many pages there are.
fn wallhaven(v: &Value) -> (Vec<Picture>, i64) {
    let one = |i: &Value| {
        let ending = match text(i, "file_type") {
            "image/jpeg" => "jpg",
            "image/png" => "png",
            _ => return None,
        };
        let id = text(i, "id");
        let good = id.len() >= 4 && id.chars().all(|c| c.is_ascii_alphanumeric()) && text(i, "purity") == "sfw";
        good.then(|| picture(format!("wh-{id}-{ending}"), "", "", &format!("{WALLHAVEN}/w/{id}"), WALLHAVEN)).flatten()
    };
    let pages = v.pointer("/meta/last_page").and_then(Value::as_i64).unwrap_or(1);
    (list(v, "data").filter_map(one).collect(), pages.clamp(1, DAYS))
}
fn picsum(v: &Value) -> Vec<Picture> {
    let one = |i: &Value| {
        let wide = i.get("width")?.as_u64()? > i.get("height")?.as_u64()?;
        let id: u32 = text(i, "id").parse().ok()?;
        wide.then(|| picture(format!("ps-{id}"), "", text(i, "author"), text(i, "url"), "https://unsplash.com/")).flatten()
    };
    v.as_array().into_iter().flatten().filter_map(one).collect()
}
/// Each of them once.
fn once(all: Vec<Picture>) -> Vec<Picture> {
    let mut out: Vec<Picture> = vec![];
    for p in all {
        if !out.iter().any(|o| o.id == p.id) {
            out.push(p);
        }
    }
    out
}

/// The page for a day, and how often all of them have had their turn before.
fn page_of(day: i64, pages: i64) -> (i64, usize) {
    (1 + day.rem_euclid(pages), day.div_euclid(pages).max(0) as usize)
}
/// The shape to ask for. The picture is cut to that of the screen later.
fn shape((w, h): (u32, u32)) -> &'static str {
    match w as f32 / h.max(1) as f32 {
        r if r < 1.0 => "9x16",
        r if r > 2.0 => "21x9",
        _ => "16x9",
    }
}
fn ask_wallhaven(kind: &str, what: &str, page: i64, screen: (u32, u32)) -> String {
    let (w, h, shape) = (screen.0.min(ENOUGH.0), screen.1.min(ENOUGH.1), shape(screen));
    let what = what.replace(' ', "%20");
    format!("{WALLHAVEN}/api/v1/search?q={what}&categories={kind}&purity=100&sorting=favorites&atleast={w}x{h}&ratios={shape}&page={page}")
}
/// The country whose pictures Bing is asked for, so that what it says about them can be read.
fn country(language: &str) -> &'static str {
    match language {
        "fr" => "fr-FR",
        "de" => "de-DE",
        "es" => "es-ES",
        "it" => "it-IT",
        "ja" => "ja-JP",
        "pt" => "pt-BR",
        "zh-cn" => "zh-CN",
        "zh-tw" => "zh-TW",
        _ => "en-US",
    }
}

fn json(url: &str) -> Result<Value> {
    Ok(serde_json::from_str(&web::get(url)?).unwrap_or_default())
}
/// The pictures of a section on that day, the one for the day itself first. Nothing if there was no useful answer.
pub fn fetch(of: Daily, day: i64, screen: (u32, u32)) -> Result<Vec<Picture>> {
    if let Some((kind, what)) = search(of) {
        let ask = |page| Ok::<_, smooth_platform::Error>(wallhaven(&json(&ask_wallhaven(kind, what, page, screen))?));
        let (page, mut round) = page_of(day, DAYS);
        let (mut all, pages) = ask(page)?;
        if pages < DAYS {
            let (right, r) = page_of(day, pages);
            round = r;
            if right != page {
                all = ask(right)?.0;
            }
        }
        // When its page comes round again, another one is the first of it.
        let n = all.len().max(1);
        all.rotate_left(round % n);
        return Ok(once(all));
    }
    if of == Daily::Photos {
        return Ok(picsum(&json(&format!("{PICSUM}/v2/list?page={}&limit={PHOTOS}", page_of(day, DAYS).0))?));
    }
    let mut all = vec![];
    for page in BING_PAGES {
        all.extend(bing(&json(&format!("{BING}/HPImageArchive.aspx?format=js&{page}&mkt={}", country(smooth_core::i18n::language_code())))?));
    }
    Ok(once(all))
}

/// Where a picture is: about so large, of which Wallhaven knows nothing, or small for the list.
pub fn address(id: &str, screen: (u32, u32), small: bool) -> Option<String> {
    if !plain(id) {
        return None;
    }
    let (w, h) = if small { SMALL } else { screen };
    if let Some(rest) = id.strip_prefix("wh-") {
        let (name, ending) = rest.split_once('-')?;
        let folder = name.get(..2)?;
        return Some(match small {
            true => format!("https://th.wallhaven.cc/lg/{folder}/{name}.jpg"),
            false => format!("https://w.wallhaven.cc/full/{folder}/wallhaven-{name}.{ending}"),
        });
    }
    if let Some(n) = id.strip_prefix("ps-") {
        return Some(format!("{PICSUM}/id/{n}/{w}/{h}.jpg"));
    }
    Some(format!("{BING}/th?id={id}_UHD.jpg&w={w}&h={h}&rs=1&c=4"))
}
/// Who has the pictures of a section.
pub fn service(of: Daily) -> &'static str {
    match of {
        Daily::Bing => "Bing",
        Daily::Photos => "Unsplash",
        _ => "Wallhaven",
    }
}

/// Begins as a JPEG or a PNG does.
pub fn is_picture(b: &[u8]) -> bool {
    b.len() > 1024 && (b.starts_with(&[0xFF, 0xD8, 0xFF]) || b.starts_with(b"\x89PNG\r\n\x1a\n"))
}
pub fn file_name(id: &str, (w, h): (u32, u32)) -> String {
    format!("{id}_{w}x{h}.jpg")
}
/// Which picture is in one of our files.
pub fn id_of(file: &str) -> Option<&str> {
    let id = file.strip_suffix(".jpg")?.rsplit_once('_')?.0;
    plain(id).then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HD: (u32, u32) = (1920, 1080);
    fn one(id: &str, title: &str, by: &str, page: &str) -> Picture {
        Picture { id: id.into(), title: title.into(), by: by.into(), page: page.into() }
    }

    #[test]
    fn the_list_of_bing_is_read_and_what_is_of_no_use_left_out() {
        let got = bing(&json!({ "images": [
            { "urlbase": "/th?id=OHR.OldTown_FR-FR123", "title": "Info", "copyright": "An old town, Somewhere (© Someone/Some Agency)", "copyrightlink": "https://www.bing.com/search?q=x" },
            { "urlbase": "/th?id=OHR.Lake_EN-US1", "title": " A lake ", "copyrightlink": "javascript:void(0)" },
            { "urlbase": "/th?id=OHR.../../evil", "title": "x" },
            { "urlbase": "https://elsewhere/OHR.A_1" },
            { "title": "no address" },
        ]}));
        let first = one("OHR.OldTown_FR-FR123", "An old town, Somewhere", "Someone/Some Agency", "https://www.bing.com/search?q=x");
        assert_eq!(got, [first, one("OHR.Lake_EN-US1", "A lake", "", "")]);
        assert!(bing(&json!({})).is_empty());
    }
    #[test]
    fn wallhaven_gives_only_what_everybody_may_see() {
        let (got, pages) = wallhaven(&json!({ "meta": { "last_page": 12 }, "data": [
            { "id": "ly9qzq", "file_type": "image/jpeg", "purity": "sfw" },
            { "id": "9mjoy1", "file_type": "image/png", "purity": "sfw" },
            { "id": "aaaaaa", "file_type": "image/png", "purity": "sketchy" },
            { "id": "../../x", "file_type": "image/png", "purity": "sfw" },
            { "id": "bbbbbb", "file_type": "video/mp4", "purity": "sfw" },
        ]}));
        assert_eq!(got.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["wh-ly9qzq-jpg", "wh-9mjoy1-png"]);
        assert_eq!((pages, got[0].page.as_str()), (12, "https://wallhaven.cc/w/ly9qzq"));
        assert_eq!(wallhaven(&json!({})), (vec![], 1));
    }
    #[test]
    fn photos_are_the_wide_ones_with_who_made_them() {
        let got = picsum(&json!([
            { "id": "1015", "author": "Someone", "width": 6000, "height": 4000, "url": "https://unsplash.com/photos/x" },
            { "id": "7", "author": "Other", "width": 3000, "height": 4000 },
            { "id": "x/..", "author": "Other", "width": 6000, "height": 4000 },
        ]));
        assert_eq!(got, [one("ps-1015", "", "Someone", "https://unsplash.com/photos/x")]);
    }
    #[test]
    fn every_day_has_another_page_until_all_had_their_turn() {
        let pages: Vec<i64> = (0..12).map(|d| page_of(20_000 + d, 12).0).collect();
        assert!((1..=12).all(|p| pages.contains(&p)));
        assert_eq!(page_of(20_012, 12), (page_of(20_000, 12).0, page_of(20_000, 12).1 + 1));
        assert_eq!(page_of(5, 1).0, 1);
    }
    #[test]
    fn searches_ask_for_harmless_pictures_as_large_as_the_screen() {
        for of in ALL {
            let Some((kind, what)) = search(of) else { continue };
            let url = ask_wallhaven(kind, what, 3, HD);
            assert!(url.contains("purity=100&") && url.contains("atleast=1920x1080") && url.contains("ratios=16x9") && !url.contains(' '), "{url}");
        }
        assert_eq!((shape((3440, 1440)), shape((1080, 1920)), shape((1920, 1200))), ("21x9", "9x16", "16x9"));
        assert!(ask_wallhaven("100", "a", 1, (7680, 4320)).contains("atleast=3840x2160"));
    }
    #[test]
    fn addresses_stay_with_those_who_have_the_pictures() {
        assert_eq!(address("wh-ly9qzq-png", HD, false).unwrap(), "https://w.wallhaven.cc/full/ly/wallhaven-ly9qzq.png");
        assert_eq!(address("wh-ly9qzq-png", HD, true).unwrap(), "https://th.wallhaven.cc/lg/ly/ly9qzq.jpg");
        assert_eq!(address("ps-1015", HD, false).unwrap(), "https://picsum.photos/id/1015/1920/1080.jpg");
        assert!(address("OHR.A_1", HD, true).unwrap().starts_with("https://www.bing.com/th?id=OHR.A_1_UHD.jpg&w=480&h=270"));
        for bad in ["wh-ly", "x-1", "OHR.a/../b", "OHR.a&url=evil"] {
            assert_eq!(address(bad, HD, false), None, "{bad}");
        }
    }
    #[test]
    fn the_name_of_a_file_leads_back_to_its_picture() {
        for id in ["OHR.OldTown_EN-US123", "wh-ly9qzq-jpg", "ps-1015"] {
            assert_eq!(id_of(&file_name(id, HD)), Some(id));
        }
        assert_eq!((id_of("yours-0.jpg"), id_of("holiday.png")), (None, None));
    }
    #[test]
    fn only_pictures_are_kept() {
        let mut j = vec![0xFF, 0xD8, 0xFF, 0xE0];
        assert!(!is_picture(&j));
        j.resize(5000, 0);
        assert!(is_picture(&j) && !is_picture(&[b'<'; 5000]));
    }
}
