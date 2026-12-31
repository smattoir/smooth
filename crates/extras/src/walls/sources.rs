//! Where the pictures come from: what each section has on a day, and the addresses. The name of a picture says who has it:
//! `OHR.…` the picture of the day from Bing, `wh-…` Wallhaven, `ps-…` photos from Unsplash through Picsum, `na-…` NASA, `cl-…`
//! the open collection of the Cleveland Museum of Art, `we-…` what Wallpaper Engine has on this computer. None of them needs an
//! account or is told anything about the user; whoever searches tells them the words.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
use super::{gallery::enabled, words};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use smooth_core::extras::Daily;
use smooth_platform::{web, Result};

const BING: &str = "https://www.bing.com";
/// Bing tells of 8 days at most at a time, beginning up to 7 days ago.
const BING_PAGES: [&str; 2] = ["idx=0&n=8", "idx=7&n=8"];
const WALLHAVEN: &str = "https://wallhaven.cc";
const PICSUM: &str = "https://picsum.photos";
const NASA: &str = "https://images-api.nasa.gov";
const NASA_FILES: &str = "https://images-assets.nasa.gov/image";
const MUSEUM: &str = "https://openaccess-api.clevelandart.org";
const MUSEUM_FILES: &str = "https://openaccess-cdn.clevelandart.org";
const PHOTOS: i64 = 24;
/// So many paintings are asked for at a time; about a third of them have the shape of a screen.
const PAINTINGS: i64 = 48;
/// The museum has so many landscapes that each day of the week has its own.
const WEEK: i64 = 7;
/// A section goes through so many pages of its best pictures, one a day.
const DAYS: i64 = 30;
/// A picture for the list, where one can ask for a size.
pub const SMALL: (u32, u32) = (480, 270);
/// At least so large, however large the screen is.
const ENOUGH: (u32, u32) = (3840, 2160);

/// All sections, in the order they are shown.
pub const ALL: [Daily; 12] = [
    Daily::All,
    Daily::Nature,
    Daily::Space,
    Daily::City,
    Daily::Minimal,
    Daily::Calm,
    Daily::Anime,
    Daily::Art,
    Daily::Bing,
    Daily::Engine,
    // Only whoever has chosen one of them before still gets to see it.
    Daily::Photos,
    Daily::Ghibli,
];
/// What is no longer offered.
pub const PAST: [Daily; 2] = [Daily::Photos, Daily::Ghibli];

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
        Daily::All => "all",
        Daily::Art => "art",
        Daily::Engine => "engine",
        Daily::Words => "words",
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
        _ => None,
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
    pub size: [u32; 2],
    #[serde(skip)]
    pub thumb: String,
    pub query: String,
    pub rank: i64,
}

/// Only plain names: they become a part of paths and of addresses.
pub fn plain(id: &str) -> bool {
    let known = ["OHR.", "wh-", "ps-", "na-", "cl-", "we-", "cv-", "sw-"].iter().any(|p| id.starts_with(p));
    known && id.len() <= 120 && !id.contains("..") && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}
