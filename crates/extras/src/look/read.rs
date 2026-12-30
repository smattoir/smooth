//! What there is to see of a file. Slow, so not for the thread of the interface.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`; archives, documents without their program, films and
//! old texts are new.
use super::handler::handler_for;
use super::pages::{self, Trouble};
use super::{pack, picture};
use smooth_platform::image::Pixels;
use std::fs::{File, Metadata};
use std::io::Read;
use std::ops::Range;
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use std::sync::Arc;
use windows::core::*;
use windows::Win32::Globalization::{MultiByteToWideChar, CP_ACP};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::Common::*;
use windows::Win32::UI::Shell::*;

/// The longer side of a picture, in pixels. No screen shows more of it here.
const SIDE: u32 = 2048;
/// The beginning of a text is enough for a look.
const TEXT: u64 = 256 << 10;
/// So many things in a folder are counted, and so many are listed.
const COUNTED: usize = 10_000;
const LISTED: usize = 1000;

/// One thing in a folder or in an archive.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub name: String,
    pub folder: bool,
    pub size: u64,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    /// The picture is in `Seen::still`; this is how large it really is.
    Picture(u32, u32),
    /// `true` if there is more in the file.
    Text(String, bool),
    /// The pages of a PDF, in points of 1/96 inch.
    Pages(Vec<(f32, f32)>),
    /// It opens only with a password.
    Locked,
    /// How many pixels it is wide and high, and how many seconds long, where the file says so.
    Film { sound: bool, size: (u32, u32), length: f64 },
    /// What is in it, folders first, and how many there are. Only what is in a real folder can be looked at itself.
    List { items: Vec<Item>, count: usize, real: bool },
    /// Another program shows it, see `handler`.
    Theirs(GUID),
    /// Nothing but what Explorer shows of it.
    Nothing,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub path: String,
    pub name: String,
    /// As Explorer names it, in the language of Windows.
    pub kind: String,
    pub size: u64,
    /// When it was changed last, in seconds since 1970.
    pub changed: i64,
    pub folder: bool,
    /// It is only in the cloud, and to read it would bring it here.
    pub away: bool,
    pub body: Body,
    /// What it says of itself in two lines: the song and who plays it, the program and its version.
    pub about: (String, String),
    /// The picture itself, or what Explorer shows of the file, and whether that is only its icon.
    pub still: Option<(Arc<Pixels>, bool)>,
}

fn ending(path: &str) -> String {
    Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}
/// What Windows takes a kind of file for.
fn perceived(ending: &str) -> PERCEIVED {
    let (mut kind, mut how) = (PERCEIVED_TYPE_UNSPECIFIED, 0);
    let _ = unsafe { AssocGetPerceivedType(&HSTRING::from(format!(".{ending}")), &mut kind, &mut how, None) };
    kind
}
fn kind_of(path: &str, attributes: u32) -> String {
    let mut i = SHFILEINFOW::default();
    // Without a look at the file.
    unsafe { SHGetFileInfoW(&HSTRING::from(path), FILE_FLAGS_AND_ATTRIBUTES(attributes & 0x10 | 0x80), Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES) };
    smooth_platform::util::text(&i.szTypeName)
}

/// `bytes` as text, or `None` if they are none. `cut`: there is more in the file.
fn as_text(bytes: &[u8], cut: bool) -> Option<String> {
    let units = |b: &[u8], read: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|c| read(*c)).collect::<Vec<_>>());
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        return Some(units(rest, u16::from_le_bytes));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xfe, 0xff]) {
        return Some(units(rest, u16::from_be_bytes));
    }
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    if bytes.contains(&0) {
        return None;
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => Some(s.into()),
        // Cut within a letter, at the very end.
        Err(e) if cut && e.error_len().is_none() => std::str::from_utf8(&bytes[..e.valid_up_to()]).ok().map(String::from),
        // From before everybody wrote UTF-8. What is no text has signs in it that no text has.
        Err(_) if bytes.iter().all(|b| *b >= 32 || matches!(b, b'\t' | b'\n' | b'\r' | 12 | 27)) => {
            let mut out = vec![0u16; bytes.len()];
            let n = unsafe { MultiByteToWideChar(CP_ACP, Default::default(), bytes, Some(&mut out)) };
            (n > 0).then(|| String::from_utf16_lossy(&out[..n as usize]))
        }
        Err(_) => None,
    }
}
fn text(path: &str, len: u64) -> Option<Body> {
    let mut b = vec![];
    let mut f = File::open(path).ok()?;
    // A film is not read as far as that only to find that it is no text.
    f.by_ref().take(4096).read_to_end(&mut b).ok()?;
    if b.contains(&0) && !b.starts_with(&[0xff, 0xfe]) && !b.starts_with(&[0xfe, 0xff]) {
        return None;
    }
    f.take(TEXT - 4096).read_to_end(&mut b).ok()?;
    let t = as_text(&b, len > TEXT)?;
    // Signs without a width would only be in the way.
    let t = t.replace("\r\n", "\n").replace('\r', "\n").replace(|c: char| c.is_control() && !matches!(c, '\n' | '\t'), "");
    (!t.trim().is_empty()).then_some(Body::Text(t, len > TEXT))
}

