//! Per-app Windows audio routing, live WASAPI VU-meters, and a dual-output Soundboard for the microphone.
pub mod board;
pub mod browsers;
pub mod hotkeys;
pub mod meters;
pub mod online;
pub mod per_window;
pub mod policy;

use crate::lang::xt;
use serde::{Deserialize, Serialize};
use smooth_platform::util::take;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, SIGDN_FILESYSPATH};

/// A sound clip saved on the Soundboard.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pad {
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub cover: Option<String>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub favorite: bool,
}
impl Pad {
    pub fn from_path(path: String) -> Self {
        let name = std::path::Path::new(&path).file_stem().and_then(|s| s.to_str()).filter(|s| !s.is_empty()).unwrap_or("Sound").to_string();
        Self { name, path, cover: None, color: None, favorite: false }
    }
}

/// Whether an audio output device looks like a virtual microphone cable (VB-Cable, VoiceMeeter, Sonar, Wave Link…).
pub fn is_virtual_cable(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    ["cable input", "vb-audio", "voicemeeter", "virtual", "aux input", "vaio", "wave link", "sonar", "scream"].iter().any(|k| low.contains(k))
}

/// Open the Windows file dialog to pick audio clips for the Soundboard.
pub fn choose_clips(post: smooth_platform::Post<Vec<String>>) {
    std::thread::spawn(move || {
        let files = ask_files().unwrap_or_default();
        if !files.is_empty() {
            post(files);
        }
    });
}

fn ask_files() -> windows::core::Result<Vec<String>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let res = (|| -> windows::core::Result<Vec<String>> {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
            let label = HSTRING::from(xt("Audio files"));
            let pat = HSTRING::from("*.mp3;*.wav;*.ogg;*.flac;*.m4a;*.aac;*.wma");
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(label.as_ptr()), pszSpec: PCWSTR(pat.as_ptr()) }])?;
            d.SetOptions(d.GetOptions()? | FOS_ALLOWMULTISELECT | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST)?;
            d.Show(None)?;
            let all = d.GetResults()?;
            let mut out = vec![];
            for i in 0..all.GetCount()? {
                out.push(take(all.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?));
            }
            Ok(out)
        })();
        CoUninitialize();
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_cable_names_are_recognised() {
        assert!(is_virtual_cable("CABLE Input (VB-Audio Virtual Cable)"));
        assert!(is_virtual_cable("VoiceMeeter Input (VB-Audio VoiceMeeter VAIO)"));
        assert!(!is_virtual_cable("Casque (Realtek High Definition Audio)"));
        assert!(!is_virtual_cable("Haut-parleurs (USB Audio)"));
    }
    #[test]
    fn pad_takes_file_stem_as_name() {
        let p = Pad::from_path(r"C:\Sounds\airhorn.mp3".into());
        assert_eq!(p.name, "airhorn");
    }
}
