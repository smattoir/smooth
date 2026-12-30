//! Our own extension for browsers: it gives each of their windows a volume. The browser starts this program for it and talks
//! to that through its input and output; that one passes a line of JSON to and fro through a pipe of this computer.
//!
//! Smooth asks, the extension answers, never the other way round. So neither has to wait for both at once.
use super::per_window::Turn;
use serde::{Deserialize, Serialize};
use smooth_platform::util::{data_dir, reg_delete_tree, reg_set_text};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::{GetLastError, ERROR_PIPE_CONNECTED, HANDLE};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PeekNamedPipe, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;

/// Follows from the key in its manifest.
const ORIGIN: &str = "chrome-extension://igpdjebmpknjhippofknmifdamdhjgnb/";
const HOST: &str = "com.smooth_opaline.browser";
/// Brave, Opera and Vivaldi look where Chrome does.
const PLACES: [&str; 3] = [r"Software\Google\Chrome", r"Software\Microsoft\Edge", r"Software\Chromium"];
const FILES: [(&str, &[u8]); 8] = [
    ("manifest.json", include_bytes!("../../browser/manifest.json")),
    ("worker.js", include_bytes!("../../browser/worker.js")),
    ("frame.js", include_bytes!("../../browser/frame.js")),
    ("page.js", include_bytes!("../../browser/page.js")),
    ("icon48.png", include_bytes!("../../browser/icon48.png")),
    ("icon128.png", include_bytes!("../../browser/icon128.png")),
    ("_locales/en/messages.json", include_bytes!("../../browser/_locales/en/messages.json")),
    ("_locales/fr/messages.json", include_bytes!("../../browser/_locales/fr/messages.json")),
];
const LONGEST: usize = 1 << 16;
/// The extension answers in a few milliseconds. The one that passes it on gives up before Smooth does.
const PATIENCE: Duration = Duration::from_millis(2500);
const MOST: Duration = Duration::from_millis(3000);

#[derive(Serialize)]
struct Asked<'a> {
    n: u32,
    browser: &'a str,
    title: &'a str,
    steps: i32,
    version: &'a str,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct Answer {
    n: u32,
    hit: usize,
    level: Option<u32>,
}

/// The folder that the browser loads.
pub fn folder() -> PathBuf {
    data_dir().join("browser").join("Smooth Opaline")
}
fn version() -> String {
    let m: serde_json::Value = serde_json::from_slice(FILES[0].1).unwrap_or_default();
    m["version"].as_str().unwrap_or_default().into()
}
fn write_new(to: &Path, b: &[u8]) -> std::io::Result<()> {
    if std::fs::read(to).is_ok_and(|was| was == b) {
        return Ok(());
    }
    std::fs::create_dir_all(to.parent().unwrap_or(to))?;
    std::fs::write(to, b)
}
fn key(place: &str) -> String {
    format!(r"{place}\NativeMessagingHosts\{HOST}")
}
/// Puts the extension on the disk, and tells the browsers which program it may start.
pub fn set_up() -> std::io::Result<()> {
    for (name, b) in FILES {
        write_new(&folder().join(name), b)?;
    }
    let host = data_dir().join("browser").join("host.json");
    let me = std::env::current_exe()?;
    let text = serde_json::json!({"name": HOST, "description": "Smooth Opaline", "path": me, "type": "stdio", "allowed_origins": [ORIGIN]});
    write_new(&host, &serde_json::to_vec_pretty(&text)?)?;
    PLACES.iter().try_for_each(|p| reg_set_text(HKEY_CURRENT_USER, &key(p), "", &host.to_string_lossy())).map_err(std::io::Error::other)
}
/// The browsers no longer start it. Its folder stays, for the browser would complain.
pub fn undo() {
    PLACES.iter().for_each(|p| reg_delete_tree(HKEY_CURRENT_USER, &key(p)));
}

