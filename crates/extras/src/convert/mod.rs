//! Files into other formats. The new ones come next to the originals, which stay as they are.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
mod archive;
pub use archive::compress;
mod choose;
mod documents;
mod libre;
mod media;
pub mod menu;
pub(crate) mod office;
mod pages;
mod pdf;
mod place;
pub use place::rename as rename_without_replace;

pub use choose::choose;
pub use documents::{engine, Engine};
pub use libre::SITE;

use crate::encode::{encode, Format};
use crate::lang::xt;
use crate::look::picture;
use documents::WorkDir;
use place::{place, Unfinished};
use smooth_platform::util::thread;
use smooth_platform::Post;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Picture,
    Sound,
    Video,
    Document,
    Pdf,
    Sheet,
    Slides,
}
/// What Windows can read of each, some of it with an extension from its store.
const ENDINGS: [(Kind, &[&str]); 7] = [
    (Kind::Picture, &["png", "jpg", "jpeg", "jfif", "bmp", "gif", "ico", "tif", "tiff", "webp", "heic", "heif", "avif", "jxr", "jxl"]),
    (Kind::Sound, &["mp3", "m4a", "wav", "flac", "wma", "aac", "ogg", "opus", "amr"]),
    (Kind::Video, &["mp4", "mov", "mkv", "avi", "wmv", "webm", "m4v", "3gp", "mts", "mpg"]),
    (Kind::Document, &["docx", "doc", "docm", "dotx", "rtf", "odt", "txt"]),
    (Kind::Pdf, &["pdf"]),
    (Kind::Sheet, &["xlsx", "xls", "xlsm", "xlsb", "ods", "csv"]),
    (Kind::Slides, &["pptx", "ppt", "pptm", "ppsx", "pps", "odp"]),
];
/// Whatever can be converted, as it is asked for when files are chosen.
pub fn pattern() -> String {
    ENDINGS.iter().flat_map(|k| k.1).map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";")
}

/// What a file can be made into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    Png,
    Jpg,
    Pdf,
    Bmp,
    Tiff,
    Mp4,
    /// A smaller film, 720 lines high.
    Mp4Small,
    Mp3,
    M4a,
    Wav,
    Flac,
    Docx,
    Rtf,
    Txt,
    Xlsx,
    /// A file for each sheet.
    Csv,
    Pptx,
}
impl To {
    pub fn name(self) -> &'static str {
        match self {
            To::Png => "PNG",
            To::Jpg => "JPG",
            To::Pdf => "PDF",
            To::Bmp => "BMP",
            To::Tiff => "TIFF",
            To::Mp4 => "MP4",
            To::Mp4Small => "MP4 720p",
            To::Mp3 => "MP3",
            To::M4a => "M4A",
            To::Wav => "WAV",
            To::Flac => "FLAC",
            To::Docx => "Word",
            To::Rtf => "RTF",
            To::Txt => xt("Text"),
            To::Xlsx => "Excel",
            To::Csv => "CSV",
            To::Pptx => "PowerPoint",
        }
    }
    fn ending(self) -> &'static str {
        match self {
            To::Png => "png",
            To::Jpg => "jpg",
            To::Pdf => "pdf",
            To::Bmp => "bmp",
            To::Tiff => "tiff",
            To::Mp4 | To::Mp4Small => "mp4",
            To::Mp3 => "mp3",
            To::M4a => "m4a",
            To::Wav => "wav",
            To::Flac => "flac",
            To::Docx => "docx",
            To::Rtf => "rtf",
            To::Txt => "txt",
            To::Xlsx => "xlsx",
            To::Csv => "csv",
            To::Pptx => "pptx",
        }
    }
}

fn ending_of(path: &str) -> String {
    Path::new(path).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}
