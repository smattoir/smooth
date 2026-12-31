//! The wallpapers of whoever has Wallpaper Engine: those that are installed can be found and chosen like all others. They stay
//! where they are, nothing is copied, and it is Wallpaper Engine that shows them. It is told which one through the command line
//! its makers describe for that (`-control`, https://help.wallpaperengine.io). Its settings are read and never written.
use super::sources::Picture;
use super::{words, Trouble};
use crate::convert::office::processes;
use serde_json::Value;
use smooth_platform::util;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

const APP: &str = "431960";
const EXES: [&str; 2] = ["wallpaper64.exe", "wallpaper32.exe"];
/// The names of its wallpapers here begin with it.
pub const OURS: &str = "we-";
/// It takes so long until it can be started by Steam, and then until it listens.
const START: Duration = Duration::from_secs(90);
const LISTENS: Duration = Duration::from_secs(12);

pub struct Engine {
    root: PathBuf,
    /// What was subscribed to, in folders called by numbers.
    workshop: PathBuf,
}

/// A file of Valve made flat: `("libraryfolders/1/path", r"D:\Games")`, with keys in small letters.
fn flat(text: &str) -> Vec<(String, String)> {
    let (mut out, mut blocks, mut key) = (vec![], Vec::<String>::new(), None::<String>);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                let mut word = String::new();
                while let Some(c) = chars.next().filter(|c| *c != '"') {
                    word.push(if c == '\\' { chars.next().unwrap_or(c) } else { c });
                }
                match key.take() {
                    Some(key) => out.push((blocks.iter().chain([&key]).map(String::as_str).collect::<Vec<_>>().join("/"), word)),
                    None => key = Some(word.to_lowercase()),
                }
            }
            '{' => blocks.push(key.take().unwrap_or_default()),
            '}' => drop(blocks.pop()),
            '/' if chars.peek() == Some(&'/') => drop(chars.by_ref().find(|c| *c == '\n')),
            _ => {}
        }
    }
    out
}
/// A file in that folder. The name comes from a stranger, so it may not lead anywhere else.
fn inside(folder: &Path, name: &str) -> Option<PathBuf> {
    let within = !name.is_empty() && !name.contains(':') && Path::new(name).components().all(|c| matches!(c, Component::Normal(_)));
    within.then(|| folder.join(name))
}
/// UTF-8 with or without a mark. A wrong byte costs only itself.
fn json(file: &Path, most: u64) -> Option<Value> {
    let mut b = vec![];
    std::fs::File::open(file).ok()?.take(most).read_to_end(&mut b).ok()?;
    let b = b.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&b);
    serde_json::from_str(&String::from_utf8_lossy(b)).ok()
}

/// One that can be shown to everybody, or nothing. `ours`: it came with Wallpaper Engine, which does not say for whom those are.
fn read(folder: &Path, v: &Value) -> Option<(Picture, PathBuf)> {
    let word = |k: &str| v[k].as_str().unwrap_or_default().trim();
    let is = |k: &str| word(k).to_ascii_lowercase();
    // A preset has nothing to show by itself, and programs are no wallpapers.
    let known = matches!(is("type").as_str(), "scene" | "video" | "web");
    let harmless = matches!(is("contentrating").as_str(), "everyone" | "") && matches!(is("ratingsex").as_str(), "none" | "") && matches!(is("ratingviolence").as_str(), "none" | "");
    let whole = folder.join("scene.pkg").is_file() || inside(folder, word("file")).is_some_and(|f| f.is_file());
    if !known || !harmless || !whole {
        return None;
    }
    let name = folder.file_name()?.to_str()?;
    let small = inside(folder, word("preview")).filter(|p| p.is_file())?;
    // Its number is a page in the workshop.
    let page = if name.bytes().all(|b| b.is_ascii_digit()) { format!("https://steamcommunity.com/sharedfiles/filedetails/?id={name}") } else { String::new() };
    let title = if word("title").is_empty() { name } else { word("title") };
    let id = format!("{OURS}{name}");
    super::sources::plain(&id).then(|| (Picture { id, title: title.chars().take(120).collect(), by: String::new(), page, ..Default::default() }, small))
}

