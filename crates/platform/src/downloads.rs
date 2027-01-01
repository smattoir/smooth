//! Tells when a download is complete, from what happens to the names in the folder for them.
use crate::Post;
use smooth_core::downloads::complete;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime},
};
use windows::core::*;
use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::UI::Shell::FOLDERID_Downloads;

/// A direct file in Downloads. Paths are kept only in the live panel session.
#[derive(Clone, Debug)]
pub struct RecentFile {
    pub path: String,
    pub name: String,
    pub bytes: u64,
    pub category: Category,
    pub modified: SystemTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Images,
    Videos,
    Audio,
    Documents,
    Archives,
    Programs,
    Other,
}
impl Category {
    pub fn folder(self) -> &'static str {
        match self {
            Self::Images => "Images",
            Self::Videos => "Videos",
            Self::Audio => "Audio",
            Self::Documents => "Documents",
            Self::Archives => "Archives",
            Self::Programs => "Programs",
            Self::Other => "Other",
        }
    }
}
pub fn category(name: &str) -> Category {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "heic" | "heif" | "avif" | "svg" | "tif" | "tiff" => Category::Images,
        "mp4" | "m4v" | "mov" | "mkv" | "avi" | "webm" | "wmv" => Category::Videos,
        "mp3" | "m4a" | "aac" | "flac" | "wav" | "ogg" | "opus" | "wma" => Category::Audio,
        "pdf" | "doc" | "docx" | "odt" | "txt" | "rtf" | "csv" | "xls" | "xlsx" | "ods" | "ppt" | "pptx" | "odp" | "epub" => Category::Documents,
        "zip" | "7z" | "rar" | "tar" | "gz" | "bz2" | "xz" | "zst" => Category::Archives,
        "exe" | "msi" | "msix" | "appx" | "bat" | "cmd" | "ps1" => Category::Programs,
        _ => Category::Other,
    }
}
fn unfinished_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [".crdownload", ".part", ".partial", ".opdownload", ".download", ".!ut", ".!qb", ".tmp"].iter().any(|ending| name.ends_with(ending))
}
fn eligible_name(name: &str) -> bool {
    !name.starts_with('.') && !name.chars().any(char::is_control) && !name.contains(':') && !name.ends_with('.') && !name.ends_with(' ') && !unfinished_name(name)
}

fn is_reparse(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0
}
fn plain_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !is_reparse(&m))
}
fn plain_file(path: &Path) -> Option<fs::Metadata> {
    use std::os::windows::fs::MetadataExt;
    fs::symlink_metadata(path).ok().filter(|m| m.is_file() && !is_reparse(m) && m.file_attributes() & FILE_ATTRIBUTE_HIDDEN.0 == 0)
}
fn downloads_dir() -> Option<PathBuf> {
    let dir = crate::apps::known_dir(&FOLDERID_Downloads)?;
    plain_dir(&dir).then_some(dir)
}

/// Reads at most 40 recent direct files. No directory below Downloads is walked.
pub fn recent() -> Vec<RecentFile> {
    let Some(dir) = downloads_dir() else { return vec![] };
    scan(&dir, SystemTime::now())
}
/// Browser partial files expose a size on disk, not a reliable total or percentage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Partial {
    pub name: String,
    pub bytes: u64,
}
pub fn partials() -> Vec<Partial> {
    downloads_dir().map_or_else(Vec::new, |dir| partials_in(&dir, SystemTime::now()))
}
fn partials_in(dir: &Path, now: SystemTime) -> Vec<Partial> {
    if !plain_dir(dir) {
        return vec![];
    }
    let Ok(items) = fs::read_dir(dir) else { return vec![] };
    let mut live = vec![];
    for entry in items.take(2048).flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        let Some((stem, ext)) = name.rsplit_once('.') else { continue };
        if stem.is_empty() || !matches!(ext.to_ascii_lowercase().as_str(), "crdownload" | "part" | "partial" | "opdownload" | "download") {
            continue;
        }
        let Some(m) = plain_file(&path) else { continue };
        let Ok(modified) = m.modified() else { continue };
        if now.duration_since(modified).is_ok_and(|age| age <= Duration::from_secs(180)) {
            live.push((modified, Partial { name: stem.to_owned(), bytes: m.len() }));
        }
    }
    live.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
    live.into_iter().take(3).map(|(_, item)| item).collect()
}
fn scan(dir: &Path, now: SystemTime) -> Vec<RecentFile> {
    if !plain_dir(dir) {
        return vec![];
    }
    let Ok(items) = fs::read_dir(dir) else { return vec![] };
    let mut out = Vec::new();
    for entry in items.flatten() {
        let path = entry.path();
        if path.parent() != Some(dir) {
            continue;
        }
        let Some(m) = plain_file(&path) else { continue };
        let Ok(modified) = m.modified() else { continue };
        if !now.duration_since(modified).is_ok_and(|age| age <= Duration::from_secs(7 * 86400)) {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        if !eligible_name(name) {
            continue;
        }
        out.push(RecentFile { path: path.to_string_lossy().into_owned(), name: name.into(), bytes: m.len(), category: category(name), modified });
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.name.cmp(&b.name)));
    out.truncate(40);
    out
}