/// How wide a letter is where all are as wide: those of Chinese and Japanese take two places, and marks above others none.
pub fn wide(c: char) -> usize {
    match c as u32 {
        0x300..=0x36f | 0x200b..=0x200f | 0xfe00..=0xfe0f | 0x20d0..=0x20ff => 0,
        0x1100..=0x115f | 0x2e80..=0x303e | 0x3041..=0xa4cf | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xfe30..=0xfe6f | 0xff00..=0xff60 | 0xffe0..=0xffe6 | 0x1f300..=0x1faff | 0x20000..=0x3fffd => 2,
        _ => 1,
    }
}
/// What is on each line if there is room for so many letters, broken between words where that can be.
pub fn lines(text: &str, room: usize) -> Vec<Range<usize>> {
    let (mut out, room) = (vec![], room.max(8));
    let mut from = 0;
    for line in text.split('\n') {
        let end = from + line.len();
        // Where this one begins, how much is on it, and the last place it could end at.
        let (mut begin, mut used, mut gap) = (from, 0, None);
        for (i, c) in line.char_indices() {
            let at = from + i;
            let w = if c == '\t' { TAB - used % TAB } else { wide(c) };
            if used + w > room && at > begin {
                let stop = gap.filter(|g| *g > begin).unwrap_or(at);
                out.push(begin..stop);
                used = text[stop..at].chars().map(wide).sum();
                (begin, gap) = (stop, None);
            }
            used += w;
            if matches!(c, ' ' | '\t' | ',' | ';' | '-' | '/') {
                gap = Some(at + c.len_utf8());
            }
        }
        out.push(begin..end);
        from = end + 1;
    }
    out
}
/// So many letters from one tab to the next.
pub const TAB: usize = 4;

/// Only in the cloud.
fn is_away(attributes: u32) -> bool {
    attributes & (FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_OFFLINE).0 != 0
}
/// What Explorer does not show unless it is told to is not listed either.
fn hidden(attributes: u32) -> bool {
    attributes & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM).0 != 0
}
/// Folders first, and then by name the way Explorer has it: 2 before 10.
fn sort(items: &mut [Item]) {
    items.sort_by(|a, b| b.folder.cmp(&a.folder).then_with(|| unsafe { StrCmpLogicalW(&HSTRING::from(&a.name), &HSTRING::from(&b.name)) }.cmp(&0)));
}
fn list(mut items: Vec<Item>, count: usize, real: bool) -> Body {
    sort(&mut items);
    items.truncate(LISTED);
    Body::List { items, count, real }
}
fn folder(path: &str) -> Body {
    // All of this comes with the list, so nothing in there is opened.
    let one = |e: std::fs::DirEntry| {
        let m = e.metadata().ok()?;
        (!hidden(m.file_attributes())).then(|| Item { name: e.file_name().to_string_lossy().into_owned(), folder: m.is_dir(), size: m.len() })
    };
    let items: Vec<Item> = std::fs::read_dir(path).into_iter().flatten().flatten().filter_map(one).take(COUNTED).collect();
    let n = items.len();
    list(items, n, true)
}
/// What is in a ZIP file: what is at the top, and of a single folder there what is in it.
fn archive(path: &str) -> Option<Body> {
    let mut f = File::open(path).ok()?;
    let mut head = [0; 4];
    f.read_exact(&mut head).ok()?;
    // An empty one has only its end.
    if !matches!(&head, b"PK\x03\x04" | b"PK\x05\x06") {
        return None;
    }
    let all = pack::entries(&mut f)?;
    let count = all.iter().filter(|e| !e.folder()).count();
    let items = all.iter().filter(|e| !e.folder()).map(|e| Item { name: e.name.clone(), folder: false, size: e.size }).collect();
    Some(list(items, count, false))
}
/// Of any other file that Explorer opens like a folder.
fn by_explorer(path: &str) -> Option<Body> {
    use windows::Win32::System::SystemServices::{SFGAO_FOLDER, SFGAO_STREAM};
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        if !item.GetAttributes(SFGAO_FOLDER | SFGAO_STREAM).is_ok_and(|a| a.contains(SFGAO_FOLDER)) {
            return None;
        }
        let all: IEnumShellItems = item.BindToHandler(None, &BHID_EnumItems).ok()?;
        let mut items = vec![];
        while items.len() < LISTED {
            let (mut one, mut n) = ([None], 0);
            if all.Next(&mut one, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let Some(i) = one[0].take() else { break };
            let Ok(name) = i.GetDisplayName(SIGDN_NORMALDISPLAY) else { continue };
            let text = name.to_string().unwrap_or_default();
            CoTaskMemFree(Some(name.0 as _));
            items.push(Item { name: text, folder: i.GetAttributes(SFGAO_FOLDER).is_ok_and(|a| a.contains(SFGAO_FOLDER)), size: 0 });
        }
        let n = items.len();
        (n > 0).then(|| list(items, n, false))
    }
}

