//! The sound of one window of a browser. Windows knows one sound for the whole browser; our own extension gives each window
//! its own, see `browsers`. The separate program Monolithe plays the tabs that are linked to it by itself. Those are its own to
//! turn, so it is asked first, and never both for the same window.
//!
//! One line of JSON through a pipe of this computer, one line back.
use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::mpsc::Receiver;

const PIPE: &str = r"\\.\pipe\Monolithe.Browser";
/// The other side only learns who asks, it cannot act in our name.
pub(super) const IDENTIFICATION: u32 = 0x0001_0000;
const BROWSERS: [&str; 8] = ["brave.exe", "chrome.exe", "msedge.exe", "opera.exe", "vivaldi.exe", "arc.exe", "chromium.exe", "firefox.exe"];

/// What the wheel asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    /// The app of the bar.
    pub id: String,
    pub exe: String,
    pub pid: Option<u32>,
    /// Only this window; all of the browser without it.
    pub title: Option<String>,
    /// Hundredths.
    pub steps: i32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Told {
    /// Tabs of this browser with a sound of their own, and those that were turned.
    pub tabs: usize,
    pub hit: usize,
    pub level: Option<u32>,
    /// A tab could not say which window it is in.
    pub unknown: bool,
}

/// What is left to do for Windows, and what to show.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rest {
    pub session: bool,
    pub level: Option<f32>,
}

#[derive(Serialize)]
struct Line<'a> {
    browser: &'a str,
    steps: i32,
    title: Option<&'a str>,
}

fn name(exe: &str) -> String {
    Path::new(exe).file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}
pub fn is_browser(exe: &str) -> bool {
    BROWSERS.contains(&name(exe).as_str())
}

/// `None`: there is nobody to ask.
fn ask(t: &Turn) -> Option<Told> {
    let mut pipe = OpenOptions::new().read(true).write(true).security_qos_flags(IDENTIFICATION).open(PIPE).ok()?;
    let mut line = serde_json::to_vec(&Line { browser: &name(&t.exe), steps: t.steps.clamp(-100, 100), title: t.title.as_deref() }).ok()?;
    line.push(b'\n');
    pipe.write_all(&line).ok()?;
    let mut back = String::new();
    BufReader::new(pipe.take(4096)).read_line(&mut back).ok()?;
    serde_json::from_str(&back).ok()
}

/// `ours`: how loud our extension made that window.
pub fn rest(one: bool, told: Option<Told>, ours: Option<u32>) -> Rest {
    if let Some(v) = ours {
        return Rest { session: false, level: Some(v as f32 / 100.0) };
    }
    let Some(t) = told.filter(|t| t.tabs > 0) else { return Rest { session: true, level: None } };
    let level = t.level.filter(|_| t.hit > 0).map(|v| (v as f32 / 100.0).min(1.0));
    // The other tabs of the browser belong to it as well, but not to this one window.
    Rest { session: !one || (t.hit == 0 && t.unknown), level }
}

/// Notches that came while the last ones were on their way are asked for together.
fn together(first: Turn, more: impl Iterator<Item = Turn>) -> Vec<Turn> {
    more.fold(vec![first], |mut all, t| {
        match all.last_mut().filter(|l| (&l.exe, l.pid, &l.title) == (&t.exe, t.pid, &t.title)) {
            Some(last) => last.steps += t.steps,
            None => all.push(t),
        }
        all
    })
}

/// Until nobody asks any more. May wait for the answer, so not in the thread of the windows.
pub fn work(asked: Receiver<Turn>, links: super::browsers::Links, tell: impl Fn((Turn, Rest))) {
    while let Ok(first) = asked.recv() {
        for t in together(first, asked.try_iter()) {
            let told = ask(&t);
            let ours = if told.is_some_and(|t| t.hit > 0) { None } else { links.turn(&t, &name(&t.exe)) };
            let rest = rest(t.title.is_some(), told, ours);
            tell((t, rest));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(title: Option<&str>, steps: i32) -> Turn {
        Turn { id: "Brave".into(), exe: r"C:\Apps\Brave.exe".into(), pid: Some(4), title: title.map(Into::into), steps }
    }

    #[test]
    fn only_browsers_are_asked_about() {
        assert!(is_browser(r"C:\Program Files\BraveSoftware\Brave.EXE") && is_browser("firefox.exe"));
        assert!(!is_browser(r"C:\brave.exe\Spotify.exe") && !is_browser(""));
    }
    #[test]
    fn windows_does_the_rest() {
        let told = |tabs, hit, level, unknown| Some(Told { tabs, hit, level, unknown });
        let as_before = Rest { session: true, level: None };
        assert_eq!(rest(true, None, None), as_before, "without the program");
        assert_eq!(rest(true, told(0, 0, None, false), None), as_before, "no tab is linked");
        assert_eq!(rest(true, told(2, 0, None, true), None), as_before, "nobody knows");
        assert_eq!(rest(true, told(2, 1, Some(76), false), None), Rest { session: false, level: Some(0.76) });
        assert_eq!(rest(true, told(2, 0, None, false), None), Rest::default(), "a silent window leaves the others alone");
        assert_eq!(rest(true, told(2, 0, None, false), Some(40)), Rest { session: false, level: Some(0.4) }, "our extension has it");
        assert_eq!(rest(false, told(2, 2, Some(130), false), None), Rest { session: true, level: Some(1.0) });
    }
    #[test]
    fn notches_are_put_together() {
        let more = [turn(Some("One"), -2), turn(Some("Two"), 4), turn(None, 2), turn(None, 2)];
        assert_eq!(together(turn(Some("One"), -2), more.into_iter()), [turn(Some("One"), -4), turn(Some("Two"), 4), turn(None, 4)]);
    }
    #[test]
    fn the_answer_may_lack_the_level() {
        let t: Told = serde_json::from_str(r#"{"tabs":2,"hit":0,"unknown":true}"#).unwrap();
        assert_eq!(t, Told { tabs: 2, hit: 0, level: None, unknown: true });
    }
}
