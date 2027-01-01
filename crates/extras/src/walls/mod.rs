//! Wallpapers from the internet: sections with other pictures every day, cut to the size of the screen. What the user had before
//! is copied first and can be put back. All of it is kept in `wallpapers`, in the folder of the program.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
mod desk;
pub mod engine;
pub mod gallery;
pub mod rest;
pub mod sources;
pub mod words;

use crate::encode::cut;
use crate::lang::xt;
use desk::{Slides, Slot};
use engine::Engine;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use smooth_core::extras::Daily;
use smooth_platform::util::{self, thread};
use smooth_platform::{web, Post};
use sources::Picture;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Only one job at a time changes the desktop or deletes files.
static JOB: Mutex<()> = Mutex::new(());
fn alone() -> MutexGuard<'static, ()> {
    JOB.lock().unwrap_or_else(|e| e.into_inner())
}

/// Windows takes a moment to put a picture up, usually less than half a second.
const SETTLE: Duration = Duration::from_secs(10);
const STEP: Duration = Duration::from_millis(50);
/// The most bytes of a picture. Some of those drawn without loss are large.
const LARGE: usize = 60 << 20;
/// A small picture with more bytes is made smaller.
const HEAVY: usize = 150 << 10;
/// So many of Wallpaper Engine are among those of all banks.
const FEW: usize = 8;
/// So many small pictures are fetched at once.
const HANDS: usize = 4;
/// What the copies of the user's own pictures begin with.
const YOURS: &str = "yours-";

/// What is looked at: a section, or what was found for some words.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Place {
    pub of: Daily,
    /// Only for `Daily::Words`, as `words::plain` leaves them.
    pub words: String,
}
impl Place {
    pub fn new(of: Daily, words: &str) -> Place {
        Place { of, words: if of == Daily::Words { words::plain(words) } else { String::new() } }
    }
}
/// How often more can be asked for.
pub const PAGES: i64 = 10;

/// One of the wallpapers to choose from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Pick {
    /// What the user had before.
    Yours,
    Picture(String),
}
/// What did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    Offline,
    NotSaved,
    NotSet,
    NotKept,
    NothingKept,
    /// Wallpaper Engine did not start.
    EngineOff,
}
impl Trouble {
    pub fn say(self) -> &'static str {
        match self {
            Trouble::Offline => xt("The pictures cannot be reached at the moment"),
            Trouble::NotSaved => xt("The picture cannot be saved"),
            Trouble::NotSet => xt("Windows did not take the picture"),
            Trouble::NotKept => xt("Your own wallpaper could not be copied, so everything stays as it is"),
            Trouble::NothingKept => xt("There is no wallpaper of your own to go back to"),
            Trouble::EngineOff => xt("Wallpaper Engine did not start"),
        }
    }
}
/// What the interface is told.
pub enum News {
    FailedBank(usize),
    Oriented(Place, Vec<Picture>),
    Metadata(String, [u32; 2], u8),
    /// What there is in a section.
    Pictures(Place, Vec<Picture>),
    /// More of the same, and nothing if that was all.
    More(Place, Vec<Picture>),
    /// What is on the desktop.
    Now(Pick),
    /// A small picture of it is in that file.
    Small(Pick, String),
    /// The list of a section is of today, or why it is not.
    Looked(Place, Result<(), Trouble>),
    /// Wallpaper Engine is on this computer.
    Engine,
    /// A change is done, or why it is not.
    Changed(Result<(), Trouble>),
    /// The picture of the day is on the desktop, or why it is not.
    Day(Result<(), Trouble>),
}

/// What is remembered.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// The user's own pictures: the screen, and the name of the file in our folder.
    yours: Vec<(String, String)>,
    /// They were shown one after the other.
    slides: Option<Slides>,
    /// The last picture that was put up by itself.
    daily: String,
    /// The one that Wallpaper Engine shows because it was chosen here.
    engine: String,
    /// What Wallpaper Engine showed before anything was chosen here: the screens as it calls them, and the files.
    engine_before: Vec<(String, String)>,
}
/// What a section had when it was asked last.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Listed {
    revision: u64,
    /// On which day, in days since 1970.
    day: i64,
    words: String,
    pictures: Vec<Picture>,
}

