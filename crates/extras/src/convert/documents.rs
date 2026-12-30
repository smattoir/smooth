//! PDF, Word, Excel and PowerPoint files into other formats. It is done with a copy in a folder of our own, by the office on this
//! computer or by Windows.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
use super::office::Made;
use super::{ending_of, libre, no_room, office, pages, Kind, To, Why};
use crate::lang::xt;
use smooth_platform::util::{data_dir, thread};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// How often it is looked whether it should stop.
pub const LOOK: Duration = Duration::from_millis(100);
/// An office that takes longer is stuck.
pub const LIMIT: Duration = Duration::from_secs(10 * 60);
/// An office that should stop gets so long to do it by itself. It is gone so long after it was ended.
const SOON: Duration = Duration::from_secs(1);
const GOING: Duration = Duration::from_secs(1);
/// An office does not say how far it is, so the bar gets slower and slower and waits here.
const NEARLY: f32 = 0.95;
const USUAL: f32 = 10.0;

/// What can convert documents on this computer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Office,
    Libre,
}
/// The one for that kind. Nothing if there is none, or none is needed.
pub fn engine(kind: Kind) -> Option<Engine> {
    if office::can(kind) {
        return Some(Engine::Office);
    }
    libre::can(kind).then_some(Engine::Libre)
}

/// A folder to work in. It goes away with the work.
pub struct WorkDir(PathBuf);
impl WorkDir {
    pub fn new() -> std::io::Result<WorkDir> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let all = data_dir().join("work");
        // Left by one that was cut short. There is only ever one at a time.
        let _ = std::fs::remove_dir_all(&all);
        let dir = WorkDir(all.join(format!("{}-{}", std::process::id(), COUNT.fetch_add(1, Relaxed))));
        for d in ["in", "out", "pages"] {
            std::fs::create_dir_all(dir.at(d))?;
        }
        Ok(dir)
    }
    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for WorkDir {
    fn drop(&mut self) {
        // An office that was closed can hold its files for a moment.
        for _ in 0..10 {
            if std::fs::remove_dir_all(&self.0).is_ok() {
                return;
            }
            std::thread::sleep(LOOK);
        }
    }
}

const MARK: &[u8] = &[0xEF, 0xBB, 0xBF];
/// Without the mark that says so, an office takes UTF-8 for something else, and every letter with an accent comes out wrong.
fn needs_mark(text: &[u8]) -> bool {
    !text.starts_with(MARK) && !text.is_ascii() && std::str::from_utf8(text).is_ok()
}
/// The copy is called like the original, because the name may be printed on the pages, unless an office would trip over it.
fn copy_name(file: &Path) -> String {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    if name.chars().count() <= 80 && !name.contains(['[', ']', '%', '#']) {
        return name.into_owned();
    }
    format!("document.{}", ending_of(&name))
}
/// The original is only ever read.
fn copy(file: &Path, dir: &Path) -> std::io::Result<PathBuf> {
    let to = dir.join(copy_name(file));
    std::fs::copy(file, &to)?;
    let mut rights = std::fs::metadata(&to)?.permissions();
    if rights.readonly() {
        #[allow(clippy::permissions_set_readonly_false)]
        rights.set_readonly(false);
        std::fs::set_permissions(&to, rights)?;
    }
    if matches!(ending_of(&to.to_string_lossy()).as_str(), "csv" | "txt") {
        let text = std::fs::read(&to)?;
        if needs_mark(&text) {
            std::fs::write(&to, [MARK, &text].concat())?;
        }
    }
    Ok(to)
}
/// A file with a password is not the usual package but an old kind of container with the package inside.
fn locked(file: &Path) -> bool {
    if !matches!(ending_of(&file.to_string_lossy()).as_str(), "docx" | "docm" | "dotx" | "xlsx" | "xlsm" | "xlsb" | "pptx" | "pptm" | "ppsx") {
        return false;
    }
    let mut start = [0u8; 4];
    if std::fs::File::open(file).and_then(|mut f| f.read_exact(&mut start)).is_err() || start != [0xD0, 0xCF, 0x11, 0xE0] {
        return false;
    }
    let inside: Vec<u8> = "EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes).collect();
    std::fs::read(file).is_ok_and(|b| b.windows(inside.len()).any(|w| w == inside))
}