/// What Explorer knows of a film or a song without playing it.
fn heard(path: &str, sound: bool) -> (Body, (String, String)) {
    use windows::Win32::Storage::EnhancedStorage::*;
    let mut size = (0, 0);
    let (mut length, mut about) = (0.0, Default::default());
    unsafe {
        if let Ok(i) = SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(path), None) {
            let number = |k| i.GetUInt32(k).unwrap_or(0);
            size = (number(&PKEY_Video_FrameWidth), number(&PKEY_Video_FrameHeight));
            // One from a phone that was held upright.
            if matches!(number(&PKEY_Video_Orientation), 90 | 270) {
                size = (size.1, size.0);
            }
            length = i.GetUInt64(&PKEY_Media_Duration).unwrap_or(0) as f64 / 1e7;
            let words = |k| {
                let Ok(t) = i.GetString(k) else { return String::new() };
                let s = t.to_string().unwrap_or_default();
                CoTaskMemFree(Some(t.0 as _));
                s.trim().to_string()
            };
            about = (words(&PKEY_Title), words(&PKEY_Music_Artist));
        }
    }
    (Body::Film { sound, size, length }, about)
}
/// What a program says of itself.
fn says(path: &str) -> (String, String) {
    let get = |what| smooth_platform::wins::says(path, what).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let more: Vec<String> = ["ProductVersion", "CompanyName"].into_iter().filter_map(get).collect();
    (get("FileDescription").or_else(|| get("ProductName")).unwrap_or_default(), more.join(" · "))
}

/// Where a shortcut leads, if there is something.
fn behind(path: &str) -> Option<String> {
    use windows::Win32::System::Com::*;
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(path), STGM_READ).ok()?;
        let mut b = [0u16; 1024];
        l.GetPath(&mut b, std::ptr::null_mut(), 0).ok()?;
        Some(smooth_platform::util::text(&b)).filter(|p| Path::new(p).exists())
    }
}

const PICTURES: [&str; 22] = ["png", "jpg", "jpeg", "jpe", "jfif", "bmp", "dib", "gif", "ico", "tif", "tiff", "webp", "heic", "heif", "avif", "jxl", "jxr", "dng", "cr2", "cr3", "nef", "arw"];
/// What Word and the like write. Without them only its words can be shown.
const DOCUMENTS: [&str; 24] =
    ["docx", "docm", "dotx", "dotm", "doc", "dot", "rtf", "xlsx", "xlsm", "xltx", "xls", "xlt", "xlsb", "pptx", "pptm", "ppsx", "potx", "ppt", "pps", "odt", "ott", "ods", "ots", "odp"];