fn dir() -> PathBuf {
    let d = util::data_dir().join("wallpapers");
    let _ = std::fs::create_dir_all(d.join("small"));
    d
}
fn list_file(of: Daily) -> String {
    format!("list-{}.json", sources::name(of))
}
fn small_file(id: &str) -> PathBuf {
    dir().join("small").join(format!("{id}.jpg"))
}
fn show(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}
fn read<T: DeserializeOwned + Default>(name: &str) -> T {
    std::fs::read(dir().join(name)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
/// What is remembered. If it is there but cannot be read, writing it again would forget the user's own wallpaper.
fn read_kept() -> Result<Kept, Trouble> {
    match std::fs::read(dir().join("kept.json")) {
        Ok(b) => serde_json::from_slice(&b).map_err(|_| Trouble::NotKept),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Kept::default()),
        Err(_) => Err(Trouble::NotKept),
    }
}
/// Next to it first and then in its place, so that nobody ever reads a half.
fn write_whole(path: &Path, b: &[u8]) -> std::io::Result<()> {
    let part = path.with_extension("part");
    std::fs::write(&part, b)?;
    std::fs::rename(&part, path)
}
fn write<T: Serialize>(name: &str, v: &T) -> std::io::Result<()> {
    write_whole(&dir().join(name), &serde_json::to_vec(v)?)
}
/// In days since 1970, where the user is.
pub fn today() -> i64 {
    util::local_now().div_euclid(86_400)
}
/// How large the largest screen is. The pictures are cut to it.
fn screen() -> (u32, u32) {
    let all = util::monitors().into_iter().map(|m| (m.w.max(1) as u32, m.h.max(1) as u32));
    all.max_by_key(|(w, h)| *w as u64 * *h as u64).unwrap_or((1920, 1080))
}

fn same(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}
/// The picture of ours that is in a file, and nothing for one of the user's.
fn ours(path: &str, folder: &Path) -> Option<String> {
    let p = Path::new(path);
    let inside = p.parent().is_some_and(|d| same(d, folder));
    sources::id_of(p.file_name().filter(|_| inside)?.to_str()?).map(String::from)
}
fn current(slots: &[Slot], folder: &Path) -> Pick {
    slots.iter().find_map(|s| ours(&s.path, folder)).map_or(Pick::Yours, Pick::Picture)
}
/// Snapshot the actual selection on explicit scene save, even before the gallery opens.
pub fn current_picture() -> Pick {
    on_desktop(&slots(), &read("kept.json"))
}
/// What is on the desktop, with what Wallpaper Engine shows above it.
fn on_desktop(slots: &[Slot], kept: &Kept) -> Pick {
    if kept.engine.is_empty() {
        current(slots, &dir())
    } else {
        Pick::Picture(kept.engine.clone())
    }
}
/// What to call the copy. When the original is gone Windows has a JPEG whose name has no ending.
fn ending(path: &Path) -> String {
    let e = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if (2..=5).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric()) {
        e
    } else {
        "jpg".into()
    }
}
/// Where Windows keeps the picture it has put up.
fn windows_copy() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Themes\TranscodedWallpaper")
}

/// Whether a screen shows something of the user's that was not kept yet. One without a picture never takes the place of a picture.
fn is_new(s: &Slot, kept: &Kept, folder: &Path) -> bool {
    if s.path.is_empty() {
        return !kept.yours.iter().any(|(screen, f)| *screen == s.screen || !f.is_empty());
    }
    let p = Path::new(&s.path);
    let copy = p.parent().is_some_and(|d| same(d, folder)) && p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().starts_with(YOURS));
    !copy && ours(&s.path, folder).is_none()
}
/// With the picture of a screen in the place of the one before.
fn with(kept: &Kept, screen: &str, file: String) -> Kept {
    let others = kept.yours.iter().filter(|(s, _)| s != screen).cloned();
    Kept { yours: others.chain([(screen.to_string(), file)]).collect(), ..kept.clone() }
}
/// Copy what the user has on the desktop, unless that was done before.
fn keep(slots: &[Slot], kept: &Kept) -> std::io::Result<Kept> {
    let folder = dir();
    let new: Vec<&Slot> = slots.iter().filter(|s| is_new(s, kept, &folder)).collect();
    if new.is_empty() {
        return Ok(kept.clone());
    }
    let mut next = Kept { slides: desk::slides(), ..kept.clone() };
    for (i, s) in new.into_iter().enumerate() {
        if s.path.is_empty() {
            next = with(&next, &s.screen, String::new());
            continue;
        }
        let mut name = format!("{YOURS}{}-{i}.{}", util::now(), ending(Path::new(&s.path)));
        if std::fs::copy(&s.path, folder.join(&name)).is_err() {
            name = format!("{YOURS}{}-{i}.jpg", util::now());
            std::fs::copy(windows_copy(), folder.join(&name))?;
        }
        next = with(&next, &s.screen, name);
    }
    write("kept.json", &next)?;
    Ok(next)
}

