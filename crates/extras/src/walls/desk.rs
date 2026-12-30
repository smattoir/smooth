//! The side of Windows: which picture each screen shows, and setting another one.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
use serde::{Deserialize, Serialize};
use smooth_platform::util::take;
use windows::core::*;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// A screen, as Windows calls it, and its picture. Without a picture it is a plain colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub screen: String,
    pub path: String,
}
/// Pictures that Windows shows one after the other: folders or files, in which way, and how long each, in milliseconds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Slides {
    pub from: Vec<String>,
    pub how: i32,
    pub each: u32,
}

fn desktop() -> Result<IDesktopWallpaper> {
    unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL) }
}

/// What every screen that is connected shows.
pub fn now() -> Result<Vec<Slot>> {
    let all = || -> Result<Vec<Slot>> {
        let d = desktop()?;
        let mut out = vec![];
        for i in 0..unsafe { d.GetMonitorDevicePathCount()? } {
            let screen = take(unsafe { d.GetMonitorDevicePathAt(i)? });
            let name = HSTRING::from(&screen);
            // It also tells of screens that are no longer there. They have no place.
            if unsafe { d.GetMonitorRECT(&name) }.is_ok_and(|r| r.right > r.left) {
                let path = take(unsafe { d.GetWallpaper(&name)? });
                out.push(Slot { screen, path });
            }
        }
        Ok(out)
    };
    match all() {
        Ok(v) if !v.is_empty() => Ok(v),
        _ => one(),
    }
}
/// The same without the name of its screen. Windows does not say here whether others show something else.
fn one() -> Result<Vec<Slot>> {
    let mut b = [0u16; 1024];
    unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, b.len() as u32, Some(b.as_mut_ptr().cast()), Default::default())? };
    let n = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    Ok(vec![Slot { screen: String::new(), path: String::from_utf16_lossy(&b[..n]) }])
}
/// The pictures of all desktops of Task View. Each has one of its own, and `now` tells only of the one in use.
pub fn everywhere() -> Vec<String> {
    let mut out = vec![];
    unsafe {
        let mut k = HKEY::default();
        let at = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops\Desktops");
        if RegOpenKeyExW(HKEY_CURRENT_USER, at, None, KEY_READ, &mut k) != ERROR_SUCCESS {
            return out;
        }
        let mut name = [0u16; 256];
        for i in 0.. {
            if RegEnumKeyW(k, i, Some(&mut name)) != ERROR_SUCCESS {
                break;
            }
            let mut b = [0u16; 1024];
            let mut n = size_of_val(&b) as u32;
            if RegGetValueW(k, PCWSTR(name.as_ptr()), w!("Wallpaper"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut n)) == ERROR_SUCCESS {
                out.push(String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]));
            }
        }
        let _ = RegCloseKey(k);
    }
    out.retain(|p| !p.is_empty());
    out
}

/// The slideshow of the user, if there is one.
pub fn slides() -> Option<Slides> {
    unsafe {
        let d = desktop().ok()?;
        if d.GetStatus().ok()?.0 & DSS_SLIDESHOW.0 == 0 {
            return None;
        }
        let items = d.GetSlideshow().ok()?;
        let name = |i| Some(take(items.GetItemAt(i).ok()?.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok()?));
        let from: Vec<String> = (0..items.GetCount().ok()?.min(500)).filter_map(name).collect();
        let (mut how, mut each) = (DESKTOP_SLIDESHOW_OPTIONS::default(), 0);
        let _ = d.GetSlideshowOptions(&mut how, &mut each);
        (!from.is_empty()).then_some(Slides { from, how: how.0, each })
    }
}
/// Have Windows show them one after the other again.
pub fn set_slides(s: &Slides) -> Result<()> {
    unsafe {
        let d = desktop()?;
        let ids: Vec<*const ITEMIDLIST> = s.from.iter().map(|p| ILCreateFromPathW(&HSTRING::from(p)).cast_const()).filter(|p| !p.is_null()).collect();
        let done = (|| {
            if ids.is_empty() {
                return Err(windows::Win32::Foundation::ERROR_FILE_NOT_FOUND.into());
            }
            d.SetSlideshow(&SHCreateShellItemArrayFromIDLists(&ids)?)?;
            d.SetSlideshowOptions(DESKTOP_SLIDESHOW_OPTIONS(s.how), s.each)
        })();
        ids.iter().for_each(|p| ILFree(Some(*p)));
        done
    }
}

fn set_one(path: &str) -> Result<()> {
    let wide = HSTRING::from(path);
    unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(wide.as_ptr() as *mut _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE) }
}
/// The same picture on every screen.
pub fn set_all(path: &str) -> Result<()> {
    let set = |d: IDesktopWallpaper| unsafe { d.SetWallpaper(PCWSTR::null(), &HSTRING::from(path)) };
    desktop().and_then(set).or_else(|_| set_one(path))
}
/// Its own picture on each screen.
pub fn set_each(all: &[Slot]) -> Result<()> {
    let Some(first) = all.first() else { return Ok(()) };
    if all.iter().all(|s| s.path.is_empty()) {
        // No picture, only the colour.
        return set_one("");
    }
    if all.iter().all(|s| s.path == first.path) {
        return set_all(&first.path);
    }
    let some = || all.iter().filter(|s| !s.path.is_empty());
    let Ok(d) = desktop() else { return some().next().map_or(Ok(()), |s| set_one(&s.path)) };
    let mut done = Ok(());
    for s in some() {
        // A screen that has gone in the meantime does not keep the others from theirs.
        done = done.and(unsafe { d.SetWallpaper(&HSTRING::from(&s.screen), &HSTRING::from(&s.path)) });
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_says_what_is_on_the_desktop() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        assert!(!now().unwrap().is_empty());
        // Whatever there is, asking for it breaks nothing.
        assert!(slides().is_none_or(|s| s.from.iter().all(|p| !p.is_empty())));
        assert!(everywhere().iter().all(|p| !p.is_empty()));
    }
}