/// `page` counts only if it is on that `host`.
fn picture(id: String, title: &str, by: &str, page: &str, host: &str) -> Option<Picture> {
    let page = if page.starts_with(host) && !page.contains(char::is_whitespace) { page } else { "" };
    plain(&id).then(|| Picture { id, title: title.trim().into(), by: by.trim().into(), page: page.into(), ..Default::default() })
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
fn sized(mut p: Picture, v: &Value) -> Picture {
    let (w, h) = if v.get("dimension_x").is_some() { ("dimension_x", "dimension_y") } else { ("width", "height") };
    p.size = [number(v, w) as u32, number(v, h) as u32];
    p
}
fn wallhaven(v: &Value) -> (Vec<Picture>, i64) {
    let one = |i: &Value| {
        let ending = match text(i, "file_type") {
            "image/jpeg" => "jpg",
            "image/png" => "png",
            _ => return None,
        };
        let id = text(i, "id");
        let good = id.len() >= 4 && id.chars().all(|c| c.is_ascii_alphanumeric()) && text(i, "purity") == "sfw";
        good.then(|| picture(format!("wh-{id}-{ending}"), "", "", &format!("{WALLHAVEN}/w/{id}"), WALLHAVEN)).flatten().map(|p| sized(p, i))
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
/// How a picture may be shaped to be worth putting on a screen, and how large it is at least.
fn wide(w: f64, h: f64, least: f64) -> bool {
    w >= least && h > 0.0 && (1.25..=2.7).contains(&(w / h))
}
fn number(v: &Value, key: &str) -> f64 {
    v.get(key).and_then(|n| n.as_f64().or_else(|| n.as_str()?.parse().ok())).unwrap_or(0.0)
}
/// The large ones that are not too heavy.
fn nasa(v: &Value) -> Vec<Picture> {
    let one = |i: &Value| {
        let about = i.get("data")?.get(0)?;
        let id = text(about, "nasa_id");
        let whole = format!("{NASA_FILES}/{id}/{id}~orig.jpg");
        let file = list(i, "links").find(|l| text(l, "href") == whole)?;
        let good = wide(number(file, "width"), number(file, "height"), 1900.0) && number(file, "size") < 30e6;
        let by = Some(text(about, "secondary_creator")).filter(|b| !b.is_empty() && b.len() < 60).unwrap_or("NASA");
        good.then(|| picture(format!("na-{id}"), text(about, "title"), by, &format!("https://images.nasa.gov/details/{id}"), "https://images.nasa.gov/")).flatten().map(|p| sized(p, file))
    };
    v.get("collection").map(|c| list(c, "items").filter_map(one).collect()).unwrap_or_default()
}
/// Paintings that belong to everybody.
fn museum(v: &Value) -> Vec<Picture> {
    let one = |i: &Value| {
        let file = i.get("images")?.get("print")?;
        let id = text(file, "url").strip_prefix(MUSEUM_FILES)?.split('/').nth(1)?;
        let good = text(i, "share_license_status") == "CC0" && wide(number(file, "width"), number(file, "height"), 1900.0) && text(file, "url") == format!("{MUSEUM_FILES}/{id}/{id}_print.jpg");
        let by = list(i, "creators").next().map_or("", |c| text(c, "description")).split(" (").next().unwrap_or("");
        good.then(|| picture(format!("cl-{id}"), text(i, "title"), by, text(i, "url"), "https://clevelandart.org/")).flatten().map(|p| sized(p, file))
    };
    list(v, "data").filter_map(one).collect()
}
/// Of each list a few at a time, the first one the most, so that all of them are to be seen at once.
pub fn weave(first: Vec<Picture>, others: Vec<Vec<Picture>>) -> Vec<Picture> {
    let mut out = vec![];
    let mut first = first.into_iter().peekable();
    let mut others: Vec<_> = others.into_iter().filter(|o| !o.is_empty()).map(|o| o.into_iter().peekable()).collect();
    while first.peek().is_some() || others.iter_mut().any(|o| o.peek().is_some()) {
        out.extend(first.by_ref().take(2));
        out.extend(others.iter_mut().filter_map(|o| o.next()));
    }
    once(out)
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
/// Letters and digits as an address may have them.
fn address_of(words: &str) -> String {
    words.bytes().map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
fn ask_nasa(words: &str, page: i64) -> String {
    format!("{NASA}/search?q={}&media_type=image&page_size=60&page={page}", address_of(words))
}
fn ask_museum(words: &str, page: i64) -> String {
    let skip = (page - 1) * PAINTINGS;
    format!("{MUSEUM}/api/artworks/?q={}&type=Painting&cc0=1&has_image=1&limit={PAINTINGS}&skip={skip}&fields=id,title,creators,images,url,share_license_status", address_of(words))
}
/// Drawn ones and photos, without people. What is not for everybody is left out by its tags as well, for those who bring
/// pictures say themselves for whom they are.
fn search_wallhaven(words: &str, page: i64, screen: (u32, u32), strict: bool) -> String {
    let (w, h, shape) = (screen.0.min(2560), screen.1.min(1440), if strict { shape(screen) } else { "landscape" });
    let (w, h) = if strict { (w, h) } else { (w.min(1920), h.min(1080)) };
    wallhaven_query(words, page, &format!("atleast={w}x{h}&ratios={shape}"))
}
fn wallhaven_query(words: &str, page: i64, filters: &str) -> String {
    let without: String = ["bikini", "cleavage", "ecchi", "boobs", "swimwear", "lingerie", "underwear"].iter().map(|t| format!("%20-{t}")).collect();
    format!("{WALLHAVEN}/api/v1/search?q={}{without}&categories=110&purity=100&sorting=favorites&{filters}&page={page}", address_of(words))
}
/// What NASA has pictures of. Asked for a cat it shows a crater.
const HEAVENS: &[&str] = &[
    "space",
    "galaxy",
    "nebula",
    "planet",
    "earth",
    "moon",
    "mars",
    "jupiter",
    "saturn",
    "venus",
    "sun",
    "star",
    "stars",
    "aurora",
    "comet",
    "hubble",
    "webb",
    "rocket",
    "astronaut",
    "nasa",
    "universe",
    "cosmos",
    "eclipse",
    "milky",
];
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
fn museum_on(day: i64) -> Result<Vec<Picture>> {
    if !enabled(3) {
        return Ok(vec![]);
    }
    Ok(museum(&json(&ask_museum("landscape", page_of(day, WEEK).0))?))
}
fn nasa_on(day: i64) -> Result<Vec<Picture>> {
    if !enabled(1) {
        return Ok(vec![]);
    }
    const OF: [&str; 6] = ["nebula", "galaxy", "earth from space", "jupiter", "star cluster", "saturn"];
    let (of, page) = (OF[day.rem_euclid(OF.len() as i64) as usize], 1);
    Ok(nasa(&json(&ask_nasa(of, page))?))
}
fn bing_now() -> Result<Vec<Picture>> {
    if !enabled(2) {
        return Ok(vec![]);
    }
    let mut all = vec![];
    for page in BING_PAGES {
        all.extend(bing(&json(&format!("{BING}/HPImageArchive.aspx?format=js&{page}&mkt={}", country(smooth_core::i18n::language_code())))?));
    }
    Ok(once(all))
}
/// What there is for these words in all banks, and whether there is more. Fails only if none of them has answered.
/// `plain`: what `words::plain` made of what was typed.
pub fn find(plain: &str, page: i64, screen: (u32, u32)) -> Result<(Vec<Picture>, bool)> {
    if !words::decent(plain) {
        return Ok((vec![], false));
    }
    let english = words::english(plain);
    if !words::decent(&english) {
        return Ok((vec![], false));
    }
    let heavens = english.split(' ').any(|w| HEAVENS.contains(&w));
    let ask = |q: &str, strict| Ok::<_, smooth_platform::Error>(wallhaven(&json(&search_wallhaven(q, page, screen, strict))?));
    std::thread::scope(|s| {
        let large = s.spawn(|| {
            if !enabled(0) {
                return Ok((vec![], 1));
            }
            let mut got = ask(&english, true)?;
            // Of what is rare the smaller ones too, and by the name it was typed with.
            for q in [Some(&*english), (english != plain).then_some(plain)].into_iter().flatten() {
                if page == 1 && got.0.len() < 8 {
                    let more = ask(q, false)?;
                    got = (once(got.0.into_iter().chain(more.0).collect()), got.1.max(more.1));
                }
            }
            Ok::<_, smooth_platform::Error>(got)
        });
        let art = s.spawn(|| if !enabled(3) { Ok(vec![]) } else { Ok::<_, smooth_platform::Error>(museum(&json(&ask_museum(&english, page))?)) });
        let sky = s.spawn(|| if heavens && enabled(1) { Ok::<_, smooth_platform::Error>(nasa(&json(&ask_nasa(&english, page))?)) } else { Ok(vec![]) });
        let day = s.spawn(|| if page == 1 { bing_now() } else { Ok(vec![]) });
        let (large, art, sky, day) = (end(large), end(art), end(sky), end(day));
        if let (Err(e), Err(_), Err(_)) = (&large, &art, &day) {
            return Err(e.clone());
        }
        let (large, pages) = large.unwrap_or_default();
        let named = |p: &Picture| {
            let title = words::plain(&p.title);
            [plain, &english].iter().any(|q| q.split(' ').all(|w| title.split(' ').any(|t| t.starts_with(w))))
        };
        let day = day.unwrap_or_default().into_iter().filter(named).collect();
        // A painting whose text only mentions it far down is not what somebody looks for.
        let art = art.unwrap_or_default().into_iter().filter(|p| page > 1 || large.is_empty() || named(p) || PLACES.iter().any(|w| english.split(' ').any(|e| e == *w))).take(8).collect();
        Ok((weave(large, vec![day, sky.unwrap_or_default(), art]), pages > page))
    })
}
fn end<T>(t: std::thread::ScopedJoinHandle<Result<T>>) -> Result<T> {
    t.join().unwrap_or_else(|_| Err(windows::Win32::Foundation::E_FAIL.into()))
}
/// What painters have painted all the time, so that whatever they have fits.
const PLACES: &[&str] = &[
    "mountain",
    "sea",
    "ocean",
    "beach",
    "forest",
    "lake",
    "river",
    "waterfall",
    "winter",
    "snow",
    "autumn",
    "spring",
    "summer",
    "storm",
    "clouds",
    "sky",
    "sunset",
    "sunrise",
    "landscape",
    "nature",
    "tree",
    "castle",
    "boat",
];
/// The pictures of a section on that day, the one for the day itself first. Nothing if there was no useful answer.
pub fn fetch(of: Daily, day: i64, screen: (u32, u32)) -> Result<Vec<Picture>> {
    if let Some((kind, what)) = search(of) {
        if !enabled(0) {
            return if of == Daily::Space { nasa_on(day) } else { Ok(vec![]) };
        }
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
        if of == Daily::Space {
            return Ok(weave(all, vec![nasa_on(day).unwrap_or_default()]));
        }
        return Ok(once(all));
    }
    if of == Daily::Art {
        return museum_on(day);
    }
    if of == Daily::All {
        return everything(day, screen);
    }
    if of == Daily::Photos {
        return Ok(picsum(&json(&format!("{PICSUM}/v2/list?page={}&limit={PHOTOS}", page_of(day, DAYS).0))?));
    }
    bing_now()
}
/// A bit of every bank. Those that do not answer are left out.
/// Fetch a page for a different display without changing the daily rotation.
pub(super) fn oriented(at: &super::Place, ratio: &str, page: i64) -> Result<Vec<Picture>> {
    if !enabled(0) {
        return Ok(vec![]);
    }
    let url = if at.of == Daily::Words {
        let english = words::english(&at.words);
        if !words::decent(&at.words) || !words::decent(&english) {
            return Ok(vec![]);
        }
        wallhaven_query(&english, page, &format!("ratios={ratio}"))
    } else {
        let (kind, what) = search(at.of).unwrap_or(("110", "-women"));
        format!("{WALLHAVEN}/api/v1/search?q={}&categories={kind}&purity=100&sorting=favorites&ratios={ratio}&page={page}", what.replace(' ', "%20"))
    };
    Ok(wallhaven(&json(&url)?).0)
}
fn everything(day: i64, screen: (u32, u32)) -> Result<Vec<Picture>> {
    let best = format!("{WALLHAVEN}/api/v1/search?q=-women&categories=110&purity=100&sorting=toplist&topRange=1M&ratios={}&page={}", shape(screen), page_of(day, 5).0);
    std::thread::scope(|s| {
        let large = s.spawn(|| if enabled(0) { Ok::<_, smooth_platform::Error>(wallhaven(&json(&best)?).0) } else { Ok(vec![]) });
        let (day_of, art, sky) = (s.spawn(bing_now), s.spawn(|| museum_on(day)), s.spawn(|| nasa_on(day)));
        let few = |v: Option<Vec<Picture>>, n: usize| v.unwrap_or_default().into_iter().take(n).collect::<Vec<_>>();
        let large = few(large.join().ok().and_then(|r| r.ok()), 24);
        let others = [(day_of, 6), (art, 6), (sky, 4)].map(|(t, n)| few(t.join().ok().and_then(|r| r.ok()), n));
        Ok(weave(large, others.into()))
    })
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
    if let Some(n) = id.strip_prefix("na-") {
        return Some(format!("{NASA_FILES}/{n}/{n}~{}.jpg", if small { "thumb" } else { "orig" }));
    }
    if let Some(n) = id.strip_prefix("cl-") {
        return Some(format!("{MUSEUM_FILES}/{n}/{n}_{}.jpg", if small { "web" } else { "print" }));
    }
    if id.starts_with(super::engine::OURS) || id.starts_with("cv-") || id.starts_with("sw-") {
        return None;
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
        Daily::Art => MUSEUM_NAME,
        Daily::Engine => ENGINE_NAME,
        Daily::All | Daily::Words => "Wallhaven, NASA, Bing, Cleveland Museum of Art",
        _ => "Wallhaven",
    }
}
const MUSEUM_NAME: &str = "Cleveland Museum of Art";
pub const ENGINE_NAME: &str = "Wallpaper Engine";
/// Who has this one.
pub fn bank(id: &str) -> &'static str {
    match id.get(..3) {
        Some("OHR") => "Bing",
        Some("wh-") => "Wallhaven",
        Some("sw-") => "Steam Workshop",
        Some("cv-") => "Coverr",
        Some("ps-") => "Unsplash",
        Some("na-") => "NASA",
        Some("cl-") => MUSEUM_NAME,
        _ => ENGINE_NAME,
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
        Picture { id: id.into(), title: title.into(), by: by.into(), page: page.into(), ..Default::default() }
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
    fn nasa_and_the_museum_give_what_fits_a_screen() {
        let sky = |id: &str, w: u32, h: u32, size: u64| {
            json!({ "data": [{ "nasa_id": id, "title": "A nebula", "secondary_creator": "NASA/JPL" }], "links": [
                { "href": format!("https://images-assets.nasa.gov/image/{id}/{id}~thumb.jpg"), "width": 640, "height": 320 },
                { "href": format!("https://images-assets.nasa.gov/image/{id}/{id}~orig.jpg"), "width": w, "height": h, "size": size },
            ]})
        };
        let got = nasa(&json!({ "collection": { "items": [sky("PIA1", 2800, 1400, 1000), sky("PIA2", 1000, 3000, 1000), sky("PIA3", 9000, 5000, 80_000_000), sky("a/../b", 2800, 1400, 9)] } }));
        assert_eq!(got, [Picture { size: [2800, 1400], ..one("na-PIA1", "A nebula", "NASA/JPL", "https://images.nasa.gov/details/PIA1") }]);
        assert_eq!(address("na-PIA1", HD, false).unwrap(), "https://images-assets.nasa.gov/image/PIA1/PIA1~orig.jpg");
        let art = |id: &str, w: &str, right: &str| {
            json!({ "title": "A lake", "url": format!("https://clevelandart.org/art/{id}"), "share_license_status": right, "creators": [{ "description": "Some Body (British, 1727-1788)" }],
            "images": { "print": { "url": format!("https://openaccess-cdn.clevelandart.org/{id}/{id}_print.jpg"), "width": w, "height": "2000" } } })
        };
        let got = museum(&json!({ "data": [art("1984.59", "3400", "CC0"), art("1", "1500", "CC0"), art("2", "3400", "Copyrighted"), json!({ "images": {} })] }));
        assert_eq!(got, [Picture { size: [3400, 2000], ..one("cl-1984.59", "A lake", "Some Body", "https://clevelandart.org/art/1984.59") }]);
        assert_eq!(address("cl-1984.59", HD, true).unwrap(), "https://openaccess-cdn.clevelandart.org/1984.59/1984.59_web.jpg");
        assert_eq!((address("we-123", HD, false), bank("we-123"), bank("cl-1")), (None, "Wallpaper Engine", "Cleveland Museum of Art"));
    }
    #[test]
    fn oriented_results_use_original_dimensions() {
        let v = serde_json::json!({"data":[{"id":"abcd","file_type":"image/jpeg","purity":"sfw","dimension_x":2160,"dimension_y":3840}]});
        assert_eq!(wallhaven(&v).0[0].size, [2160, 3840]);
        for ratio in ["portrait", "21x9"] {
            let url = wallhaven_query("blue sea", 3, &format!("ratios={ratio}"));
            assert!(url.ends_with(&format!("&ratios={ratio}&page=3")));
            assert!(url.contains("blue%20sea") && url.contains("purity=100") && !url.contains("atleast="));
        }
    }
    #[test]
    fn a_search_asks_for_words_only_and_mixes_the_banks() {
        let url = search_wallhaven("red car", 2, (3840, 2160), true);
        assert!(url.contains("q=red%20car%20-bikini") && url.contains("purity=100&") && url.contains("categories=110") && url.contains("atleast=2560x1440") && url.ends_with("page=2"), "{url}");
        assert_eq!(address_of("猫&x"), "%E7%8C%AB%26x");
        assert_eq!(find("naked", 1, HD).unwrap(), (vec![], false));
        let l = |ids: &[&str]| ids.iter().map(|i| one(i, "", "", "")).collect::<Vec<_>>();
        let mixed = weave(l(&["a", "b", "c", "d", "e"]), vec![l(&["1"]), vec![], l(&["x", "y", "z", "a"])]);
        assert_eq!(mixed.iter().map(|p| p.id.as_str()).collect::<String>(), "ab1xcdyez");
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