/// Whether a file in our folder can be deleted: only pictures of ours that no screen shows, and only while Windows says what all
/// of them show. The copies of the user's own stay for ever.
fn can_go(name: &str, slots: &[Slot], elsewhere: &[String], folder: &Path) -> bool {
    let known = !slots.is_empty() && slots.iter().all(|s| !s.screen.is_empty() && !s.path.is_empty());
    let shown = slots.iter().map(|s| &s.path).chain(elsewhere).any(|p| same(Path::new(p), &folder.join(name)));
    known && !shown && (sources::id_of(name).is_some() || name.ends_with(".part"))
}
/// Delete what nobody needs any more. Only when nobody else is at it, and when a change has settled.
fn tidy(slots: &[Slot]) {
    let folder = dir();
    let remove = |d: &Path, can_go: &dyn Fn(&str) -> bool| {
        for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
            if f.path().is_file() && can_go(&f.file_name().to_string_lossy()) {
                let _ = std::fs::remove_file(f.path());
            }
        }
    };
    let mut listed: Vec<String> = sources::ALL.iter().chain(&[Daily::Words]).flat_map(|of| read::<Listed>(&list_file(*of)).pictures).map(|p| format!("{}.jpg", p.id)).collect();
    listed.extend(gallery::stars().iter().map(|p| format!("{}.jpg", p.id)));
    // A half of a small one belongs to somebody who is fetching it.
    remove(&folder.join("small"), &|name| {
        !name.ends_with(".part")
            && !((gallery::remote(name) || name.starts_with("wh-"))
                && folder.join("small").join(name).metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok()).is_some_and(|age| age.as_secs() < 86400))
            && !listed.iter().any(|l| l == name)
    });
    let elsewhere = desk::everywhere();
    remove(&folder, &|name| can_go(name, slots, &elsewhere, &folder));
}

fn fetched(id: &str, screen: (u32, u32), small: bool) -> Result<Vec<u8>, Trouble> {
    let url = sources::address(id, screen, small).ok_or(Trouble::Offline)?;
    web::fetch(&url, if small { LARGE / 10 } else { LARGE }, |_| {}).ok().filter(|b| sources::is_picture(b)).ok_or(Trouble::Offline)
}
/// The file with the picture, cut to the screen.
fn full(id: &str, screen: (u32, u32)) -> Result<PathBuf, Trouble> {
    let file = dir().join(sources::file_name(id, screen));
    if file.exists() {
        return Ok(file);
    }
    let b = fetched(id, screen, false)?;
    let part = file.with_extension("part");
    cut(&b, screen, &part).map_err(|_| Trouble::NotSaved)?;
    std::fs::rename(&part, &file).map_err(|_| Trouble::NotSaved)?;
    Ok(file)
}