pub fn kind_of(path: &str) -> Option<Kind> {
    let e = ending_of(path);
    ENDINGS.iter().find(|k| k.1.contains(&e.as_str())).map(|k| k.0)
}
/// What is converted together: the files that are of the same kind as the first one that can be.
pub fn together(files: &[String]) -> Option<(Kind, Vec<String>)> {
    let kind = files.iter().find_map(|f| kind_of(f))?;
    Some((kind, files.iter().filter(|f| kind_of(f) == Some(kind)).cloned().collect()))
}
/// Whether a file of that kind has pages or tables that only an office can read.
pub fn needs_office(kind: Kind) -> bool {
    matches!(kind, Kind::Document | Kind::Sheet | Kind::Slides)
}
/// What there is to choose from with what is on this computer. Not what they are already.
pub fn offers(kind: Kind, files: &[String], engine: Option<Engine>) -> Vec<To> {
    let all: &[To] = match kind {
        Kind::Picture => &[To::Png, To::Jpg, To::Pdf, To::Tiff, To::Bmp],
        Kind::Sound => &[To::Mp3, To::M4a, To::Wav, To::Flac],
        Kind::Video => &[To::Mp4, To::Mp4Small, To::Mp3, To::Wav],
        // LibreOffice takes the text of a PDF for drawings.
        Kind::Pdf if engine == Some(Engine::Libre) => &[To::Docx, To::Jpg, To::Png],
        Kind::Pdf if engine.is_some() => &[To::Docx, To::Txt, To::Jpg, To::Png],
        Kind::Pdf => &[To::Jpg, To::Png],
        _ if engine.is_none() => &[],
        Kind::Document => &[To::Pdf, To::Docx, To::Txt, To::Rtf, To::Jpg, To::Png],
        Kind::Sheet => &[To::Pdf, To::Xlsx, To::Csv],
        Kind::Slides => &[To::Pdf, To::Pptx, To::Jpg, To::Png],
    };
    let same = |to: To, file: &str| match ending_of(file).as_str() {
        "jpeg" | "jfif" => to == To::Jpg,
        "tif" => to == To::Tiff,
        e => to != To::Mp4Small && e == to.ending(),
    };
    all.iter().copied().filter(|to| !files.iter().all(|f| same(*to, f))).collect()
}

/// Why there is no new file. Without a reason it was stopped.
type Why = Option<&'static str>;
fn no_room<E>(_: E) -> Why {
    Some(xt("That folder cannot be written to"))
}