impl Engine {
    pub fn find() -> Option<Engine> {
        let steam = util::reg_text(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath").or_else(|| util::reg_text(HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"));
        steam.and_then(|s| Self::in_steam(Path::new(&s))).or_else(|| Self::at(Path::new(&util::reg_text(HKEY_CURRENT_USER, r"Software\WallpaperEngine", "installPath")?).parent()?))
    }
    fn in_steam(steam: &Path) -> Option<Engine> {
        let list = std::fs::read_to_string(steam.join(r"steamapps\libraryfolders.vdf")).ok()?;
        let libraries = flat(&list).into_iter().filter(|(k, _)| k.starts_with("libraryfolders/") && k.ends_with("/path")).map(|(_, p)| PathBuf::from(p));
        libraries.into_iter().find_map(|l| {
            let apps = l.join("steamapps");
            // That it is installed says only this file.
            let about = std::fs::read_to_string(apps.join(format!("appmanifest_{APP}.acf"))).ok()?;
            let (_, folder) = flat(&about).into_iter().find(|(k, _)| k == "appstate/installdir")?;
            Self::at(&inside(&apps.join("common"), &folder)?)
        })
    }
    fn at(root: &Path) -> Option<Engine> {
        let workshop = root.parent()?.parent()?.join(r"workshop\content").join(APP);
        EXES.iter().any(|e| root.join(e).is_file()).then(|| Engine { root: root.into(), workshop })
    }
    fn folders(&self) -> [PathBuf; 3] {
        [self.root.join(r"projects\myprojects"), self.workshop.clone(), self.root.join(r"projects\defaultprojects")]
    }
    /// All that can be shown, the newest first, each with its small picture.
    pub fn all(&self) -> Vec<(Picture, PathBuf)> {
        let mut all: Vec<_> = self.folders().iter().flat_map(|f| std::fs::read_dir(f).into_iter().flatten().flatten()).collect();
        all.sort_by_cached_key(|e| std::cmp::Reverse(e.metadata().and_then(|m| m.created()).ok()));
        all.iter().filter_map(|e| read(&e.path(), &json(&e.path().join("project.json"), 4 << 20)?)).collect()
    }
    fn project(&self, id: &str) -> Option<PathBuf> {
        let name = id.strip_prefix(OURS).filter(|_| super::sources::plain(id))?;
        self.folders().iter().map(|f| f.join(name).join("project.json")).find(|p| p.is_file())
    }
    /// The program that shows wallpapers now.
    fn running(&self) -> Option<PathBuf> {
        let all = processes();
        EXES.iter().find(|e| all.iter().any(|p| p.2.eq_ignore_ascii_case(e))).map(|e| self.root.join(e))
    }
    /// What it shows: the screens as it calls them, and the files. Where one is on all screens, only one of them is named.
    fn shown(&self) -> Vec<(String, String)> {
        let Some(v) = std::env::var("USERNAME").ok().zip(json(&self.root.join("config.json"), 64 << 20)) else { return vec![] };
        shown(&v.1[&v.0])
    }
    fn tell(&self, exe: &Path, order: &str) -> Result<(), Trouble> {
        util::run(&exe.to_string_lossy(), order, false).then_some(()).ok_or(Trouble::NotSet)
    }
    /// Put one up. `start`: somebody has clicked on it, so Wallpaper Engine may be started for it. Returns what was there before.
    pub fn show(&self, id: &str, start: bool) -> Result<Vec<(String, String)>, Trouble> {
        let file = self.project(id).ok_or(Trouble::NotSet)?;
        self.show_file(&file, start)
    }
    pub(super) fn show_file(&self, file: &Path, start: bool) -> Result<Vec<(String, String)>, Trouble> {
        // Asked while it is not there, the program that asks would stay and be it.
        let exe = match self.running() {
            Some(e) => e,
            None if start => self.start()?,
            None => return Err(Trouble::Offline),
        };
        let before = self.shown();
        self.open(&exe, file, &before)?;
        Ok(before)
    }
    fn open(&self, exe: &Path, file: &Path, before: &[(String, String)]) -> Result<(), Trouble> {
        let mut places: Vec<Option<&str>> = before.iter().map(|b| Some(b.0.as_str())).collect();
        if places.is_empty() {
            places.push(None);
        }
        for at in places {
            self.tell(exe, &opens(&file.to_string_lossy(), at).ok_or(Trouble::NotSet)?)?;
        }
        Ok(())
    }
    fn start(&self) -> Result<PathBuf, Trouble> {
        util::open(&format!("steam://rungameid/{APP}"));
        let begun = Instant::now();
        while begun.elapsed() < START {
            std::thread::sleep(Duration::from_millis(500));
            if let Some(e) = self.running() {
                std::thread::sleep(LISTENS);
                return Ok(e);
            }
        }
        Err(Trouble::EngineOff)
    }
    /// Out of the way of a picture that Windows shows. Returns what was there.
    pub fn leave(&self) -> Vec<(String, String)> {
        let Some(exe) = self.running() else { return vec![] };
        let before = self.shown();
        if !before.is_empty() {
            let _ = self.tell(&exe, "-control closeWallpaper");
        }
        before
    }
    /// What was there before, on the screens it was on.
    pub fn back(&self, before: &[(String, String)]) {
        let Some(exe) = self.running().filter(|_| !before.is_empty()) else { return };
        for (at, file) in before.iter().filter(|b| Path::new(&b.1).is_file()) {
            if let Some(o) = opens(&whole(file), Some(at)) {
                let _ = self.tell(&exe, &o);
            }
        }
    }
}
/// A scene is opened by what describes it.
fn whole(file: &str) -> String {
    let p = Path::new(file);
    let about = p.with_file_name("project.json");
    if p.extension().is_some_and(|e| e == "pkg") && about.is_file() {
        about.to_string_lossy().into_owned()
    } else {
        file.replace('/', "\\")
    }
}
/// The order to open a file. There is no way known to write a quotation mark in it, so that is refused.
fn opens(file: &str, at: Option<&str>) -> Option<String> {
    let plain = |t: &str| !t.is_empty() && !t.ends_with('\\') && !t.contains(|c: char| c == '"' || c.is_control());
    let place = at.map_or(String::new(), |a| format!(" -location \"{a}\""));
    (plain(file) && at.is_none_or(plain)).then(|| format!("-control openWallpaper -file \"{file}\"{place}"))
}
fn shown(user: &Value) -> Vec<(String, String)> {
    let all = user["general"]["wallpaperconfig"]["selectedwallpapers"].as_object();
    all.into_iter().flatten().filter_map(|(at, w)| Some((at.clone(), w["file"].as_str().filter(|f| !f.is_empty())?.to_string()))).collect()
}