/// Tell what a place has: at once what is known of it, and then what is new. `open` turns false when nobody looks at it any more.
pub fn look(post: Post<News>, at: Place, open: Arc<AtomicBool>) {
    thread("wallpapers", move || {
        let known = known(&at);
        if !known.pictures.is_empty() {
            post(News::Pictures(at.clone(), known.pictures.clone()));
        }
        let (slots, folder) = (slots(), dir());
        let kept: Kept = read("kept.json");
        let now = on_desktop(&slots, &kept);
        let copy = kept.yours.iter().find(|(_, f)| !f.is_empty()).map(|(_, f)| folder.join(f));
        let own = match now {
            Pick::Yours => slots.iter().find(|s| !s.path.is_empty()).map(|s| PathBuf::from(&s.path)).filter(|p| p.is_file()).or(copy),
            Pick::Picture(_) => copy,
        };
        post(News::Now(now));
        if let Some(p) = own {
            post(News::Small(Pick::Yours, show(&p)));
        }
        let engine = gallery::enabled(4).then(Engine::find).flatten();
        if engine.is_some() {
            post(News::Engine);
        }
        if at.of == Daily::Engine {
            let all = engine.map(|e| e.all()).unwrap_or_default();
            post(News::Pictures(at.clone(), all.iter().map(|a| a.0.clone()).collect()));
            tell_small(&post, &all);
            return post(News::Looked(at, Ok(())));
        }
        let there: Vec<&Picture> = known.pictures.iter().filter(|p| small_file(&p.id).exists()).collect();
        there.iter().for_each(|p| gallery::small(&post, p, &small_file(&p.id)));
        // What is here already does not wait for the internet.
        let here = match (&engine, at.of) {
            (Some(e), Daily::Words) if words::decent(&at.words) => engine::matching(e.all(), &at.words, &words::english(&at.words)),
            // A few of them among all others, every day some more of them.
            (Some(e), Daily::All) => {
                let mut all = e.all();
                let n = all.len().max(1);
                all.rotate_left((today().rem_euclid(1000) as usize * FEW) % n);
                all.truncate(FEW);
                all
            }
            _ => vec![],
        };
        if !here.is_empty() && known.pictures.is_empty() {
            post(News::Pictures(at.clone(), here.iter().map(|a| a.0.clone()).collect()));
        }
        tell_small(&post, &here);
        let done = refresh(&post, &at, &known, here, &open);
        post(News::Looked(at, done));
    });
}
/// Their small pictures are used where they are.
fn tell_small(post: &Post<News>, all: &[(Picture, PathBuf)]) {
    all.iter().for_each(|(p, small)| gallery::small(post, p, small));
}
/// What was found the last time.
fn known(at: &Place) -> Listed {
    Some(read::<Listed>(&list_file(at.of))).filter(|l| l.words == at.words && l.revision == gallery::settings().revision).unwrap_or_default()
}
fn refresh(post: &Post<News>, at: &Place, known: &Listed, here: Vec<(Picture, PathBuf)>, open: &AtomicBool) -> Result<(), Trouble> {
    let (base, extra) = std::thread::scope(|s| {
        let job = s.spawn(|| gallery::extra(at, 1, post));
        let base = todays(at, screen());
        (base, job.join().unwrap_or_default())
    });
    let mut new = match base {
        // Without the internet there is still what is here.
        Err(_) if !here.is_empty() || extra.iter().any(|e| !e.is_empty()) => Listed::default(),
        new => new?,
    };
    if !open.load(Relaxed) {
        return Ok(());
    }
    new.pictures = sources::weave(new.pictures, extra);
    let here: Vec<Picture> = here.into_iter().map(|h| h.0).collect();
    let all = if at.of == Daily::All { sources::weave(new.pictures.clone(), vec![here]) } else { here.into_iter().chain(new.pictures.iter().cloned()).collect() };
    if all != known.pictures {
        post(News::Pictures(at.clone(), all));
    }
    fetch_small(post, &new.pictures, &known.pictures, open);
    // Not while a picture is being put up.
    let _alone = alone();
    tidy(&slots());
    Ok(())
}
/// The small pictures of these. `known`: those that are what they were before.
fn fetch_small(post: &Post<News>, new: &[Picture], known: &[Picture], open: &AtomicBool) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..HANDS {
            s.spawn(|| {
                while let Some(p) = new.get(next.fetch_add(1, Relaxed)).filter(|_| open.load(Relaxed)) {
                    let small = small_file(&p.id);
                    let there = small.exists();
                    if there && known.contains(p) {
                        continue;
                    }
                    if there || gallery::thumbnail(p).is_ok_and(|b| keep_small(&small, &b)) {
                        gallery::small(post, p, &small);
                    }
                }
            });
        }
    });
}
/// Some have none that is really small.
fn keep_small(file: &Path, b: &[u8]) -> bool {
    if b.len() > HEAVY {
        let part = file.with_extension("part");
        if cut(b, sources::SMALL, &part).is_ok() && std::fs::rename(&part, file).is_ok() {
            return true;
        }
    }
    write_whole(file, b).is_ok()
}
/// An explicit request for a scene preview never changes the desktop wallpaper.
pub fn preview_scene(post: Post<News>, id: String) {
    if !crate::kept::scene::public_picture(&id) {
        return;
    }
    thread("scene thumbnail", move || {
        let small = small_file(&id);
        if small.is_file() || fetched(&id, screen(), true).is_ok_and(|b| keep_small(&small, &b)) {
            post(News::Small(Pick::Picture(id), show(&small)));
        }
    });
}
pub fn oriented(post: Post<News>, at: Place, shape: usize, page: i64, open: Arc<AtomicBool>) {
    thread("orientation", move || {
        let ratio = match shape {
            2 => "portrait",
            3 => "21x9",
            _ => "landscape",
        };
        if let Ok(items) = sources::oriented(&at, ratio, page) {
            if open.load(Relaxed) {
                post(News::Oriented(at, items.clone()));
                fetch_small(&post, &items, &[], &open);
            }
        }
    });
}
/// More of what is looked at. `page`: how often that was asked before, and once more.
pub fn more(post: Post<News>, at: Place, page: i64, open: Arc<AtomicBool>) {
    thread("wallpapers", move || {
        let screen = screen();
        let got = match at.of {
            Daily::Words => sources::find(&at.words, page + 1, screen).map(|f| f.0),
            // Those of the next days.
            of => sources::fetch(of, today() + page, screen),
        };
        let extra = gallery::extra(&at, page + 1, &post);
        if !open.load(Relaxed) {
            return post(News::Looked(at, Ok(())));
        }
        let done = got.map(|got| {
            let mut all = known(&at);
            let new: Vec<Picture> = got.into_iter().filter(|p| !all.pictures.iter().any(|o| o.id == p.id)).collect();
            all.pictures.extend(new.iter().cloned());
            // First, so that nobody takes the small ones for left over.
            let _ = write(&list_file(at.of), &all);
            let new = sources::weave(new, extra);
            post(News::More(at.clone(), new.clone()));
            fetch_small(&post, &new, &[], &open);
        });
        post(News::Looked(at, done.map_err(|_| Trouble::Offline)));
    });
}
/// The pictures of a place for today. It is asked once a day, except for Bing, which has its new one at any time.
fn todays(at: &Place, screen: (u32, u32)) -> Result<Listed, Trouble> {
    let revision = gallery::settings().revision;
    let (day, of) = (today(), at.of);
    let known = known(at);
    if known.day == day && !known.pictures.is_empty() && of != Daily::Bing {
        return Ok(known);
    }
    let pictures = match of {
        Daily::Words => sources::find(&at.words, 1, screen).map_err(|_| Trouble::Offline)?.0,
        Daily::Engine if !gallery::enabled(4) => vec![],
        Daily::Engine => Engine::find().map(|e| e.all()).unwrap_or_default().into_iter().map(|a| a.0).collect(),
        _ => sources::fetch(of, day, screen).unwrap_or_default(),
    };
    // That there is nothing for some words is an answer.
    if pictures.is_empty() && of != Daily::Words {
        return Err(Trouble::Offline);
    }
    let new = Listed { revision, day, words: at.words.clone(), pictures };
    if of != Daily::Engine {
        // Without it on the disk, the next one asks again.
        let _ = write(&list_file(of), &new);
    }
    Ok(new)
}

