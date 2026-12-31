//! Where the new files go. Nothing is ever written over.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
use super::office::Made;
use super::{no_room, Why};
use std::fs::OpenOptions;
use std::io::{Error, ErrorKind, Result, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::core::HSTRING;
use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVE_FILE_FLAGS};

/// A name that nothing in the folder has: "a.png", "a (2).png" and so on.
fn free_name(dir: &Path, stem: &str, ending: &str, taken: impl Fn(&Path) -> bool) -> PathBuf {
    let first = dir.join(format!("{stem}.{ending}"));
    if !taken(&first) {
        return first;
    }
    (2..10_000).map(|n| dir.join(format!("{stem} ({n}).{ending}"))).find(|p| !taken(p)).unwrap_or(first)
}
/// Goes on to the next name where somebody else was faster.
fn until_free<T>(dir: &Path, stem: &str, ending: &str, make: impl Fn(&Path) -> Result<T>) -> Result<(PathBuf, T)> {
    let mut last = Error::from(ErrorKind::AlreadyExists);
    for _ in 0..50 {
        let path = free_name(dir, stem, ending, Path::exists);
        match make(&path) {
            Ok(t) => return Ok((path, t)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}
/// Does not replace what is there.
pub fn rename(from: &Path, to: &Path) -> Result<()> {
    // Only the number at its end tells the standard library what went wrong.
    unsafe { MoveFileExW(&HSTRING::from(from), &HSTRING::from(to), MOVE_FILE_FLAGS(0)) }.map_err(|e| Error::from_raw_os_error(e.code().0 & 0xFFFF))
}

/// A file that is being made, with a name that says so. It goes away unless it is finished.
pub struct Unfinished(PathBuf);
impl Unfinished {
    pub fn begin(dir: &Path, name: &str) -> Result<Unfinished> {
        let (path, mut file) = until_free(dir, name, "part", |p| OpenOptions::new().write(true).create_new(true).open(p))?;
        let this = Unfinished(path);
        // Whether the disk takes anything at all.
        file.write_all(b" ").and_then(|_| file.set_len(0))?;
        Ok(this)
    }
    pub fn path(&self) -> &Path {
        &self.0
    }
    pub fn finish(self, dir: &Path, stem: &str, ending: &str) -> Result<PathBuf> {
        until_free(dir, stem, ending, |to| rename(&self.0, to)).map(|(path, _)| path)
    }
}
impl Drop for Unfinished {
    fn drop(&mut self) {
        // Once it is finished it has another name.
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A name that Windows takes: sheets can be called what files cannot.
fn cleaned(name: &str) -> String {
    let good = |c: char| !c.is_control() && !"<>:\"/\\|?*".contains(c);
    let name: String = name.chars().map(|c| if good(c) { c } else { '_' }).collect();
    name.trim().trim_end_matches('.').to_string()
}
/// Does `make` with the first name that is free for a folder: "a", "a (2)" and so on.
fn free_folder(dir: &Path, name: &str, make: impl Fn(&Path) -> Result<()>) -> Result<PathBuf> {
    let names = std::iter::once(name.to_string()).chain((2..1000).map(|n| format!("{name} ({n})")));
    for path in names.map(|n| dir.join(n)) {
        match make(&path) {
            // To move something onto a folder is "access denied", and not that it is there.
            Err(_) if path.exists() => {}
            done => return done.map(|_| path),
        }
    }
    Err(Error::from(ErrorKind::AlreadyExists))
}

/// Put what was made next to the original: one file, or a folder of them, such as "report 01.png" or "prices - May.csv".
pub fn place(made: &[Made], dir: &Path, stem: &str, ending: &str, stop: &AtomicBool) -> std::result::Result<PathBuf, Why> {
    if let [(one, _)] = made {
        let part = Unfinished::begin(dir, &format!("{stem}.{ending}")).map_err(no_room)?;
        std::fs::copy(one, part.path()).map_err(no_room)?;
        return part.finish(dir, stem, ending).map_err(no_room);
    }
    let folder = free_folder(dir, &format!("{stem}.part"), |p| std::fs::create_dir(p)).map_err(no_room)?;
    let digits = made.len().to_string().len();
    let fill = || {
        for (i, (file, name)) in made.iter().enumerate() {
            if stop.load(Relaxed) {
                return Err(None);
            }
            let own = if name.is_empty() { format!("{stem} {:0digits$}", i + 1) } else { format!("{stem} - {}", cleaned(name)) };
            std::fs::copy(file, free_name(&folder, &own, ending, Path::exists)).map_err(no_room)?;
        }
        free_folder(dir, stem, |to| rename(&folder, to)).map_err(no_room)
    };
    fill().inspect_err(|_| {
        let _ = std::fs::remove_dir_all(&folder);
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::folder;
    use super::*;

    #[test]
    fn several_files_get_a_folder_of_their_own() {
        let dir = folder("place");
        std::fs::create_dir_all(dir.join("in")).unwrap();
        let go = AtomicBool::new(false);
        let made = |names: &[&str]| -> Vec<Made> {
            let file = |(i, n): (usize, &&str)| {
                let p = dir.join("in").join(i.to_string());
                std::fs::write(&p, [i as u8]).unwrap();
                (p, n.to_string())
            };
            names.iter().enumerate().map(file).collect()
        };
        assert_eq!(place(&made(&["Only"]), &dir, "a", "csv", &go).unwrap(), dir.join("a.csv"));
        let pages = place(&made(&[""; 10]), &dir, "a", "png", &go).unwrap();
        assert!(pages == dir.join("a") && pages.join("a 01.png").exists() && pages.join("a 10.png").exists());
        // Names that files cannot have, and two that end up the same.
        let sheets = place(&made(&["In|Out", "In\"Out"]), &dir, "a", "csv", &go).unwrap();
        assert_eq!(sheets, dir.join("a (2)"));
        assert!(sheets.join("a - In_Out.csv").exists() && sheets.join("a - In_Out (2).csv").exists());
        go.store(true, Relaxed);
        assert_eq!(place(&made(&["", ""]), &dir, "b", "png", &go), Err(None));
        let names: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect();
        assert!(names.iter().all(|n| !n.starts_with('b') && !n.contains(".part")), "{names:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn nothing_is_ever_written_over() {
        let d = Path::new(r"D:\x");
        assert_eq!(free_name(d, "a", "png", |_| false), d.join("a.png"));
        let taken = [d.join("a.png"), d.join("a (2).png")];
        assert_eq!(free_name(d, "a", "png", |p| taken.contains(&p.to_path_buf())), d.join("a (3).png"));
    }
    #[test]
    fn a_name_that_was_taken_in_the_meantime_is_left_alone() {
        let dir = folder("taken");
        let part = Unfinished::begin(&dir, "a.png").unwrap();
        std::fs::write(part.path(), b"new").unwrap();
        // Somebody else saves under that name while it is being made.
        let taken = dir.join("a.png");
        let once = std::cell::Cell::new(false);
        let (path, ()) = until_free(&dir, "a", "png", |p| {
            if !once.replace(true) {
                std::fs::write(&taken, b"theirs").unwrap();
            }
            rename(part.path(), p)
        })
        .unwrap();
        assert_eq!((std::fs::read(&taken).unwrap(), std::fs::read(&path).unwrap()), (b"theirs".to_vec(), b"new".to_vec()));
        assert!(Unfinished::begin(&dir, "a.png").unwrap().finish(&dir, "a", "png").unwrap().ends_with("a (3).png"));
        let p = Unfinished::begin(&dir, "b.png").unwrap();
        let name = p.path().to_path_buf();
        assert!(name.exists());
        drop(p);
        assert!(!name.exists(), "it was never finished");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
