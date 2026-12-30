//! Mouse pointers: the sets that Windows has, and those somebody downloaded as a folder. What was there before is kept.
use serde::{Deserialize, Serialize};
use smooth_platform::image::{self, Pixels};
use smooth_platform::util::*;
use smooth_platform::Post;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use windows::core::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const NOW: &str = r"Control Panel\Cursors";
const SETS: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Control Panel\Cursors\Schemes";
/// The pointers of Windows in the order of its sets, what `.inf` files call them, and words in the names of files.
const ROLES: [(&str, &[&str], &[&str]); 17] = [
    ("Arrow", &["pointer", "arrow", "normal"], &["normal", "arrow", "pointer", "default", "left ptr"]),
    ("Help", &["help"], &["help", "question"]),
    ("AppStarting", &["work", "working", "background"], &["working", "background", "appstarting", "progress", "work"]),
    ("Wait", &["busy", "wait"], &["busy", "wait", "loading"]),
    ("Crosshair", &["cross", "precision"], &["precision", "cross"]),
    ("IBeam", &["text", "ibeam", "beam"], &["text", "beam", "ibeam"]),
    ("NWPen", &["hand", "handwriting", "pen"], &["handwriting", "pen", "pencil"]),
    ("No", &["unavailable", "unavailiable", "no"], &["unavailable", "unavailiable", "forbidden", "not allowed", "no"]),
    ("SizeNS", &["vert", "ns"], &["vertical", "vert", "ns", "ver"]),
    ("SizeWE", &["horz", "we", "ew"], &["horizontal", "horz", "we", "ew", "hor"]),
    ("SizeNWSE", &["dgn1", "nwse"], &["diagonal1", "diagonal 1", "dgn1", "nwse"]),
    ("SizeNESW", &["dgn2", "nesw"], &["diagonal2", "diagonal 2", "dgn2", "nesw"]),
    ("SizeAll", &["move"], &["move", "sizeall", "all"]),
    ("UpArrow", &["alternate", "up"], &["alternate", "alt", "up"]),
    ("Hand", &["link"], &["link", "hand"]),
    ("Pin", &["pin", "loc", "location"], &["location", "pin"]),
    ("Person", &["person"], &["person"]),
];

/// The files of a set, by the names of Windows. One that is not there is the one Windows draws by itself.
pub type Files = BTreeMap<String, String>;
#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    pub name: String,
    pub files: Files,
    /// Somebody added it here.
    pub added: bool,
}
/// Everything about the pointers as Windows has it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Before {
    pub name: String,
    pub files: Files,
    source: Option<u32>,
    /// Windows has not even a place for these.
    absent: Vec<String>,
}
pub fn now() -> Before {
    let files = ROLES.iter().filter_map(|r| Some((r.0.to_string(), reg_text(HKEY_CURRENT_USER, NOW, r.0).filter(|f| !f.is_empty())?))).collect();
    let absent = ROLES.iter().filter(|r| reg_text(HKEY_CURRENT_USER, NOW, r.0).is_none()).map(|r| r.0.to_string()).collect();
    Before { name: reg_text(HKEY_CURRENT_USER, NOW, "").unwrap_or_default(), files, source: reg_u32(HKEY_CURRENT_USER, NOW, "Scheme Source"), absent }
}
fn expand(s: &str) -> String {
    let (from, mut to) = (HSTRING::from(s), [0u16; 1024]);
    let n = unsafe { ExpandEnvironmentStringsW(&from, Some(&mut to)) } as usize;
    if n == 0 || n > to.len() {
        return s.into();
    }
    String::from_utf16_lossy(&to[..n - 1])
}
/// A set as Windows writes it: the files in their order, with commas between them.
fn read(name: &str, line: &str) -> Set {
    let files = ROLES.iter().zip(line.split(',')).filter(|(_, f)| !f.trim().is_empty()).map(|(r, f)| (r.0.to_string(), expand(f.trim()))).collect();
    // One of Windows itself has a bracket too many.
    let name = if name.contains('(') { name } else { name.trim_end_matches(')') };
    Set { name: name.into(), files, added: false }
}
fn values(root: HKEY) -> Vec<(String, String)> {
    let mut out = vec![];
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(SETS), None, KEY_READ, &mut k).is_err() {
            return out;
        }
        for i in 0.. {
            let (mut name, mut n) = ([0u16; 256], 256);
            if RegEnumValueW(k, i, Some(PWSTR(name.as_mut_ptr())), &mut n, None, None, None, None).is_err() {
                break;
            }
            let name = String::from_utf16_lossy(&name[..n as usize]);
            if let Some(v) = reg_text(root, SETS, &name) {
                out.push((name, v));
            }
        }
        let _ = RegCloseKey(k);
    }
    out
}