/// Wait until the desktop is as it should be. Windows says at once that it is, and goes on with the old picture for a while.
/// Whoever deletes that before leaves the desktop black.
fn settled(done: impl Fn(&[Slot]) -> bool, now: impl Fn() -> Vec<Slot>, most: Duration) -> bool {
    let start = Instant::now();
    loop {
        if done(&now()) {
            return true;
        }
        if start.elapsed() >= most {
            return false;
        }
        std::thread::sleep(STEP);
    }
}
fn slots() -> Vec<Slot> {
    desk::now().unwrap_or_default()
}
fn all_show(slots: &[Slot], file: &Path) -> bool {
    !slots.is_empty() && slots.iter().all(|s| same(Path::new(&s.path), file))
}

/// Put a picture on every screen, once the user's own is safe.
fn put_up(id: &str, screen: (u32, u32), clicked: bool) -> Result<Kept, Trouble> {
    if id.starts_with(engine::OURS) || id.starts_with("cv-") {
        return put_up_engine(id, clicked);
    }
    let file = full(id, screen)?;
    let now = desk::now().map_err(|_| Trouble::NotSet)?;
    let kept = keep(&now, &read_kept()?).map_err(|_| Trouble::NotKept)?;
    desk::set_all(&show(&file)).map_err(|_| Trouble::NotSet)?;
    if !settled(|s| all_show(s, &file), slots, SETTLE) {
        return Err(Trouble::NotSet);
    }
    // What was clicked is to be seen. One that comes by itself leaves alone what somebody has chosen elsewhere.
    if clicked || !kept.engine.is_empty() {
        let before = Engine::find().map(|e| e.leave()).unwrap_or_default();
        return without_engine(kept, before);
    }
    Ok(kept)
}
/// Remember what Wallpaper Engine had before anything of ours, and that it shows nothing of ours now.
fn without_engine(kept: Kept, before: Vec<(String, String)>) -> Result<Kept, Trouble> {
    let first = kept.engine.is_empty() && kept.engine_before.is_empty();
    let next = Kept { engine: String::new(), engine_before: if first { before } else { kept.engine_before.clone() }, ..kept.clone() };
    if next != kept {
        write("kept.json", &next).map_err(|_| Trouble::NotKept)?;
    }
    Ok(next)
}
fn put_up_engine(id: &str, clicked: bool) -> Result<Kept, Trouble> {
    let kept = read_kept()?;
    let engine = Engine::find().ok_or(Trouble::NotSet)?;
    let before = if id.starts_with("cv-") { engine.show_file(&gallery::movie(id)?, clicked)? } else { engine.show(id, clicked)? };
    let first = kept.engine.is_empty() && kept.engine_before.is_empty();
    let next = Kept { engine: id.into(), engine_before: if first { before } else { kept.engine_before.clone() }, ..kept };
    write("kept.json", &next).map_err(|_| Trouble::NotKept)?;
    Ok(next)
}
/// The user's own wallpaper again.
fn put_back() -> Result<(), Trouble> {
    let (mut kept, folder) = (read_kept()?, dir());
    if !kept.engine.is_empty() || !kept.engine_before.is_empty() {
        if let Some(e) = Engine::find() {
            if kept.engine_before.is_empty() {
                e.leave();
            }
            e.back(&kept.engine_before);
        }
        (kept.engine, kept.engine_before) = (String::new(), vec![]);
        write("kept.json", &kept).map_err(|_| Trouble::NotKept)?;
        // Below it nothing has been changed.
        if kept.yours.is_empty() || current(&slots(), &folder) == Pick::Yours {
            return Ok(());
        }
    }
    if kept.yours.is_empty() {
        return Err(Trouble::NothingKept);
    }
    let theirs = |s: &[Slot]| !s.is_empty() && current(s, &folder) == Pick::Yours;
    if kept.slides.as_ref().is_some_and(|s| desk::set_slides(s).is_ok()) && settled(theirs, slots, SETTLE) {
        return Ok(());
    }
    // The folder may be gone. The picture that was shown last is not.
    let own = own(&kept, &slots(), &folder);
    desk::set_each(&own).map_err(|_| Trouble::NotSet)?;
    let shows = |now: &[Slot], s: &Slot| now.iter().any(|n| n.screen == s.screen && same(Path::new(&n.path), Path::new(&s.path)));
    let done = |now: &[Slot]| theirs(now) && own.iter().filter(|s| !s.path.is_empty()).all(|s| shows(now, s));
    settled(done, slots, SETTLE).then_some(()).ok_or(Trouble::NotSet)
}
/// The user's own picture for each screen there is now. One that is new gets that of another.
fn own(kept: &Kept, now: &[Slot], folder: &Path) -> Vec<Slot> {
    let any = kept.yours.iter().find(|(_, f)| !f.is_empty()).map_or("", |(_, f)| f);
    let of = |screen: &str| kept.yours.iter().find(|(s, _)| s == screen).map_or(any, |(_, f)| f);
    let path = |f: &str| if f.is_empty() { String::new() } else { show(&folder.join(f)) };
    now.iter().map(|s| Slot { screen: s.screen.clone(), path: path(of(&s.screen)) }).collect()
}
/// Once a change has settled.
fn changed(post: &Post<News>) {
    let slots = slots();
    if !slots.is_empty() {
        post(News::Now(on_desktop(&slots, &read("kept.json"))));
        tidy(&slots);
    }
}