/// The bytes of a new file made of pictures, or why there are none and because of which picture.
fn pictures(files: &[String], to: To, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Result<Vec<u8>, (Why, usize)> {
    let f = picture::factory().map_err(|_| (Some(xt("Windows cannot read that picture")), 0))?;
    let format = match to {
        To::Jpg | To::Pdf => Format::Jpeg,
        To::Bmp => Format::Bmp,
        To::Tiff => Format::Tiff,
        _ => Format::Png,
    };
    let mut pages = vec![];
    for (i, file) in files.iter().enumerate() {
        if stop.load(Relaxed) {
            return Err((None, i));
        }
        let p = picture::open(&f, file).and_then(|p| picture::pixels(&f, &p, u32::MAX)).map_err(|_| (Some(xt("Windows cannot read that picture")), i))?;
        let bytes = encode(&f, &p, format).map_err(|_| (Some(xt("That picture cannot be written")), i))?;
        if to != To::Pdf {
            return Ok(bytes);
        }
        pages.push(pdf::Page { jpeg: bytes, size: (p.w, p.h) });
        progress((i + 1) as f32 / files.len() as f32);
    }
    Ok(pdf::write(&pages))
}
/// One new file of `files`: several pictures become one PDF.
fn make(files: &[String], kind: Kind, to: To, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<String, (Why, usize)> {
    let first = Path::new(&files[0]);
    let (dir, stem) = first.parent().zip(first.file_stem()).ok_or((Some(xt("That file cannot be read")), 0))?;
    let stem = stem.to_string_lossy();
    let of_first = |why: Why| (why, 0);
    if !matches!(kind, Kind::Picture | Kind::Sound | Kind::Video) {
        let work = WorkDir::new().map_err(no_room).map_err(of_first)?;
        let made = documents::make(first, kind, to, &work, stop, progress).map_err(of_first)?;
        let placed = if stop.load(Relaxed) { Err(None) } else { place(&made, dir, &stem, to.ending(), stop) };
        return placed.map(|p| p.to_string_lossy().into_owned()).map_err(of_first);
    }
    let part = Unfinished::begin(dir, &format!("{stem}.{}", to.ending())).map_err(no_room).map_err(of_first)?;
    if kind == Kind::Picture {
        std::fs::write(part.path(), pictures(files, to, stop, progress)?).map_err(no_room).map_err(of_first)?;
    } else {
        media::convert(first, part.path(), to, stop, progress).map_err(of_first)?;
    }
    let done = part.finish(dir, &stem, to.ending()).map_err(no_room).map_err(of_first)?;
    Ok(done.to_string_lossy().into_owned())
}

/// How it went.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub made: Vec<String>,
    /// What could not be converted, and why the first of them could not.
    pub failed: Vec<String>,
    pub why: &'static str,
    pub stopped: bool,
}
/// One after the other. One that cannot be converted does not keep the others from it.
fn convert(files: &[String], kind: Kind, to: To, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Outcome {
    let jobs: Vec<&[String]> = if to == To::Pdf && kind == Kind::Picture { vec![files] } else { files.chunks(1).collect() };
    let mut out = Outcome::default();
    for (i, job) in jobs.iter().enumerate() {
        let part = |p: f32| progress((i as f32 + p) / jobs.len() as f32);
        match if stop.load(Relaxed) { Err((None, 0)) } else { make(job, kind, to, stop, &part) } {
            Ok(file) => out.made.push(file),
            Err((None, _)) => {
                out.stopped = true;
                break;
            }
            Err((Some(why), which)) => {
                if out.failed.is_empty() {
                    out.why = why;
                }
                out.failed.push(job[which].clone());
            }
        }
        part(1.0);
    }
    out
}

/// What the interface is told.
#[derive(Clone, Debug)]
pub enum News {
    /// These were chosen when somebody was asked for files, or none.
    Files(Vec<String>),
    /// How far it is, from 0 to 1.
    Part(f32),
    Done(Outcome),
    Archive(Result<String, String>),
}
/// The job that is going on, to stop it.
static RUNNING: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
fn running() -> MutexGuard<'static, Option<Arc<AtomicBool>>> {
    RUNNING.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn stop() {
    if let Some(s) = running().as_ref() {
        s.store(true, Relaxed);
    }
}
/// Whether something is being converted.
pub fn busy() -> bool {
    running().is_some()
}
/// Stop, and wait for a moment until the unfinished file is gone. For when the program ends.
pub fn end() {
    stop();
    let since = Instant::now();
    while running().is_some() && since.elapsed() < Duration::from_secs(3) {
        std::thread::sleep(Duration::from_millis(20));
    }
}
/// The same, if Windows is about to end everything.
pub fn end_with_windows() {
    if unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) } != 0 {
        end();
    }
}
/// Begin, unless another job is going on.
pub fn start(post: Post<News>, files: Vec<String>, kind: Kind, to: To) -> bool {
    let halt = Arc::new(AtomicBool::new(false));
    {
        let mut now = running();
        if now.is_some() {
            return false;
        }
        *now = Some(halt.clone());
    }
    thread("convert", move || {
        // A hundred steps are plenty.
        let told = Mutex::new(0.0);
        let progress = |p: f32| {
            let mut last = told.lock().unwrap_or_else(|e| e.into_inner());
            if p - *last >= 0.01 {
                *last = p;
                post(News::Part(p));
            }
        };
        let done = convert(&files, kind, to, &halt, &progress);
        *running() = None;
        post(News::Done(done));
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_platform::image::Pixels;
    use std::path::PathBuf;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }
    /// An empty folder for one test.
    pub(super) fn folder(name: &str) -> PathBuf {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let d = std::env::temp_dir().join(format!("smooth-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn files_are_told_apart_by_their_endings() {
        let kinds = [("a.JPG", Kind::Picture), ("a.flac", Kind::Sound), ("a.mkv", Kind::Video), ("a.DOCX", Kind::Document), ("a.pdf", Kind::Pdf), ("a.csv", Kind::Sheet), ("a.ppt", Kind::Slides)];
        for (name, kind) in kinds {
            assert_eq!(kind_of(&format!(r"D:\x\{name}")), Some(kind));
        }
        assert_eq!((kind_of(r"D:\a.exe"), kind_of(r"D:\folder")), (None, None));
        assert!(pattern().starts_with("*.png;*.jpg;") && pattern().ends_with("*.odp"));
    }
    #[test]
    fn a_mixed_lot_goes_by_the_first_that_can_be_converted() {
        assert_eq!(together(&s(&["x.zip", "a.png", "b.mp3", "c.jpg"])), Some((Kind::Picture, s(&["a.png", "c.jpg"]))));
        assert!(together(&s(&["x.zip"])).is_none());
    }
    #[test]
    fn what_a_file_is_already_is_not_offered() {
        let of = |k, f: &[&str]| offers(k, &s(f), Some(Engine::Office));
        assert!(!of(Kind::Picture, &["a.jpeg"]).contains(&To::Jpg));
        assert!(of(Kind::Picture, &["a.jpeg", "b.png"]).contains(&To::Jpg));
        assert_eq!(of(Kind::Document, &["a.docx"]), [To::Pdf, To::Txt, To::Rtf, To::Jpg, To::Png]);
        let film = of(Kind::Video, &["a.mp4"]);
        assert!(!film.contains(&To::Mp4) && film.contains(&To::Mp4Small) && film.contains(&To::Mp3));
    }
    #[test]
    fn without_an_office_there_is_only_what_windows_can_do() {
        assert_eq!(offers(Kind::Pdf, &s(&["a.pdf"]), None), [To::Jpg, To::Png]);
        assert!(offers(Kind::Document, &s(&["a.docx"]), None).is_empty());
        assert!(!offers(Kind::Picture, &s(&["a.webp"]), None).is_empty());
        assert!(offers(Kind::Pdf, &s(&["a.pdf"]), Some(Engine::Libre)).contains(&To::Docx));
    }
    #[test]
    fn pictures_are_converted_next_to_the_originals() {
        let dir = folder("pictures");
        let f = picture::factory().unwrap();
        let png = encode(&f, &Pixels { w: 2, h: 1, bgra: vec![9, 9, 9, 255, 0, 0, 0, 0] }, Format::Png).unwrap();
        let file = |n: &str, b: &[u8]| {
            let p = dir.join(n);
            std::fs::write(&p, b).unwrap();
            p.to_string_lossy().into_owned()
        };
        let files = [file("a.png", &png), file("b.png", &png)];
        let go = AtomicBool::new(false);
        let turn = |files: &[String], to| convert(files, Kind::Picture, to, &go, &|_| {});
        let made = turn(&files, To::Jpg).made;
        assert_eq!(made.len(), 2);
        assert!(std::fs::read(&made[0]).unwrap().starts_with(&[0xFF, 0xD8]));
        let three = [files[0].clone(), files[1].clone(), file("c.png", &png)];
        let batch = turn(&three, To::Jpg);
        assert_eq!(batch.made.len(), 3);
        assert!(batch.failed.is_empty());
        assert!(batch.made.iter().all(|f| std::fs::read(f).unwrap().starts_with(&[0xFF, 0xD8])));
        assert!(three.iter().all(|f| std::fs::read(f).unwrap() == png));
        let one = turn(&files, To::Pdf).made;
        assert_eq!(one.len(), 1);
        assert!(std::fs::read(&one[0]).unwrap().windows(8).any(|w| w == b"/Count 2"));
        // Windows takes it for a PDF as well.
        assert_eq!(crate::look::pages::sizes(&one[0]).unwrap().len(), 2);
        crate::look::pages::forget();
        // A bad one among them: the others are made, and it is named.
        let mixed = [files[0].clone(), file("bad.png", b"no picture"), files[1].clone()];
        let o = turn(&mixed, To::Bmp);
        assert_eq!((o.made.len(), o.failed.as_slice(), o.why.is_empty()), (2, &mixed[1..2], false));
        let o = turn(&mixed, To::Pdf);
        assert!(o.made.is_empty() && o.failed == mixed[1..2]);
        go.store(true, Relaxed);
        assert_eq!(turn(&files, To::Jpg), Outcome { stopped: true, ..Default::default() });
        assert!(files.iter().all(|f| Path::new(f).exists()));
        assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|f| f.path().extension().is_some_and(|e| e == "part")), "something unfinished stayed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// By hand, with Microsoft Office. SMOOTH_DOCS is a folder with a.docx, a.pdf, b.xlsx and c.pptx.
    #[test]
    #[ignore]
    fn office_converts_documents() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let dir = PathBuf::from(std::env::var("SMOOTH_DOCS").expect("SMOOTH_DOCS"));
        std::fs::write(dir.join("n.csv"), "thé,10\ncafé,20\n").unwrap();
        std::fs::write(dir.join("fr.csv"), "\"thé, citron\";10\r\ncafé;20\r\n").unwrap();
        std::fs::write(dir.join("tab.csv"), "thé\t10\r\ncafé\t20\r\n").unwrap();
        std::fs::write(dir.join("n.txt"), "thé et café\n").unwrap();
        let go = AtomicBool::new(false);
        let turn = |file: &str, to: To| {
            let since = Instant::now();
            let path = dir.join(file).to_string_lossy().into_owned();
            let before = std::fs::read(&path).unwrap();
            let o = convert(std::slice::from_ref(&path), kind_of(&path).unwrap(), to, &go, &|_| {});
            assert_eq!(std::fs::read(&path).unwrap(), before, "{file} was changed");
            println!("{file} to {}: {:?} {} in {} ms", to.name(), o.made, o.why, since.elapsed().as_millis());
            o
        };
        let all = [
            ("a.docx", To::Pdf),
            ("a.docx", To::Txt),
            ("a.docx", To::Jpg),
            ("n.txt", To::Docx),
            ("a.pdf", To::Docx),
            ("a.pdf", To::Png),
            ("b.xlsx", To::Pdf),
            ("b.xlsx", To::Csv),
            ("n.csv", To::Xlsx),
            ("fr.csv", To::Xlsx),
            ("tab.csv", To::Xlsx),
            ("c.pptx", To::Pdf),
            ("c.pptx", To::Png),
        ];
        for (file, to) in all {
            let result = turn(file, to);
            assert_eq!(result.made.len(), 1, "{file}");
            if to == To::Xlsx {
                use std::io::Read;
                let mut book = zip::ZipArchive::new(std::fs::File::open(&result.made[0]).unwrap()).unwrap();
                let mut xml = |name| {
                    let mut text = String::new();
                    book.by_name(name).unwrap().read_to_string(&mut text).unwrap();
                    text
                };
                let sheet = xml("xl/worksheets/sheet1.xml");
                assert!(sheet.contains("r=\"B1\"") && sheet.contains("r=\"B2\"") && !sheet.contains("r=\"C1\""), "{file}: wrong columns");
                assert!(sheet.contains("<v>10</v>") && sheet.contains("<v>20</v>"), "{file}: missing numbers");
                let strings = xml("xl/sharedStrings.xml");
                let tea = if file == "fr.csv" { "thé, citron" } else { "thé" };
                assert!(strings.contains(&format!(">{tea}<")) && strings.contains(">café<"), "{file}: wrong text");
            }
        }
        // Stopped while Word is at it.
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(700));
                go.store(true, Relaxed);
            });
            let since = Instant::now();
            let o = turn("a.pdf", To::Docx);
            assert!(o.stopped && o.made.is_empty());
            assert!(since.elapsed() < Duration::from_secs(5), "{:?}", since.elapsed());
        });
    }
}