fn home() -> PathBuf {
    data_dir().join("cursors")
}
fn is_pointer(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("cur") || e.eq_ignore_ascii_case("ani"))
}
/// The words of a file's name, in small letters.
fn words(file: &str) -> String {
    let stem = file.rsplit_once('.').map_or(file, |s| s.0).to_lowercase();
    stem.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}
/// Which file is which pointer: as the `.inf` file of the set says, else by their names.
fn sort_out(inf: Option<&str>, files: &[String]) -> Files {
    let mut out = Files::new();
    let there = |f: &str| files.iter().find(|x| x.eq_ignore_ascii_case(f)).cloned();
    for l in inf.unwrap_or_default().lines() {
        let Some((k, v)) = l.split_once('=') else { continue };
        let (k, v) = (k.trim().to_lowercase(), v.trim().trim_matches('"'));
        if let (Some(r), Some(f)) = (ROLES.iter().find(|r| r.1.contains(&k.as_str())), there(v.rsplit('\\').next().unwrap_or(v))) {
            out.entry(r.0.into()).or_insert(f);
        }
    }
    // The first words mean the most, and a file is one pointer only.
    for nth in 0..5 {
        for r in &ROLES {
            let Some(w) = r.2.get(nth) else { continue };
            if out.contains_key(r.0) {
                continue;
            }
            let fits = |f: &&String| !out.values().any(|o| o == *f) && format!(" {} ", words(f)).contains(&format!(" {w} "));
            if let Some(f) = files.iter().find(fits) {
                out.insert(r.0.into(), f.clone());
            }
        }
    }
    out
}
/// The text of a file, whichever way it was written.
fn text(p: &Path) -> Option<String> {
    let b = std::fs::read(p).ok().filter(|b| b.len() < 1 << 20)?;
    Some(match b.as_slice() {
        [0xff, 0xfe, rest @ ..] => String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>()),
        b => String::from_utf8_lossy(b).into_owned(),
    })
}
fn of_folder(dir: &Path) -> Option<Set> {
    let all: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_file()).take(300).collect();
    let mut names: Vec<String> = all.iter().filter(|p| is_pointer(p)).filter_map(|p| Some(p.file_name()?.to_str()?.to_string())).collect();
    names.sort();
    let inf = all.iter().find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("inf"))).and_then(|p| text(p));
    let files = sort_out(inf.as_deref(), &names);
    let full = |f: String| dir.join(f).to_string_lossy().into_owned();
    // Without an arrow it is no set.
    files.contains_key("Arrow").then(|| Set {
        name: dir.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned()),
        files: files.into_iter().map(|(k, f)| (k, full(f))).collect(),
        added: true,
    })
}
/// Those that were added first, then those of Windows. Slow.
pub fn sets() -> Vec<Set> {
    let own = std::fs::read_dir(home()).into_iter().flatten().flatten().filter_map(|e| of_folder(&e.path()));
    let windows = [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE].into_iter().flat_map(values).map(|(n, l)| read(&n, &l));
    let mut all: Vec<Set> = own.chain(windows).collect();
    all.retain(|s| s.files.contains_key("Arrow"));
    all
}

