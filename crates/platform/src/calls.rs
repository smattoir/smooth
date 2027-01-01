//! Call controls exposed by the app itself. Never synthesize a global shortcut.
use crate::wins::{self, Win};
use windows::Win32::{
    Foundation::HWND,
    System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
    UI::Accessibility::*,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    Answer,
    HangUp,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub hwnd: isize,
    pub pid: u32,
    pub app: &'static str,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Control {
    pub target: Target,
    pub command: Command,
    pub label: String,
}
pub fn target(w: &Win) -> Option<Target> {
    let app = match w.exe.rsplit(['\\', '/']).next()?.to_ascii_lowercase().as_str() {
        "teams.exe" | "ms-teams.exe" => "Teams",
        "zoom.exe" => "Zoom",
        "discord.exe" => "Discord",
        "skype.exe" => "Skype",
        _ => return None,
    };
    (w.pid != 0 && w.hwnd != 0 && !w.minimized).then_some(Target { hwnd: w.hwnd, pid: w.pid, app })
}
// Exact labels only. Never accept a generic confirmation, enable video or end a meeting for others.
fn command(label: &str) -> Option<Command> {
    match label.trim().to_lowercase().as_str() {
        "answer audio" | "accept audio call" | "answer call" | "accept call" | "answer with audio" | "répondre en audio" | "accepter l’appel audio" | "accepter l'appel audio" | "décrocher" => {
            Some(Command::Answer)
        }
        "hang up" | "end call" | "leave call" | "raccrocher" | "quitter l’appel" | "quitter l'appel" | "terminer l’appel" | "terminer l'appel" => Some(Command::HangUp),
        _ => None,
    }
}

fn unique<T>(items: impl IntoIterator<Item = T>) -> Option<T> {
    let mut iter = items.into_iter();
    let first = iter.next()?;
    iter.next().is_none().then_some(first)
}

// Called only on an MTA worker. Discard all UIA handles before returning to the UI.
fn find(target: &Target) -> Option<(Control, IUIAutomationInvokePattern)> {
    unsafe {
        let hwnd = HWND(target.hwnd as _);
        if wins::pid(hwnd) != target.pid {
            return None;
        }
        let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).ok()?;
        let root = ui.ElementFromHandle(hwnd).ok()?;
        if root.CurrentProcessId().ok()? as u32 != target.pid {
            return None;
        }
        let buttons = ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_ButtonControlTypeId.0.into()).ok()?;
        let all = root.FindAll(TreeScope_Descendants, &buttons).ok()?;
        let count = all.Length().ok()?;
        if count > 128 {
            return None;
        }
        unique((0..count).filter_map(|i| {
            let el = all.GetElement(i).ok()?;
            let label = el.CurrentName().ok()?.to_string();
            let command = command(&label)?;
            if !el.CurrentIsEnabled().ok()?.as_bool() || el.CurrentIsOffscreen().ok()?.as_bool() || el.CurrentProcessId().ok()? as u32 != target.pid {
                return None;
            }
            let invoke = el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).ok()?;
            Some((Control { target: target.clone(), command, label }, invoke))
        }))
    }
}
pub fn discover(target: &Target) -> Option<Control> {
    find(target).map(|p| p.0)
}
pub fn invoke(control: &Control, still_wanted: impl FnOnce() -> bool) -> bool {
    let Some((now, button)) = find(&control.target) else { return false };
    now == *control && wins::pid(HWND(now.target.hwnd as _)) == now.target.pid && still_wanted() && unsafe { button.Invoke().is_ok() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_explicit_and_unambiguous_controls() {
        assert_eq!(command(" Décrocher "), Some(Command::Answer));
        assert_eq!(command("Hang up"), Some(Command::HangUp));
        for label in ["Accept", "Start call", "Answer with video", "End call for everyone", "Do not hang up", "Quitter"] {
            assert!(command(label).is_none());
        }
        assert!(unique([1, 2]).is_none());
        assert_eq!(unique([2]), Some(2));
    }
    #[test]
    fn never_use_browser_or_minimized_controls() {
        let mut w = Win { hwnd: 2, pid: 3, minimized: false, exe: "chrome.exe".into(), title: "Teams".into(), aumid: String::new(), monitor: 1 };
        assert!(target(&w).is_none());
        w.exe = r"C:\Apps\MS-Teams.exe".into();
        assert_eq!(target(&w).unwrap().app, "Teams");
        w.minimized = true;
        assert!(target(&w).is_none());
    }
}