/// Those whose names have all the words, typed or in English.
pub fn matching(all: Vec<(Picture, PathBuf)>, typed: &str, english: &str) -> Vec<(Picture, PathBuf)> {
    let has = |title: &str, q: &str| !q.is_empty() && q.split(' ').all(|w| title.split(' ').any(|t| if w.len() < 3 { t == w } else { t.starts_with(w) }));
    all.into_iter()
        .filter(|(p, _)| {
            let t = words::plain(&p.title);
            has(&t, typed) || has(&t, english)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn libraries_of_steam_are_read() {
        let got = flat("\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Steam\"\n\t\t// a remark\n\t\t\"apps\" { \"431960\" \"1\" }\n\t}\n\t\"1\" { \"Path\" \"D:\\\\Games\" }");
        assert_eq!(got[0], ("libraryfolders/0/path".into(), r"C:\Steam".into()));
        assert_eq!(got[2], ("libraryfolders/1/path".into(), r"D:\Games".into()));
    }
    #[test]
    fn only_what_everybody_may_see_and_can_be_shown() {
        let d = std::env::temp_dir().join(format!("smooth-engine-{}", std::process::id())).join("123456");
        std::fs::create_dir_all(&d).unwrap();
        for f in ["preview.jpg", "a.mp4"] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        let one = |v: Value| read(&d, &v);
        let good = json!({ "type": "Video", "file": "a.mp4", "preview": "preview.jpg", "title": " One Piece ", "contentrating": "Everyone" });
        let (p, small) = one(good.clone()).unwrap();
        assert_eq!((p.id.as_str(), p.title.as_str(), p.page.as_str()), ("we-123456", "One Piece", "https://steamcommunity.com/sharedfiles/filedetails/?id=123456"));
        assert_eq!(small, d.join("preview.jpg"));
        for (key, bad) in
            [("contentrating", "Mature"), ("contentrating", "Questionable"), ("ratingsex", "mild"), ("type", "application"), ("file", "../a.mp4"), ("file", "gone.mp4"), ("preview", r"C:\x.jpg")]
        {
            let mut v = good.clone();
            v[key] = bad.into();
            assert!(one(v).is_none(), "{key} {bad}");
        }
        std::fs::remove_dir_all(d.parent().unwrap()).unwrap();
    }
    #[test]
    fn orders_are_written_as_its_makers_say() {
        assert_eq!(opens(r"D:\a b\project.json", Some("Monitor1")).unwrap(), r#"-control openWallpaper -file "D:\a b\project.json" -location "Monitor1""#);
        assert_eq!(opens(r"D:\a\project.json", None).unwrap(), r#"-control openWallpaper -file "D:\a\project.json""#);
        assert!(opens("D:\\a\" -x", None).is_none() && opens(r"D:\a", Some("a\"b")).is_none());
        let user = json!({ "general": { "wallpaperconfig": { "layout": 2, "selectedwallpapers": { "Monitor0": { "file": "D:/1/scene.pkg" }, "Monitor1": { "file": null } } } } });
        assert_eq!(shown(&user), [("Monitor0".to_string(), "D:/1/scene.pkg".to_string())]);
    }
    #[test]
    fn they_are_found_by_their_names() {
        let all: Vec<_> = ["One Piece - Luffy", "4K Aurora Lake", "KC Neon"].iter().map(|t| (Picture { title: t.to_string(), ..Default::default() }, PathBuf::new())).collect();
        let find = |t: &str, e: &str| matching(all.clone(), t, e).into_iter().map(|p| p.0.title).collect::<Vec<_>>();
        assert_eq!(find("one piece", "one piece"), ["One Piece - Luffy"]);
        assert_eq!(find("lac", "lake"), ["4K Aurora Lake"]);
        assert!(find("mer", "sea").is_empty());
    }
    /// By hand, on a computer that has it: what is found. Nothing is changed.
    #[test]
    #[ignore]
    fn what_is_installed_here() {
        let e = Engine::find().expect("Wallpaper Engine is here");
        let t = Instant::now();
        let all = e.all();
        println!("{} in {:?}, running: {:?}, shows {} places", all.len(), t.elapsed(), e.running().is_some(), e.shown().len());
        assert!(!all.is_empty() && all.iter().all(|a| e.project(&a.0.id).is_some()));
    }
}