/// Change the wallpaper.
pub fn choose(post: Post<News>, pick: Pick) {
    thread("wallpaper", move || {
        let _alone = alone();
        let done = match &pick {
            Pick::Yours => put_back(),
            Pick::Picture(id) => put_up(id, screen(), true).map(|_| ()),
        };
        if done.is_ok() {
            changed(&post);
        }
        post(News::Changed(done));
    });
}
/// Put the picture of the day up, unless that was done before.
pub fn daily(post: Post<News>, at: Place) {
    thread("wallpaper", move || {
        let _alone = alone();
        let done = put_up_todays(&at, screen());
        if done == Ok(true) {
            changed(&post);
        }
        post(News::Day(done.map(|_| ())));
    });
}
/// The one for a day. The lists of the sections begin with it; those of words and of Wallpaper Engine are the same every day.
fn turn(of: Daily, day: i64, n: usize) -> usize {
    if matches!(of, Daily::Words | Daily::Engine | Daily::All) {
        day.rem_euclid(n.max(1) as i64) as usize
    } else {
        0
    }
}
/// Whether there was something to do.
fn put_up_todays(at: &Place, screen: (u32, u32)) -> Result<bool, Trouble> {
    let mut listed = todays(at, screen)?;
    listed.pictures.retain(|p| !gallery::remote(&p.id));
    let n = listed.pictures.len();
    // More of the same may have been added to the list, which is no reason for another one today.
    let turn = turn(at.of, today(), n.min(20));
    let first = &listed.pictures.get(turn).ok_or(Trouble::Offline)?.id;
    if read_kept()?.daily == *first {
        return Ok(false);
    }
    // One that is no longer there does not keep the next one from it.
    let mut done = Err(Trouble::Offline);
    for p in listed.pictures.iter().cycle().skip(turn).take(3.min(n)) {
        done = put_up(&p.id, screen, false);
        if done != Err(Trouble::Offline) {
            break;
        }
    }
    write("kept.json", &Kept { daily: first.clone(), ..done? }).map_err(|_| Trouble::NotKept)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOLDER: &str = r"E:\App\wallpapers";
    fn slot(path: &str) -> Slot {
        Slot { screen: "A".into(), path: path.into() }
    }

    #[test]
    fn our_pictures_are_known_on_the_desktop() {
        let folder = Path::new(FOLDER);
        assert_eq!(current(&[slot(r"e:\app\WALLPAPERS\OHR.OldTown_EN-US123_1920x1080.jpg")], folder), Pick::Picture("OHR.OldTown_EN-US123".into()));
        for other in [r"D:\OHR.OldTown_EN-US123_1920x1080.jpg", r"E:\App\wallpapers\yours-1-0.jpg", ""] {
            assert_eq!(current(&[slot(other)], folder), Pick::Yours, "{other}");
        }
        assert_eq!(current(&[], folder), Pick::Yours);
    }
    #[test]
    fn copies_are_called_as_what_they_are() {
        for (path, is) in [(r"C:\a\Holiday.PNG", "png"), (r"C:\a\TranscodedWallpaper", "jpg"), (r"C:\a\odd.jp g", "jpg")] {
            assert_eq!(ending(Path::new(path)), is);
        }
    }
    #[test]
    fn what_was_kept_is_read_again() {
        let slides = Some(Slides { from: vec![r"D:\Photos".into()], how: 1, each: 60_000 });
        let k = Kept { yours: vec![("A".into(), "yours-1-0.jpg".into())], slides, daily: "OHR.X_1".into(), engine: "we-1".into(), engine_before: vec![("Monitor0".into(), "D:/a.mp4".into())] };
        assert_eq!(serde_json::from_str::<Kept>(&serde_json::to_string(&k).unwrap()).unwrap(), k);
        assert_eq!(serde_json::from_str::<Kept>("{}").unwrap(), Kept::default());
    }
    #[test]
    fn what_is_on_a_desktop_and_what_is_the_users_own_is_never_deleted() {
        let folder = Path::new(FOLDER);
        let shown = [slot(r"E:\App\wallpapers\wh-ly9qzq-jpg_1920x1080.jpg")];
        assert!(!can_go("wh-ly9qzq-jpg_1920x1080.jpg", &shown, &[], folder));
        assert!(can_go("OHR.Old_EN-US1_1920x1080.jpg", &shown, &[], folder));
        // Another desktop of Task View still shows it.
        let elsewhere = [r"e:\app\wallpapers\OHR.Old_EN-US1_1920x1080.jpg".to_string()];
        assert!(!can_go("OHR.Old_EN-US1_1920x1080.jpg", &shown, &elsewhere, folder));
        for name in ["yours-1-0.jpg", "yours-1-0.png", "kept.json", "list-calm.json", "holiday.jpg"] {
            assert!(!can_go(name, &shown, &[], folder), "{name}");
        }
        // Without its screen, a picture is one of maybe several. And no picture at all may only mean that Windows does not say.
        let unknown = Slot { screen: String::new(), path: r"D:\a.jpg".into() };
        for slots in [vec![], vec![slot("")], vec![slot(r"D:\a.jpg"), slot("")], vec![unknown]] {
            assert!(!can_go("wh-ly9qzq-jpg_1920x1080.jpg", &slots, &[], folder));
        }
    }
    #[test]
    fn an_empty_desktop_never_takes_the_place_of_a_picture() {
        let folder = Path::new(FOLDER);
        let kept = Kept { yours: vec![("A".into(), "yours-1-0.jpg".into())], ..Default::default() };
        assert!(!is_new(&slot(""), &kept, folder));
        // A plain colour is remembered as long as there is nothing else.
        assert!(is_new(&slot(""), &Kept::default(), folder));
        assert!(is_new(&slot(r"D:\new.jpg"), &kept, folder));
        for before in [r"E:\App\wallpapers\yours-1-0.jpg", r"E:\App\wallpapers\ps-7_1920x1080.jpg"] {
            assert!(!is_new(&slot(before), &kept, folder), "{before}");
        }
    }
    #[test]
    fn each_screen_gets_its_own_picture_back() {
        let kept = Kept { yours: vec![("A".into(), "yours-1-0.jpg".into()), ("B".into(), "yours-1-1.jpg".into())], daily: "d".into(), ..Default::default() };
        let next = with(&kept, "B", "yours-2-0.png".into());
        assert_eq!(next, Kept { yours: vec![("A".into(), "yours-1-0.jpg".into()), ("B".into(), "yours-2-0.png".into())], ..kept });
        // B is gone, and C has only just come.
        let on = |screen: &str| Slot { screen: screen.into(), path: "x".into() };
        let back = own(&next, &[on("A"), on("C")], Path::new(FOLDER));
        assert_eq!(back.iter().map(|s| s.screen.as_str()).collect::<Vec<_>>(), ["A", "C"]);
        assert!(back.iter().all(|s| s.path.ends_with("yours-1-0.jpg")));
    }
    #[test]
    fn a_change_is_done_when_windows_shows_it() {
        // It goes on saying the old one for a while.
        let asked = std::cell::Cell::new(0);
        let slow = || {
            asked.set(asked.get() + 1);
            vec![slot(if asked.get() < 4 { r"D:\old.jpg" } else { r"D:\NEW.jpg" })]
        };
        let new = Path::new(r"D:\new.jpg");
        assert!(settled(|s| all_show(s, new), slow, Duration::from_secs(5)));
        assert_eq!(asked.get(), 4);
        assert!(!settled(|s| all_show(s, new), || vec![slot("")], Duration::from_millis(60)));
        assert!(!all_show(&[], new));
    }

    #[test]
    fn what_is_the_same_every_day_takes_turns() {
        let days: Vec<usize> = (0..5).map(|d| turn(Daily::Words, 20_000 + d, 5)).collect();
        assert!((0..5).all(|i| days.contains(&i)));
        assert_eq!((turn(Daily::Nature, 20_003, 5), turn(Daily::Words, 3, 0)), (0, 0));
    }
    #[test]
    fn wallpaper_engine_lies_above_the_desktop() {
        let kept = Kept { engine: "we-1".into(), ..Default::default() };
        assert_eq!(on_desktop(&[slot(r"D:\a.jpg")], &kept), Pick::Picture("we-1".into()));
        assert_eq!(on_desktop(&[slot(r"D:\a.jpg")], &Kept::default()), Pick::Yours);
    }
    /// By hand, as below: what a search finds.
    #[test]
    #[ignore]
    fn searches_find_something() {
        smooth_core::i18n::set_language("fr");
        std::thread::scope(|s| {
            for w in ["montagne", "chat", "naruto", "voiture rouge", "nebuleuse", "elden ring", "qzxqzx"] {
                s.spawn(move || {
                    let t = Instant::now();
                    let (got, more) = sources::find(&words::plain(w), 1, screen()).unwrap();
                    let mut banks = std::collections::BTreeMap::new();
                    got.iter().for_each(|p| *banks.entry(sources::bank(&p.id)).or_insert(0) += 1);
                    println!("{w}: {} in {:?}, more: {more}, {banks:?}", got.len(), t.elapsed());
                });
            }
        });
    }

    /// By hand: `cargo test -p smooth-extras every_section_has_pictures -- --ignored --nocapture`. It asks the services and leaves
    /// the desktop as it is.
    #[test]
    #[ignore]
    fn every_section_has_pictures() {
        let (day, screen) = (today(), screen());
        std::thread::scope(|s| {
            for of in sources::ALL.into_iter().filter(|o| *o != Daily::Engine) {
                s.spawn(move || {
                    let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
                    let name = sources::name(of);
                    let got = sources::fetch(of, day, screen).unwrap();
                    let tomorrow = sources::fetch(of, day + 1, screen).unwrap();
                    assert!(got.len() >= 8, "{name}: {}", got.len());
                    fetched(&got[0].id, screen, true).unwrap();
                    let b = fetched(&got[0].id, screen, false).unwrap();
                    let at = std::env::temp_dir().join(format!("smooth-{name}-{}.jpg", std::process::id()));
                    cut(&b, screen, &at).unwrap();
                    let done = std::fs::read(&at).unwrap();
                    let _ = std::fs::remove_file(&at);
                    let p = smooth_platform::image::decode(&done, 10_000).unwrap();
                    assert_eq!((p.w, p.h), screen);
                    println!("{name}: {} pictures, {} KB became {}, another one tomorrow: {}, {:?}", got.len(), b.len() / 1024, done.len() / 1024, tomorrow[0] != got[0], got[0]);
                });
            }
        });
    }
}
