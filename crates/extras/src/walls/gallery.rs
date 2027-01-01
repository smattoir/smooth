//! Preferences, Windows key storage and the two optional Prisme banks.
use super::*;
use prisme_gallery::Bank;
use std::collections::HashMap;
use std::sync::LazyLock;
use windows::core::{HSTRING, PWSTR};
use windows::Win32::Security::Credentials::*;
pub const NAMES: [&str; 7] = ["Wallhaven", "NASA", "Bing", "Cleveland", "Wallpaper Engine", "Steam Workshop", "Coverr"];
#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub mask: u8,
    pub revision: u64,
}
impl Default for Settings {
    fn default() -> Self {
        Self { mask: 31, revision: 0 }
    }
}
static SETTINGS: LazyLock<Mutex<Settings>> = LazyLock::new(|| Mutex::new(read("banks.json")));
pub fn settings() -> Settings {
    *SETTINGS.lock().unwrap()
}
pub fn enabled(n: usize) -> bool {
    settings().mask & (1 << n) != 0
}
pub fn set(n: usize, on: bool) -> bool {
    let mut guard = SETTINGS.lock().unwrap();
    let mut next = *guard;
    if on {
        next.mask |= 1 << n
    } else {
        next.mask &= !(1 << n)
    }
    next.revision = next.revision.wrapping_add(1);
    if write("banks.json", &next).is_err() {
        return false;
    }
    *guard = next;
    true
}
pub fn bank(n: usize) -> Bank {
    if n == 5 {
        Bank::Steam
    } else {
        Bank::Coverr
    }
}
fn target(n: usize) -> HSTRING {
    HSTRING::from(format!("Smooth Opaline/{}", NAMES[n]))
}
fn key(n: usize) -> Option<String> {
    unsafe {
        let mut ptr = std::ptr::null_mut();
        CredReadW(&target(n), CRED_TYPE_GENERIC, None, &mut ptr).ok()?;
        let c = &*ptr;
        let result = if c.CredentialBlob.is_null() { None } else { String::from_utf8(std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()).ok() };
        CredFree(ptr.cast());
        result
    }
}
pub fn has_key(n: usize) -> bool {
    key(n).is_some()
}
pub fn forget(n: usize) -> bool {
    unsafe { CredDeleteW(&target(n), CRED_TYPE_GENERIC, None).is_ok() }
}
pub fn store(n: usize, value: &str) -> bool {
    let value = value.trim();
    if !(12..=256).contains(&value.len()) || !value.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) || n == 5 && (value.len() != 32 || !value.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return false;
    }
    let mut name = target(n).to_vec();
    name.push(0);
    let mut bytes = value.as_bytes().to_vec();
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(name.as_mut_ptr()),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        CredentialBlob: bytes.as_mut_ptr(),
        CredentialBlobSize: bytes.len() as u32,
        ..Default::default()
    };
    unsafe { CredWriteW(&cred, 0).is_ok() }
}
pub fn stars() -> Vec<Picture> {
    read::<Vec<Picture>>("favorites.json").into_iter().filter(|p| sources::plain(&p.id)).collect()
}
pub fn save(v: &[Picture]) -> bool {
    write("favorites.json", &v).is_ok()
}
pub fn remote(id: &str) -> bool {
    id.starts_with("sw-") || id.starts_with("cv-")
}
pub fn workshop(id: &str) -> Option<String> {
    let id = id.strip_prefix("sw-")?;
    Bank::Steam.valid(id).then(|| Bank::Steam.page(id))
}
static VIDEOS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
fn search(n: usize, q: &str, page: i64) -> Option<Vec<Picture>> {
    if !enabled(n) {
        return Some(vec![]);
    }
    let b = bank(n);
    let answer = web::authenticated(&b.query(q, page), &format!("{}: {}", b.header(), key(n)?)).ok()?;
    let items = b.parse(&serde_json::from_slice(&answer).ok()?)?;
    let prefix = if n == 5 { "sw-" } else { "cv-" };
    Some(
        items
            .into_iter()
            .map(|i| {
                let id = format!("{prefix}{}", i.id);
                if n == 6 {
                    VIDEOS.lock().unwrap().insert(id.clone(), i.file);
                }
                Picture { id, title: i.title, page: b.page(&i.id), size: i.size, thumb: i.thumb, query: q.into(), rank: page, ..Default::default() }
            })
            .collect(),
    )
}
pub fn extra(at: &Place, page: i64, post: &Post<News>) -> Vec<Vec<Picture>> {
    if !matches!(at.of, Daily::All | Daily::Words) || !words::decent(&at.words) && at.of == Daily::Words {
        return vec![];
    }
    let q = words::english(&at.words);
    std::thread::scope(|s| {
        let q = &q;
        let jobs = [5, 6].map(|n| s.spawn(move || search(n, q, page)));
        jobs.into_iter()
            .enumerate()
            .map(|(i, j)| {
                j.join().ok().flatten().unwrap_or_else(|| {
                    post(News::FailedBank(i + 5));
                    vec![]
                })
            })
            .collect()
    })
}
pub fn thumbnail(p: &Picture) -> Result<Vec<u8>, Trouble> {
    if !remote(&p.id) {
        return fetched(&p.id, (0, 0), true);
    }
    let b = bank(if p.id.starts_with("sw-") { 5 } else { 6 });
    if !b.media(&p.thumb) {
        return Err(Trouble::Offline);
    }
    web::fetch(&p.thumb, LARGE / 10, |_| {}).map_err(|_| Trouble::Offline)
}
pub fn movie(id: &str) -> Result<PathBuf, Trouble> {
    if !sources::plain(id) || !enabled(6) {
        return Err(Trouble::Offline);
    }
    let path = dir().join(format!("{id}.mp4"));
    if path.is_file() {
        return Ok(path);
    }
    let download = || {
        let url = VIDEOS.lock().unwrap().get(id)?.clone();
        if !Bank::Coverr.media(&url) {
            return None;
        }
        web::fetch(&url, 150 << 20, |_| {}).ok().filter(|b| b.get(4..8) == Some(b"ftyp"))
    };
    let bytes = download()
        .or_else(|| {
            let p = stars().into_iter().find(|p| p.id == id)?;
            search(6, &p.query, p.rank.clamp(1, PAGES))?;
            download()
        })
        .ok_or(Trouble::Offline)?;
    write_whole(&path, &bytes).map_err(|_| Trouble::NotSaved)?;
    Ok(path)
}
pub fn favorites(post: Post<News>, items: Vec<Picture>) {
    thread("favorites", move || {
        let local = if items.iter().any(|p| p.id.starts_with("we-")) { Engine::find().map(|e| e.all()).unwrap_or_default() } else { vec![] };
        for p in items {
            let file = if p.id.starts_with("we-") {
                let Some((_, f)) = local.iter().find(|(i, _)| i.id == p.id) else { continue };
                f.clone()
            } else {
                small_file(&p.id)
            };
            if file.exists() {
                small(&post, &p, &file)
            }
        }
    });
}
pub(super) fn small(post: &Post<News>, p: &Picture, file: &Path) {
    let path = show(file);
    post(News::Small(Pick::Picture(p.id.clone()), path.clone()));
    if let Ok(px) = smooth_platform::image::load(&path, 32) {
        let mut rgb = [0u64; 3];
        for pixel in px.bgra.as_chunks::<4>().0 {
            for i in 0..3 {
                rgb[i] += pixel[2 - i] as u64
            }
        }
        let [r, g, b] = rgb;
        let tone = if r.max(g).max(b) - r.min(g).min(b) < r.max(g).max(b) / 8 {
            4
        } else if r >= b && r >= g {
            1
        } else if g >= b {
            2
        } else {
            3
        };
        post(News::Metadata(p.id.clone(), [px.w, px.h], tone));
    }
}