/// `theirs`: other programs may show it.
fn body(path: &str, m: &Metadata, theirs: bool) -> (Body, (String, String), Option<(Pixels, bool)>) {
    let e = ending(path);
    let handler = |e: &str| theirs.then(|| handler_for(e)).flatten().map(Body::Theirs);
    let kind = perceived(&e);
    if PICTURES.contains(&e.as_str()) || kind == PERCEIVED_TYPE_IMAGE && e != "svg" {
        if let Some((p, (w, h))) = picture::load(path, SIDE) {
            return (Body::Picture(w, h), Default::default(), Some((p, false)));
        }
    }
    let found = match e.as_str() {
        "pdf" => match pages::sizes(path) {
            Ok(s) => Some(Body::Pages(s)),
            Err(Trouble::Locked) => Some(Body::Locked),
            Err(Trouble::Broken) => None,
        },
        d if DOCUMENTS.contains(&d) => handler(d).or_else(|| File::open(path).ok().and_then(|mut f| pack::words(&mut f, d)).map(|t| Body::Text(t, false))),
        _ => None,
    };
    let sound = kind == PERCEIVED_TYPE_AUDIO;
    let mut about = Default::default();
    let other = || {
        let film = || (sound || kind == PERCEIVED_TYPE_VIDEO).then_some(Body::Film { sound, size: (0, 0), length: 0.0 });
        // A program is a kind of archive to some, and an archive has a preview handler here and there.
        text(path, m.len()).or_else(film).or_else(|| archive(path)).or_else(|| handler(&e)).or_else(|| by_explorer(path)).unwrap_or(Body::Nothing)
    };
    let mut found = found.unwrap_or_else(other);
    match found {
        Body::Film { sound, .. } => (found, about) = heard(path, sound),
        Body::Nothing if matches!(e.as_str(), "exe" | "dll" | "msi" | "scr") => about = says(path),
        _ => {}
    }
    // Behind a text or a list nobody sees it.
    let seen = matches!(found, Body::Film { .. } | Body::Theirs(_) | Body::Nothing | Body::Locked);
    let still = seen.then(|| picture::still(path, true)).flatten();
    (found, about, still)
}