/// Move only a direct, ordinary file into a category directory. Windows MoveFileW
/// fails when the destination exists, so names are never replaced or rewritten.
pub fn sort(path: &str, bytes: u64, modified: SystemTime) -> std::result::Result<PathBuf, &'static str> {
    let dir = downloads_dir().ok_or("Downloads unavailable")?;
    sort_in(&dir, Path::new(path), bytes, modified)
}
fn sort_in(dir: &Path, source: &Path, bytes: u64, modified: SystemTime) -> std::result::Result<PathBuf, &'static str> {
    if !plain_dir(dir) || source.parent() != Some(dir) {
        return Err("Outside Downloads");
    }
    let name = source.file_name().and_then(|n| n.to_str()).ok_or("Invalid name")?;
    if !eligible_name(name) {
        return Err("Invalid name");
    }
    let before = plain_file(source).ok_or("File unavailable")?;
    // The panel or a queued notification can outlive the file that was shown.
    if before.len() != bytes || before.modified().ok() != Some(modified) {
        return Err("File changed");
    }
    let category = category(name);
    let target_dir = dir.join(category.folder());
    if !target_dir.exists() {
        fs::create_dir(&target_dir).map_err(|_| "Cannot create folder")?;
    }
    if !plain_dir(&target_dir) {
        return Err("Unsafe folder");
    }
    let target = target_dir.join(name);
    if target.exists() {
        return Err("Name already exists");
    }
    let after = plain_file(source).ok_or("File unavailable")?;
    if before.len() != after.len() || before.modified().ok() != after.modified().ok() {
        return Err("File changed");
    }
    unsafe { MoveFileW(&HSTRING::from(source.as_os_str()), &HSTRING::from(target.as_os_str())) }.map_err(|_| "Could not move file")?;
    Ok(target)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Download {
    pub path: String,
    pub bytes: u64,
    pub modified: SystemTime,
}

/// Names that changed: what happened, and to which.
fn changes(b: &[u8]) -> Vec<(FILE_ACTION, String)> {
    let word = |at: usize| Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let (mut at, mut out) = (0, vec![]);
    while let (Some(next), Some(action), Some(len)) = (word(at), word(at + 4), word(at + 8)) {
        let Some(name) = b.get(at + 12..at + 12 + len as usize) else { break };
        out.push((FILE_ACTION(action), String::from_utf16_lossy(&name.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>())));
        if next == 0 {
            break;
        }
        at += next as usize;
    }
    out
}