/// Of this user's desktop only.
fn pipe_name() -> String {
    let mut n = 0;
    let _ = unsafe { ProcessIdToSessionId(std::process::id(), &mut n) };
    format!(r"\\.\pipe\SmoothOpaline.Browser.{n}")
}
fn open_pipe(name: &str, first: bool) -> Option<File> {
    // The first one refuses to share its name with another program.
    let access = if first { PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE } else { PIPE_ACCESS_DUPLEX };
    let mode = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
    let h = unsafe { CreateNamedPipeW(&HSTRING::from(name), access, mode, 16, LONGEST as u32, LONGEST as u32, 0, None) };
    (!h.is_invalid()).then(|| unsafe { File::from_raw_handle(h.0) })
}
/// How much has come. `None`: the other side is gone.
fn waiting(pipe: &File) -> Option<usize> {
    let mut n = 0;
    unsafe { PeekNamedPipe(HANDLE(pipe.as_raw_handle()), None, 0, None, Some(&mut n), None) }.ok()?;
    Some(n as usize)
}
fn read_line(mut pipe: &File, until: Instant) -> Option<String> {
    let mut all = vec![];
    while all.last() != Some(&b'\n') {
        match waiting(pipe)? {
            0 if Instant::now() > until => return None,
            0 => std::thread::sleep(Duration::from_millis(2)),
            n => {
                let mut b = vec![0; n.min(LONGEST)];
                let n = pipe.read(&mut b).ok()?;
                all.extend_from_slice(&b[..n]);
                if all.len() > LONGEST {
                    return None;
                }
            }
        }
    }
    String::from_utf8(all).ok()
}

/// The browsers that are there.
#[derive(Clone, Default)]
pub struct Links(Arc<Mutex<Inside>>);
#[derive(Default)]
struct Inside {
    pipes: Vec<File>,
    n: u32,
    on: bool,
    listens: bool,
}
impl Links {
    /// Listens for as long as the program runs, once. `tell`: one is there.
    pub fn listen(&self, tell: impl Fn(()) + Send + 'static) {
        self.listen_at(pipe_name(), tell);
    }
    fn listen_at(&self, name: String, tell: impl Fn(()) + Send + 'static) {
        {
            let mut l = self.0.lock().unwrap();
            l.on = true;
            if std::mem::replace(&mut l.listens, true) {
                return;
            }
        }
        let me = self.clone();
        let _ = std::thread::Builder::new().name("browsers".into()).spawn(move || {
            let Some(mut pipe) = open_pipe(&name, true) else { return };
            loop {
                let joined = unsafe { ConnectNamedPipe(HANDLE(pipe.as_raw_handle()), None).is_ok() || GetLastError() == ERROR_PIPE_CONNECTED };
                let Some(next) = open_pipe(&name, false) else { return };
                let one = std::mem::replace(&mut pipe, next);
                let mut l = me.0.lock().unwrap();
                if joined && l.on {
                    l.pipes.push(one);
                    drop(l);
                    tell(());
                }
            }
        });
    }
    /// Lets go of them, and of those that come.
    pub fn close(&self) {
        let mut l = self.0.lock().unwrap();
        l.on = false;
        l.pipes.clear();
    }
    /// Whether one is still there. Nobody knows while one is being asked.
    pub fn any(&self) -> Option<bool> {
        let mut l = self.0.try_lock().ok()?;
        l.pipes.retain(|p| waiting(p).is_some());
        Some(!l.pipes.is_empty())
    }
    /// How loud that window is now, where one of them has it.
    pub fn turn(&self, t: &Turn, browser: &str) -> Option<u32> {
        let title = t.title.as_deref()?;
        let version = version();
        let mut l = self.0.lock().unwrap();
        l.n = l.n.wrapping_add(1);
        let n = l.n;
        let mut line = serde_json::to_vec(&Asked { n, browser, title, steps: t.steps.clamp(-100, 100), version: &version }).ok()?;
        line.push(b'\n');
        let mut level = None;
        l.pipes.retain(|pipe| {
            let mut to = pipe;
            let answer = to.write_all(&line).ok().and_then(|_| read_line(pipe, Instant::now() + MOST));
            let Some(a) = answer.and_then(|a| serde_json::from_str::<Answer>(&a).ok()) else { return false };
            if a.n == n && a.hit > 0 {
                level = level.max(a.level);
            }
            true
        });
        level
    }
}

