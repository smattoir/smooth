//! Asking which files.
use super::{pattern, News};
use crate::lang::xt;
use smooth_platform::util::take;
use smooth_platform::Post;
use windows::core::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;

fn ask() -> Result<Vec<String>> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
        let (name, pattern) = (HSTRING::from(xt("Pictures, sounds, films and documents")), HSTRING::from(pattern()));
        d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(pattern.as_ptr()) }])?;
        d.SetOptions(d.GetOptions()? | FOS_ALLOWMULTISELECT | FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST)?;
        d.Show(None)?;
        let all = d.GetResults()?;
        Ok((0..all.GetCount()?).filter_map(|i| all.GetItemAt(i).and_then(|f| f.GetDisplayName(SIGDN_FILESYSPATH)).map(take).ok()).collect())
    }
}
/// Ask for files, and tell which were chosen: none if somebody thought better of it.
pub fn choose(post: Post<News>) {
    // Such a window wants a thread of its own, of the old kind.
    let work = move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        post(News::Files(ask().unwrap_or_default()));
        CoUninitialize();
    };
    let _ = std::thread::Builder::new().name("files".into()).spawn(work);
}