fn so_far(t: Duration) -> f32 {
    NEARLY * (1.0 - (-t.as_secs_f32() / USUAL).exp())
}
/// Let Microsoft Office do it, and end it when it should stop.
fn by_office(kind: Kind, file: &Path, to: To, out: &Path, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Result<Vec<Made>, Why> {
    let (at, halt) = (Arc::new(office::At::default()), Arc::new(AtomicBool::new(false)));
    let (tx, rx) = channel();
    let (file, out, them, halted) = (file.to_path_buf(), out.to_path_buf(), at.clone(), halt.clone());
    thread("office", move || {
        let _ = tx.send(office::make(kind, &file, to, &out, &them, &halted));
    });
    let since = Instant::now();
    loop {
        let stopped = stop.load(Relaxed);
        if stopped || since.elapsed() > LIMIT {
            halt.store(true, Relaxed);
            at.end_reader();
            if rx.recv_timeout(SOON).is_err() {
                at.end();
                let _ = rx.recv_timeout(GOING);
            }
            return Err((!stopped).then(|| xt("It took too long")));
        }
        match rx.recv_timeout(LOOK) {
            Ok(Ok(made)) => return Ok(made),
            Ok(Err(e)) if office::busy(&e) => return Err(Some(xt("Word or Excel is open. Close it and try again"))),
            Ok(Err(_)) => return Err(Some(xt("Microsoft Office cannot convert that file"))),
            Err(RecvTimeoutError::Timeout) => progress(so_far(since.elapsed())),
            Err(RecvTimeoutError::Disconnected) => return Err(Some(xt("Microsoft Office does not start"))),
        }
    }
}

/// Make `to` out of `file`, in `work`.
pub fn make(file: &Path, kind: Kind, to: To, work: &WorkDir, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Result<Vec<Made>, Why> {
    let own = copy(file, &work.at("in")).map_err(|e| if e.kind() == std::io::ErrorKind::StorageFull { no_room(e) } else { Some(xt("That file cannot be read")) })?;
    if locked(&own) {
        return Err(Some(pages::locked()));
    }
    let pictures = matches!(to, To::Jpg | To::Png);
    let drawn = |pdf: &Path, progress: &dyn Fn(f32)| {
        let made = pages::draw(pdf, to, &work.at("pages"), stop, progress)?;
        Ok(made.into_iter().map(|p| (p, String::new())).collect())
    };
    if kind == Kind::Pdf {
        if pictures {
            return drawn(&own, progress);
        }
        pages::check(&own)?;
    }
    // The pictures of other files are made of a PDF of them.
    let (first, share) = if pictures { (To::Pdf, 0.7) } else { (to, 1.0) };
    let part = |p: f32| progress(p * share);
    let out = work.at("out");
    let made = match engine(kind).ok_or(Some(xt("This needs Microsoft Office or LibreOffice")))? {
        Engine::Office => by_office(kind, &own, first, &out, stop, &part)?,
        Engine::Libre => libre::make(kind, &own, first, &out, &work.at("settings"), stop, &|t| part(so_far(t)))?,
    };
    if made.is_empty() || made.iter().any(|(f, _)| std::fs::metadata(f).map_or(true, |m| m.len() == 0)) {
        return Err(Some(xt("Nothing came out of that file")));
    }
    if pictures {
        return drawn(&made[0].0, &|p| progress(share + p * (1.0 - share)));
    }
    Ok(made)
}

#[cfg(test)]
mod tests {
    use super::super::tests::folder;
    use super::*;

    #[test]
    fn only_text_that_would_come_out_wrong_gets_the_mark() {
        assert!(needs_mark("thé,10".as_bytes()));
        assert!(!needs_mark(b"tea,10"));
        assert!(!needs_mark(&[MARK, "thé".as_bytes()].concat()));
        // Not UTF-8, so that is for the office to find out.
        assert!(!needs_mark(&[b'a', 0xE9, b',']));
    }
    #[test]
    fn the_original_stays_as_it_is_and_the_folder_goes_away() {
        let dir = folder("doc");
        let file = dir.join("a.csv");
        std::fs::write(&file, "thé,10").unwrap();
        let mut rights = std::fs::metadata(&file).unwrap().permissions();
        rights.set_readonly(true);
        std::fs::set_permissions(&file, rights.clone()).unwrap();
        let work = WorkDir(dir.join("work"));
        std::fs::create_dir_all(work.at("in")).unwrap();
        let own = copy(&file, &work.at("in")).unwrap();
        assert!(std::fs::read(&own).unwrap().starts_with(MARK));
        assert_eq!(std::fs::read(&file).unwrap(), "thé,10".as_bytes());
        drop(work);
        assert!(!dir.join("work").exists());
        #[allow(clippy::permissions_set_readonly_false)]
        rights.set_readonly(false);
        std::fs::set_permissions(&file, rights).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn a_name_that_an_office_would_trip_over_is_not_used() {
        assert_eq!(copy_name(Path::new(r"D:\Budget 2026.xlsx")), "Budget 2026.xlsx");
        assert_eq!(copy_name(Path::new(r"D:\a[1].xlsx")), "document.xlsx");
        assert_eq!(copy_name(Path::new(&format!(r"D:\{}.docx", "x".repeat(200)))), "document.docx");
    }
    #[test]
    fn a_file_with_a_password_is_known_before_an_office_is_asked() {
        let dir = folder("locked");
        let file = |n: &str, b: &[u8]| {
            std::fs::write(dir.join(n), b).unwrap();
            dir.join(n)
        };
        let inside: Vec<u8> = "EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let with = [&[0xD0, 0xCF, 0x11, 0xE0][..], &[0; 100], &inside].concat();
        assert!(locked(&file("a.docx", &with)));
        assert!(!locked(&file("b.docx", b"PK\x03\x04 and the rest")));
        // An old file is such a container anyway.
        assert!(!locked(&file("c.doc", &with)) && !locked(&dir.join("not there.docx")));
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn the_bar_goes_on_but_never_reaches_the_end_by_itself() {
        let at = |s| so_far(Duration::from_secs(s));
        assert!(at(0) < 0.01 && at(5) > 0.3 && at(5) < at(20) && at(600) <= NEARLY);
    }
}