/// Which watch is the present one. Those before it end with the next change they hear of.
static WATCH: AtomicU32 = AtomicU32::new(0);
pub fn stop() {
    WATCH.fetch_add(1, Relaxed);
}
/// Sleeps until a name in the folder changes.
pub fn watch(post: Post<Download>) {
    watch_in(|| crate::apps::known_dir(&FOLDERID_Downloads), post);
}
fn watch_in(directory: impl FnOnce() -> Option<PathBuf> + Send + 'static, post: Post<Download>) {
    let me = WATCH.fetch_add(1, Relaxed) + 1;
    crate::util::thread("downloads", move || {
        let Some(dir) = directory() else { return };
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        let Ok(folder) = (unsafe { CreateFileW(&HSTRING::from(dir.as_os_str()), FILE_LIST_DIRECTORY.0, share, None, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, None) }) else { return };
        // Windows wants it aligned like this.
        let mut buffer = vec![0u32; 4096];
        let mut from = String::new();
        while WATCH.load(Relaxed) == me {
            let mut n = 0;
            let r = unsafe { ReadDirectoryChangesW(folder, buffer.as_mut_ptr().cast(), size_of_val(&buffer[..]) as u32, false, FILE_NOTIFY_CHANGE_FILE_NAME, Some(&mut n), None, None) };
            if r.is_err() || WATCH.load(Relaxed) != me {
                break;
            }
            let bytes: Vec<u8> = buffer.iter().flat_map(|w| w.to_le_bytes()).take(n as usize).collect();
            if n == 0 {
                from.clear();
            }
            for (action, name) in changes(&bytes) {
                match action {
                    FILE_ACTION_RENAMED_OLD_NAME => from = name,
                    FILE_ACTION_RENAMED_NEW_NAME if complete(&std::mem::take(&mut from), &name) => {
                        let path = dir.join(name);
                        if let Some(m) = plain_file(&path) {
                            let (Some(name), Ok(modified)) = (path.to_str(), m.modified()) else { continue };
                            post(Download { path: name.to_owned(), bytes: m.len(), modified });
                        }
                    }
                    _ => from.clear(),
                }
            }
        }
        unsafe {
            let _ = CloseHandle(folder);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn categories_are_stable_and_case_insensitive() {
        assert_eq!(category("Photo.JPEG"), Category::Images);
        assert_eq!(category("draft.PDF"), Category::Documents);
        assert_eq!(category("bundle.7Z"), Category::Archives);
        assert_eq!(category("setup.EXE"), Category::Programs);
        assert_eq!(category("plain"), Category::Other);
    }
    #[test]
    fn sorts_only_direct_files_without_overwriting() {
        let root = std::env::temp_dir().join(format!("smooth-downloads-test-{}-{}", std::process::id(), SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        let source = root.join("Rivage.JPG");
        fs::write(&source, b"sample").unwrap();
        let outside = root.join("nested");
        fs::create_dir(&outside).unwrap();
        let nested = outside.join("secret.pdf");
        fs::write(&nested, b"untouched").unwrap();
        fs::write(root.join("Unconfirmed.crdownload"), b"partial").unwrap();
        let files = scan(&root, SystemTime::now());
        assert_eq!(files.len(), 1);
        let original = &files[0];
        assert_eq!(sort_in(&root, &nested, original.bytes, original.modified), Err("Outside Downloads"));
        assert_eq!(sort_in(&root, &source, original.bytes + 1, original.modified), Err("File changed"));
        assert_eq!(sort_in(&root, &source, original.bytes, SystemTime::UNIX_EPOCH), Err("File changed"));
        assert!(!root.join("Images").exists());
        let dest = sort_in(&root, &source, original.bytes, original.modified).unwrap();
        assert_eq!(dest, root.join("Images").join("Rivage.JPG"));
        assert_eq!(fs::read(&dest).unwrap(), b"sample");
        fs::write(&source, b"replacement").unwrap();
        assert_eq!(sort_in(&root, &source, original.bytes, original.modified), Err("File changed"));
        let new = fs::metadata(&source).unwrap();
        assert_eq!(sort_in(&root, &source, new.len(), new.modified().unwrap()), Err("Name already exists"));
        assert_eq!(fs::read(&source).unwrap(), b"replacement");
        assert_eq!(fs::read(&dest).unwrap(), b"sample");
        fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn windows_reports_a_finished_browser_download_for_sorting() {
        use std::sync::{mpsc, Arc};
        let root = std::env::temp_dir().join(format!("smooth-downloads-watch-{}-{}", std::process::id(), SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        let dir = root.clone();
        let (send, receive) = mpsc::channel();
        watch_in(
            move || Some(dir),
            Arc::new(move |d| {
                stop();
                let _ = send.send(d);
            }),
        );
        // The worker opens the directory asynchronously. Each attempt uses a new file.
        let event = (0..30).find_map(|i| {
            let temp = root.join(format!("été-{i}.pdf.crdownload"));
            fs::write(&temp, b"example").unwrap();
            fs::rename(&temp, temp.with_extension("")).unwrap();
            receive.recv_timeout(Duration::from_millis(100)).ok()
        });
        // Wait for the worker to release its handle, including on a slow machine.
        if event.is_none() {
            stop();
            fs::write(root.join("wake.tmp"), b"").unwrap();
        }
        assert_eq!(receive.recv_timeout(Duration::from_secs(5)), Err(mpsc::RecvTimeoutError::Disconnected));
        let event = event.expect("Windows should report the completed rename");
        let path = Path::new(&event.path);
        assert_eq!(path.parent(), Some(root.as_path()));
        assert_eq!(path.extension().unwrap(), "pdf");
        let moved = sort_in(&root, path, event.bytes, event.modified).unwrap();
        assert_eq!(moved.parent().unwrap(), root.join("Documents"));
        assert_eq!(fs::read(moved).unwrap(), b"example");
        fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn renamed_browser_file_is_sorted_only_after_completion() {
        let root = std::env::temp_dir().join(format!("smooth-downloads-rename-{}-{}", std::process::id(), SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        let partial = root.join("report.pdf.crdownload");
        let final_file = root.join("report.pdf");
        fs::write(&partial, b"complete report").unwrap();
        assert_eq!(partials_in(&root, SystemTime::now()), [Partial { name: "report.pdf".into(), bytes: 15 }]);
        assert!(partials_in(&root, SystemTime::now() + Duration::from_secs(190)).is_empty());
        assert!(scan(&root, SystemTime::now()).is_empty());
        assert!(complete("report.pdf.crdownload", "report.pdf"));
        fs::rename(&partial, &final_file).unwrap();
        assert!(partials_in(&root, SystemTime::now()).is_empty());
        let shown = scan(&root, SystemTime::now());
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].name, "report.pdf");
        let moved = sort_in(&root, &final_file, shown[0].bytes, shown[0].modified).unwrap();
        assert_eq!(moved, root.join("Documents").join("report.pdf"));
        assert_eq!(fs::read(moved).unwrap(), b"complete report");
        fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn hidden_temporary_and_changed_files_are_not_moved() {
        let root = std::env::temp_dir().join(format!("smooth-downloads-exclusions-{}-{}", std::process::id(), SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        let hidden = root.join("private.pdf");
        let dot = root.join(".private.pdf");
        let temporary = root.join("pending.part");
        let changed = root.join("changed.pdf");
        for path in [&hidden, &dot, &temporary, &changed] {
            fs::write(path, b"one").unwrap();
        }
        unsafe { SetFileAttributesW(&HSTRING::from(hidden.as_os_str()), FILE_ATTRIBUTE_HIDDEN) }.unwrap();
        let shown = scan(&root, SystemTime::now());
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].name, "changed.pdf");
        for path in [&hidden, &dot, &temporary] {
            let m = fs::metadata(path).unwrap();
            assert!(sort_in(&root, path, m.len(), m.modified().unwrap()).is_err());
            assert!(path.exists());
        }
        let old = &shown[0];
        fs::write(&changed, b"two longer").unwrap();
        assert_eq!(sort_in(&root, &changed, old.bytes, old.modified), Err("File changed"));
        let current = fs::metadata(&changed).unwrap();
        fs::OpenOptions::new().write(true).open(&changed).unwrap().set_modified(SystemTime::now() - Duration::from_secs(3600)).unwrap();
        assert_eq!(sort_in(&root, &changed, current.len(), current.modified().unwrap()), Err("File changed"));
        assert!(!root.join("Documents").exists());
        fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn multiple_files_continue_after_a_collision() {
        let root = std::env::temp_dir().join(format!("smooth-downloads-multi-{}-{}", std::process::id(), SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("Documents")).unwrap();
        fs::write(root.join("Documents").join("a.pdf"), b"original").unwrap();
        fs::write(root.join("a.pdf"), b"new").unwrap();
        fs::write(root.join("b.zip"), b"archive").unwrap();
        let selected = scan(&root, SystemTime::now());
        assert_eq!(selected.len(), 2);
        let results: Vec<_> = selected.iter().map(|file| sort_in(&root, Path::new(&file.path), file.bytes, file.modified)).collect();
        assert_eq!(results.iter().filter(|result| result.is_ok()).count(), 1);
        assert!(results.contains(&Err("Name already exists")));
        assert_eq!(fs::read(root.join("Documents").join("a.pdf")).unwrap(), b"original");
        assert_eq!(fs::read(root.join("a.pdf")).unwrap(), b"new");
        assert_eq!(fs::read(root.join("Archives").join("b.zip")).unwrap(), b"archive");
        fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn reads_what_windows_writes_down() {
        let entry = |next: u32, action: u32, name: &str| {
            let name: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
            [&next.to_le_bytes()[..], &action.to_le_bytes(), &(name.len() as u32).to_le_bytes(), &name].concat()
        };
        let two = [entry(16, 4, "ab"), entry(0, 5, "ż.pdf")].concat();
        assert_eq!(changes(&two), [(FILE_ACTION_RENAMED_OLD_NAME, "ab".into()), (FILE_ACTION_RENAMED_NEW_NAME, "ż.pdf".into())]);
        assert!(changes(&[]).is_empty() && changes(&two[..9]).is_empty());
        assert_eq!(changes(&two[..20]).len(), 1, "cut off in the middle");
    }
}