/// What has come of something.
pub enum News {
    Sets(Vec<Set>, Before),
    /// That is no set of pointers.
    NoSet,
}
fn write(name: &str, files: &Files, source: Option<u32>, absent: &[String]) {
    for r in &ROLES {
        // Without a file Windows draws it by itself.
        match files.get(r.0) {
            None if absent.iter().any(|a| a == r.0) => reg_delete(HKEY_CURRENT_USER, NOW, r.0),
            f => _ = reg_set_text(HKEY_CURRENT_USER, NOW, r.0, f.map_or("", |f| f)),
        }
    }
    let _ = reg_set_text(HKEY_CURRENT_USER, NOW, "", name);
    match source {
        Some(s) => _ = reg_set_u32(HKEY_CURRENT_USER, NOW, "Scheme Source", s),
        None => reg_delete(HKEY_CURRENT_USER, NOW, "Scheme Source"),
    }
    let _ = unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, None, SPIF_SENDCHANGE) };
}
pub fn look(post: Post<News>) {
    thread("cursors", move || post(News::Sets(sets(), now())));
}
pub fn wear(post: Post<News>, s: Set) {
    thread("cursors", move || {
        write(&s.name, &s.files, Some(if s.added { 1 } else { 2 }), &[]);
        post(News::Sets(sets(), now()));
    });
}
pub fn back(post: Post<News>, b: Before) {
    thread("cursors", move || {
        write(&b.name, &b.files, b.source, &b.absent);
        post(News::Sets(sets(), now()));
    });
}
fn ask() -> Result<PathBuf> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
        d.SetOptions(d.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
        d.Show(None)?;
        Ok(take(d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?).into())
    }
}
/// The folder with the pointers, which may be one further in. Archives have it like that.
fn find(dir: &Path) -> Option<Set> {
    of_folder(dir).or_else(|| std::fs::read_dir(dir).ok()?.flatten().filter(|e| e.path().is_dir()).take(50).find_map(|e| of_folder(&e.path())))
}
/// Ask for a folder with pointers, and copy them, as the folder may be gone tomorrow.
pub fn add(post: Post<News>) {
    let work = move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if let Ok(dir) = ask() {
            let copy = |s: Set| -> std::io::Result<()> {
                let to = home().join(&s.name);
                std::fs::create_dir_all(&to)?;
                for f in s.files.values().map(Path::new) {
                    std::fs::copy(f, to.join(f.file_name().unwrap_or_default()))?;
                }
                // What says which is which goes along, under the names Windows has for them.
                let lines: String = s.files.iter().filter_map(|(k, f)| Some(format!("{}={}\r\n", ROLES.iter().find(|r| r.0 == k)?.1[0], Path::new(f).file_name()?.to_str()?))).collect();
                std::fs::write(to.join("set.inf"), lines)
            };
            let done = find(&dir).is_some_and(|s| copy(s).is_ok());
            post(if done { News::Sets(sets(), now()) } else { News::NoSet });
        }
        CoUninitialize();
    };
    let _ = std::thread::Builder::new().name("cursors".into()).spawn(work);
}
/// What a pointer looks like. Slow.
pub fn picture(file: &str) -> Option<Pixels> {
    unsafe {
        let h = LoadImageW(None, &HSTRING::from(file), IMAGE_CURSOR, 48, 48, LR_LOADFROMFILE).ok()?;
        let p = image::from_hicon(HICON(h.0));
        let _ = DestroyCursor(HCURSOR(h.0));
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_of_windows_is_read_in_its_order() {
        let s = read("Windows Aero XL)", r"C:\a\arrow.cur,C:\a\help.cur,,C:\a\busy.ani");
        assert_eq!(s.name, "Windows Aero XL");
        assert_eq!(s.files.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect::<Vec<_>>(), [("Arrow", r"C:\a\arrow.cur"), ("Help", r"C:\a\help.cur"), ("Wait", r"C:\a\busy.ani")]);
    }
    #[test]
    fn files_are_told_apart_by_their_names() {
        let names = [
            "Normal Select.cur",
            "Link Select.cur",
            "Handwriting.cur",
            "Text Select.cur",
            "Working in Background.ani",
            "Busy.ani",
            "Vertical Resize.cur",
            "Diagonal Resize 1.cur",
            "Unavailable.cur",
            "Move.cur",
        ];
        let f = sort_out(None, &names.map(String::from));
        for (role, file) in [
            ("Arrow", names[0]),
            ("Hand", names[1]),
            ("NWPen", names[2]),
            ("IBeam", names[3]),
            ("AppStarting", names[4]),
            ("Wait", names[5]),
            ("SizeNS", names[6]),
            ("No", names[8]),
            ("SizeAll", names[9]),
        ] {
            assert_eq!(f.get(role).map(String::as_str), Some(file), "{role}");
        }
        let short = sort_out(None, &["arrow.cur", "aero_link.cur", "no.cur"].map(String::from));
        assert_eq!((short["Arrow"].as_str(), short["Hand"].as_str(), short["No"].as_str(), short.len()), ("arrow.cur", "aero_link.cur", "no.cur", 3));
    }
    #[test]
    fn the_inf_file_knows_better() {
        let inf = "[Strings]\r\npointer\t= \"01.cur\"\r\nlink = \"02.cur\"\r\nhelp=missing.cur\r\n";
        let f = sort_out(Some(inf), &["01.cur", "02.cur"].map(String::from));
        assert_eq!((f["Arrow"].as_str(), f["Hand"].as_str(), f.len()), ("01.cur", "02.cur", 2));
    }
    #[test]
    fn this_windows_has_some() {
        let all = sets();
        assert!(all.iter().any(|s| Path::new(&s.files["Arrow"]).is_file()), "{all:?}");
        let f = &all.iter().find(|s| Path::new(&s.files["Arrow"]).is_file()).unwrap().files["Arrow"];
        assert!(picture(f).is_some_and(|p| p.bgra.iter().any(|b| *b != 0)));
    }
}
