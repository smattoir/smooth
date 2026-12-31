//! The entry in the menu of files in Explorer, and how what was chosen there gets to the running program. The entry is only for
//! this user and only on kinds of files that can be converted. On Windows 11 it is below "Show more options", because the short
//! menu takes entries only from programs with a signed package.
//!
//! Windows starts the program once for each file. Each of them leaves a slip in a folder and calls the running one, which
//! collects all of them.
use super::ENDINGS;
use crate::lang::xt;
use smooth_platform::util::{self, reg_delete_tree, reg_set_text, reg_text};
use std::path::{Path, PathBuf};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

/// What the program is started with.
pub const FLAG: &str = "--convert";
/// Nobody converts more at a time on purpose.
const MOST: usize = 1000;

fn key(ending: &str) -> String {
    format!(r"Software\Classes\SystemFileAssociations\.{ending}\shell\SmoothOpaline")
}
fn endings() -> impl Iterator<Item = &'static str> {
    ENDINGS.iter().flat_map(|k| k.1).copied()
}
/// Have the entries as they should be. Does nothing where they are already.
pub fn set(on: bool, exe: &Path) {
    if !on {
        return remove();
    }
    let (label, exe) = (xt("Convert with Smooth"), exe.to_string_lossy());
    let command = format!("\"{exe}\" {FLAG} \"%1\"");
    for e in endings() {
        let (k, c) = (key(e), format!(r"{}\command", key(e)));
        let is = |k: &str, name: &str, v: &str| reg_text(HKEY_CURRENT_USER, k, name).as_deref() == Some(v);
        if is(&k, "MUIVerb", label) && is(&c, "", &command) {
            continue;
        }
        // `Player` lets Windows pass more than fifteen files.
        for (name, v) in [("MUIVerb", label), ("Icon", &*exe), ("MultiSelectModel", "Player")] {
            let _ = reg_set_text(HKEY_CURRENT_USER, &k, name, v);
        }
        let _ = reg_set_text(HKEY_CURRENT_USER, &c, "", &command);
    }
}
pub fn remove() {
    endings().map(key).filter(|k| reg_text(HKEY_CURRENT_USER, k, "MUIVerb").is_some()).for_each(|k| reg_delete_tree(HKEY_CURRENT_USER, &k));
}

fn slips() -> PathBuf {
    util::data_dir().join("convert")
}
/// Leave a file for the running program.
pub fn leave(file: &str) {
    leave_in(&slips(), file, std::process::id());
}
fn leave_in(dir: &Path, file: &str, who: u32) {
    let _ = std::fs::create_dir_all(dir);
    let part = dir.join(format!("{who}.part"));
    if std::fs::write(&part, file).is_ok() {
        let _ = std::fs::rename(&part, dir.join(format!("{who}.txt")));
    }
}
/// What was left, in the order of the names. The slips are gone afterwards.
pub fn collect() -> Vec<String> {
    collect_in(&slips())
}
fn collect_in(dir: &Path) -> Vec<String> {
    let slips = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "txt"));
    let mut all = vec![];
    for s in slips.take(MOST) {
        all.extend(std::fs::read_to_string(&s).ok().filter(|f| Path::new(f).is_file()));
        let _ = std::fs::remove_file(s);
    }
    all.sort();
    all.dedup();
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_several_leave_is_collected_once() {
        let dir = std::env::temp_dir().join(format!("smooth-slips-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |n: &str| dir.join(n).to_string_lossy().into_owned();
        for n in ["é 1.png", "b.png"] {
            std::fs::write(file(n), b"x").unwrap();
        }
        let slips = dir.join("slips");
        for (who, n) in ["é 1.png", "b.png", "b.png", "gone.png"].iter().enumerate() {
            leave_in(&slips, &file(n), who as u32);
        }
        assert_eq!(collect_in(&slips), [file("b.png"), file("é 1.png")]);
        assert!(collect_in(&slips).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn only_files_that_can_be_converted_have_the_entry() {
        assert!(endings().all(|e| super::super::kind_of(&format!("a.{e}")).is_some()));
        assert_eq!(key("png"), r"Software\Classes\SystemFileAssociations\.png\shell\SmoothOpaline");
    }
}