/// All there is to see of `path`. `theirs`: other programs may show it, or it is to be done without them.
pub fn look_at(path: &str, theirs: bool) -> Seen {
    let name = Path::new(path).file_name().map_or_else(|| path.into(), |n| n.to_string_lossy().into_owned());
    let mut s = Seen { path: path.into(), name, kind: String::new(), size: 0, changed: 0, folder: false, away: false, body: Body::Nothing, about: Default::default(), still: None };
    // A shortcut shows what it leads to, under its own name.
    let to = (ending(path) == "lnk").then(|| behind(path)).flatten();
    if let Some(stem) = to.as_ref().and_then(|_| s.name.rfind('.')) {
        s.name.truncate(stem);
    }
    let real = to.as_deref().unwrap_or(path);
    let Ok(m) = std::fs::metadata(real) else {
        s.still = picture::still(path, false).map(|p| (Arc::new(p.0), p.1));
        return s;
    };
    (s.kind, s.size, s.folder) = (kind_of(real, m.file_attributes()), m.len(), m.is_dir());
    s.changed = m.last_write_time() as i64 / 10_000_000 - 11_644_473_600;
    let still;
    (s.body, still) = if m.is_dir() {
        (folder(real), None)
    } else if is_away(m.file_attributes()) {
        s.away = true;
        // To ask for a picture of what is in it could bring it here.
        (Body::Nothing, picture::still(path, false))
    } else {
        let (body, about, still) = body(real, &m, theirs);
        s.about = about;
        (body, still)
    };
    s.still = still.map(|p| (Arc::new(p.0), p.1));
    if let (Some(to), true) = (to, matches!(s.body, Body::List { real: true, .. } | Body::Pages(_) | Body::Film { .. } | Body::Theirs(_))) {
        // What is in it is found there.
        s.path = to;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_told_from_everything_else() {
        assert_eq!(as_text("héllo".as_bytes(), false).as_deref(), Some("héllo"));
        assert_eq!(as_text(b"\xef\xbb\xbfhi", false).as_deref(), Some("hi"));
        assert_eq!(as_text(b"\xff\xfeh\0i\0", false).as_deref(), Some("hi"));
        assert_eq!(as_text(b"\xfe\xff\0h\0i", false).as_deref(), Some("hi"));
        assert_eq!(as_text(b"PK\x03\x04\0\0", false), None);
        assert_eq!(as_text(b"\x89PNG\x1a\x05", false), None);
        assert_eq!(as_text("abcé".as_bytes().split_last().unwrap().1, true).as_deref(), Some("abc"), "cut within a letter");
        // An old file of a country that has such letters.
        assert_eq!(as_text(b"caf\xe9 cr\xe8me\r\n", false).map(|t| t.chars().count()), Some(12));
    }
    #[test]
    fn lines_break_between_words() {
        let say = |t: &'static str, n| lines(t, n).into_iter().map(|r| &t[r]).collect::<Vec<_>>();
        assert_eq!(say("one two three four", 9), ["one two ", "three ", "four"]);
        assert_eq!(say("a\n\nb", 10), ["a", "", "b"]);
        assert_eq!(say("abcdefghijklmnop", 10), ["abcdefghij", "klmnop"], "a word that is too long");
        assert_eq!(say("日本語日本語日本語", 10), ["日本語日本", "語日本語"]);
        assert_eq!(say("a\tb\tc", 8), ["a\tb\t", "c"]);
        assert_eq!(say("", 10), [""]);
        // Nothing is lost, whatever the room.
        let t = "fn main() {\n    println!(\"héllo, 世界\"); // comment-with-dashes/and/slashes\n}\n";
        for n in 1..60 {
            let all: String = lines(t, n).into_iter().map(|r| &t[r]).collect();
            assert_eq!(all, t.replace('\n', ""), "{n}");
        }
    }
    #[test]
    fn a_folder_lists_its_folders_first() {
        let item = |n: &str, folder| Item { name: n.into(), folder, size: 0 };
        let mut v = [item("b 10.txt", false), item("Zeta", true), item("b 2.txt", false), item("alpha", true), item("A.txt", false)];
        sort(&mut v);
        assert_eq!(v.map(|i| i.name), ["alpha", "Zeta", "A.txt", "b 2.txt", "b 10.txt"]);
        assert!(hidden(FILE_ATTRIBUTE_HIDDEN.0 | 0x20) && !hidden(0x20));
        assert!(is_away(FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0 | 0x20) && !is_away(0x20));
    }
    #[test]
    fn each_kind_of_file_shows_what_is_in_it() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        let dir = std::env::temp_dir().join(format!("smooth-read-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let put = |name: &str, data: &[u8]| {
            let p = dir.join(name);
            std::fs::write(&p, data).unwrap();
            look_at(&p.to_string_lossy(), true)
        };
        let note = put("note.txt", b"one\r\ntwo");
        assert_eq!((note.name.as_str(), note.size, note.folder, note.away, &note.body), ("note.txt", 8, false, false, &Body::Text("one\ntwo".into(), false)));
        assert!(note.changed > 1_700_000_000 && note.still.is_none());
        let pdf = put("some.pdf", &crate::look::pages::tests::pdf(2));
        assert_eq!(pdf.body, Body::Pages(vec![(400.0, 200.0); 2]));
        pages::forget();
        let zip = put("some.zip", &pack::tests::zip(&[("b.txt", b"hello"), ("a/", b""), ("a/c.txt", b"hello hello")]));
        let Body::List { items, count: 2, real: false } = &zip.body else { panic!("{:?}", zip.body) };
        assert_eq!(items.iter().map(|i| (i.name.as_str(), i.size)).collect::<Vec<_>>(), [("a/c.txt", 11), ("b.txt", 5)]);
        // Without the size or the length nothing is made up.
        let film = put("some.mp4", &[0, 0, 0, 1, 255]);
        assert_eq!((film.body, film.about), (Body::Film { sound: false, size: (0, 0), length: 0.0 }, Default::default()));
        let odd = put("odd.smooth-odd", &[0, 1, 2, 3, 200, 0]);
        assert_eq!(odd.body, Body::Nothing);
        assert!(odd.still.is_some_and(|s| s.1), "its icon");
        let all = look_at(&dir.to_string_lossy(), true);
        let Body::List { items, count: 6, real: true } = &all.body else { panic!("{:?}", all.body) };
        assert!(all.folder && items[0].name == "sub" && items[0].folder);
        assert_eq!(look_at(&dir.join("sub").to_string_lossy(), true).body, Body::List { items: vec![], count: 0, real: true });
        assert_eq!(look_at(&dir.join("gone.txt").to_string_lossy(), true).body, Body::Nothing);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
