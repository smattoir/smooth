//! Puts Windhawk and its mod for Explorer on this computer, in the helper that has administrator rights. Both come from their
//! makers, and only the very files named here are taken: a file with another checksum is not even written down.
//! Done the way Windhawk does it by itself, so it shows the mod and keeps it up to date as if it had been added there.
use super::windhawk::{key_exists, program, EXPLORER_MOD, MODS_KEY};
use smooth_platform::util::{build, reg_set_text, reg_set_u32, sha256};
use smooth_platform::web;
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::System::SystemInformation::{IMAGE_FILE_MACHINE, IMAGE_FILE_MACHINE_AMD64};
use windows::Win32::System::Threading::{GetCurrentProcess, IsWow64Process2};
use windows::Win32::UI::Shell::{FOLDERID_ProgramData, FOLDERID_ProgramFiles};

/// How the helper ends when a file could not be had. Nothing has been changed then.
pub const NO_FILE: i32 = 3;
const VERSION: &str = "1.7.2";

struct Part {
    url: &'static str,
    sum: &'static str,
}
const SETUP: Part = Part { url: "https://github.com/ramensoftware/windhawk/releases/download/v1.7.3/windhawk_setup.exe", sum: "5116cc1703384aac88b8d7a3b57f172aea5da32b6df7355fb2f8247d23813c8f" };
const MOD: Part = Part { url: "https://mods.windhawk.net/mods/windows-11-file-explorer-styler/1.7.2_64.dll", sum: "fd46bfb0bc486d82be4f65a760d0c5a148382ad0953db6b6488f6339dfff4f46" };
/// Windhawk lists a mod by its source.
const SOURCE: Part = Part { url: "https://mods.windhawk.net/mods/windows-11-file-explorer-styler/1.7.2.wh.cpp", sum: "0ebcaded0bcc97b13aaad4be192a5890baab8887aa3c9fc11b903ac47276aa00" };
impl Part {
    fn get(&self) -> std::result::Result<Vec<u8>, i32> {
        let b = web::fetch(self.url, 32 << 20, |_| {}).map_err(|_| NO_FILE)?;
        if sha256(&b) == self.sum {
            Ok(b)
        } else {
            Err(NO_FILE)
        }
    }
}

/// The mod is for Windows 11, and this build of it for the usual processors.
pub fn possible() -> bool {
    let (mut own, mut real) = (IMAGE_FILE_MACHINE::default(), IMAGE_FILE_MACHINE::default());
    let known = unsafe { IsWow64Process2(GetCurrentProcess(), &mut own, Some(&mut real)) }.is_ok();
    known && real == IMAGE_FILE_MACHINE_AMD64 && build() >= 22000
}

/// Everything is there before anything changes. Says whether Windhawk itself was put there.
pub fn add() -> std::result::Result<bool, i32> {
    let there = program().is_some();
    let setup = if there { None } else { Some(SETUP.get()?) };
    let new = !key_exists(&format!(r"{MODS_KEY}\{EXPLORER_MOD}"));
    let files = if new { Some((MOD.get()?, SOURCE.get()?)) } else { None };
    if let Some(b) = setup {
        install(&b).ok_or(1)?;
    }
    if let Some((code, source)) = files {
        put(&code, &source).ok_or(1)?;
    }
    Ok(!there)
}
fn install(setup: &[u8]) -> Option<()> {
    // Only an administrator can write there, so nobody can exchange the file or lay another one next to it.
    let dir = smooth_platform::apps::known_dir(&FOLDERID_ProgramFiles)?.join(format!("Smooth-Windhawk-{}", std::process::id()));
    std::fs::create_dir(&dir).ok()?;
    let exe = dir.join("windhawk_setup.exe");
    let ran = std::fs::write(&exe, setup).is_ok() && std::process::Command::new(&exe).arg("/S").status().is_ok_and(|s| s.success());
    let _ = std::fs::remove_dir_all(&dir);
    (0..40)
        .take_while(|_| ran)
        .any(|i| {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(500));
            }
            program().is_some()
        })
        .then_some(())
}
fn put(code: &[u8], source: &[u8]) -> Option<()> {
    let data = smooth_platform::apps::known_dir(&FOLDERID_ProgramData)?.join("Windhawk");
    let mods = data.join("Engine").join("Mods").join("64");
    let sources = data.join("ModsSource");
    std::fs::create_dir_all(&mods).ok()?;
    std::fs::create_dir_all(&sources).ok()?;
    let libs = PathBuf::from(program()?).parent()?.join(r"Compiler\x86_64-w64-mingw32\bin");
    for (from, to) in [("libc++.dll", "libc++.whl"), ("libunwind.dll", "libunwind.whl"), ("windhawk-mod-shim.dll", "windhawk-mod-shim.dll")] {
        renew(&libs.join(from), &mods.join(to))?;
    }
    let file = format!("{EXPLORER_MOD}_{VERSION}_{}.dll", 100_000 + std::process::id() % 900_000);
    std::fs::write(mods.join(&file), code).ok()?;
    std::fs::write(sources.join(format!("{EXPLORER_MOD}.wh.cpp")), source).ok()?;
    let key = format!(r"{MODS_KEY}\{EXPLORER_MOD}");
    let text = |k: &str, name: &str, v: &str| reg_set_text(HKEY_LOCAL_MACHINE, k, name, v).ok();
    // Off until all of it is there.
    reg_set_u32(HKEY_LOCAL_MACHINE, &key, "Disabled", 1).ok()?;
    text(&format!(r"{key}\Settings"), "xamlDiagnosticsHandling", "alert")?;
    for (name, v) in [("Include", "explorer.exe"), ("Exclude", ""), ("Architecture", "x86-64"), ("Version", VERSION), ("LibraryFileName", file.as_str())] {
        text(&key, name, v)?;
    }
    Some(())
}
/// One that is in use cannot be written over, but it can be called something else.
fn renew(from: &Path, to: &Path) -> Option<()> {
    let new = std::fs::read(from).ok()?;
    match std::fs::read(to) {
        Ok(old) if old == new => return Some(()),
        Ok(_) => {
            let aside = (1..100).map(|i| to.with_extension(format!("old{i}"))).find(|p| !p.exists())?;
            std::fs::rename(to, aside).ok()?;
        }
        Err(_) => {}
    }
    std::fs::copy(from, to).ok().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_in_use_makes_room() {
        let dir = std::env::temp_dir().join(format!("smooth-hawk-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (from, to) = (dir.join("a.dll"), dir.join("b.dll"));
        std::fs::write(&from, "new").unwrap();
        std::fs::write(&to, "old").unwrap();
        renew(&from, &to).unwrap();
        renew(&from, &to).unwrap();
        assert_eq!((std::fs::read(&to).unwrap(), std::fs::read(dir.join("b.old1")).unwrap()), (b"new".to_vec(), b"old".to_vec()));
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 3);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    #[ignore = "needs the internet"]
    fn the_files_are_still_there() {
        for p in [SETUP, MOD, SOURCE] {
            assert!(p.get().is_ok(), "{}", p.url);
        }
    }
}