/// Whether the browser started this program for our extension.
pub fn is_ours(first: &str) -> bool {
    first == ORIGIN
}
fn read_message(from: &mut impl Read) -> Option<Vec<u8>> {
    let mut n = [0; 4];
    from.read_exact(&mut n).ok()?;
    let n = u32::from_le_bytes(n) as usize;
    let mut b = vec![0; Some(n).filter(|n| *n < LONGEST)?];
    from.read_exact(&mut b).ok()?;
    Some(b)
}
fn write_message(to: &mut impl Write, b: &[u8]) -> std::io::Result<()> {
    to.write_all(&(b.len() as u32).to_ne_bytes())?;
    to.write_all(b)?;
    to.flush()
}
/// Passes on what Smooth asks, until it or the browser is gone.
pub fn pass_on() {
    let Ok(pipe) = OpenOptions::new().read(true).write(true).security_qos_flags(super::per_window::IDENTIFICATION).open(pipe_name()) else { return };
    let (tx, answers) = channel();
    std::thread::spawn(move || {
        let mut from = std::io::stdin().lock();
        while let Some(b) = read_message(&mut from) {
            let _ = tx.send(b);
        }
        std::process::exit(0);
    });
    let _ = pass(&pipe, &mut std::io::stdout().lock(), |n| {
        let until = Instant::now() + PATIENCE;
        // An answer that comes too late is not one to the next question.
        std::iter::from_fn(|| answers.recv_timeout(until.saturating_duration_since(Instant::now())).ok()).find(|b| serde_json::from_slice::<Answer>(b).is_ok_and(|a| a.n == n))
    });
}
fn pass(pipe: &File, to: &mut impl Write, answer: impl Fn(u32) -> Option<Vec<u8>>) -> std::io::Result<()> {
    let mut lines = BufReader::new(pipe);
    let mut line = String::new();
    while lines.read_line(&mut line)? > 0 {
        let n = serde_json::from_str::<Answer>(&line)?.n;
        write_message(to, line.trim_end().as_bytes())?;
        // One line, however the browser wrote it.
        let back: serde_json::Value = answer(n).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_else(|| serde_json::json!({}));
        let mut out = pipe;
        out.write_all(format!("{back}\n").as_bytes())?;
        line.clear();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(title: Option<&str>) -> Turn {
        Turn { id: "Brave".into(), exe: "brave.exe".into(), pid: None, title: title.map(Into::into), steps: -4 }
    }

    #[test]
    fn a_window_is_asked_for_through_the_pipe() {
        let links = Links::default();
        let name = format!(r"\\.\pipe\SmoothOpaline.Test.{}", std::process::id());
        let (tx, there) = channel();
        links.listen_at(name.clone(), move |on| _ = tx.send(on));
        assert!(links.any() == Some(false) && links.turn(&turn(Some("One - Brave")), "brave.exe").is_none());
        let until = Instant::now() + Duration::from_secs(5);
        let pipe = loop {
            match OpenOptions::new().read(true).write(true).open(&name) {
                Ok(p) => break p,
                Err(e) => assert!(Instant::now() < until, "{e}"),
            }
        };
        assert_eq!(there.recv_timeout(Duration::from_secs(5)), Ok(()));
        let browser = std::thread::spawn(move || {
            let mut said = vec![];
            let count = std::cell::Cell::new(0);
            let _ = pass(&pipe, &mut said, |n| {
                count.set(count.get() + 1);
                // The third time it does not answer.
                (count.get() < 3).then(|| format!("{{\"n\": {n},\n \"hit\": {}, \"level\": 76}}", 2 - count.get()).into_bytes())
            });
            said
        });
        assert_eq!(links.turn(&turn(Some("One - Brave")), "brave.exe"), Some(76));
        assert_eq!(links.turn(&turn(Some("Two - Brave")), "brave.exe"), None, "it has no such window");
        assert_eq!(links.turn(&turn(Some("Two - Brave")), "brave.exe"), None, "no answer");
        assert_eq!(links.turn(&turn(None), "brave.exe"), None);
        assert_eq!(links.any(), Some(true), "it is still there");
        links.close();
        let said = browser.join().unwrap();
        let first: serde_json::Value = serde_json::from_slice(&read_message(&mut said.as_slice()).unwrap()).unwrap();
        assert_eq!((&first["title"], &first["steps"]), (&"One - Brave".into(), &(-4).into()));
        assert_eq!(links.any(), Some(false));
    }
    #[test]
    fn only_our_extension_may_start_it() {
        // The browser makes the name of an extension from its key: a letter for each half byte.
        let m: serde_json::Value = serde_json::from_slice(FILES[0].1).unwrap();
        assert!(m["key"].as_str().is_some_and(|k| k.len() > 300) && !version().is_empty());
        assert!(is_ours(ORIGIN) && !is_ours("chrome-extension://aaaa/") && !is_ours(""));
        for s in m["content_scripts"].as_array().unwrap() {
            let name = s["js"][0].as_str().unwrap();
            assert!(FILES.iter().any(|f| f.0 == name), "{name}");
        }
    }
}
