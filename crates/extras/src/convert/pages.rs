//! The pages of a PDF as pictures.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
use super::{no_room, To, Why};
use crate::lang::xt;
use crate::look::pages::{drawn, open, Trouble};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::Win32::Graphics::Imaging::{CLSID_WICJpegEncoder, CLSID_WICPngEncoder};

/// Pages are measured at 96 dots to an inch and drawn at 200.
const SCALE: f32 = 200.0 / 96.0;
/// The longest side of a picture. A poster would fill the memory.
const LONGEST: f32 = 6000.0;

pub fn locked() -> &'static str {
    xt("It opens only with a password")
}
fn why(t: Trouble) -> Why {
    Some(if t == Trouble::Locked { locked() } else { xt("That PDF cannot be read") })
}
/// Whether it can be opened at all.
pub fn check(file: &Path) -> Result<(), Why> {
    open(&file.to_string_lossy()).map(|_| ()).map_err(why)
}
/// How many pixels a page of that size gets.
fn size(w: f32, h: f32) -> (u32, u32) {
    let k = SCALE.min(LONGEST / w.max(h).max(1.0));
    let px = |v: f32| (v * k).round().max(1.0) as u32;
    (px(w), px(h))
}
/// Draw every page into the folder `out`.
pub fn draw(file: &Path, to: To, out: &Path, stop: &AtomicBool, progress: &dyn Fn(f32)) -> Result<Vec<PathBuf>, Why> {
    let pdf = open(&file.to_string_lossy()).map_err(why)?;
    let broken = |e: windows::core::Error| why(e.into());
    let n = pdf.PageCount().map_err(broken)?;
    let encoder = if to == To::Jpg { CLSID_WICJpegEncoder } else { CLSID_WICPngEncoder };
    let mut all = vec![];
    for i in 0..n {
        if stop.load(Relaxed) {
            return Err(None);
        }
        let s = pdf.GetPage(i).and_then(|p| p.Size()).map_err(broken)?;
        let bytes = drawn(&pdf, i, size(s.Width, s.Height), Some(encoder)).map_err(broken)?;
        let path = out.join(format!("page{i}.{}", to.ending()));
        std::fs::write(&path, bytes).map_err(no_room)?;
        all.push(path);
        progress((i + 1) as f32 / n as f32);
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_sharp_but_posters_stay_within_bounds() {
        assert_eq!(size(793.7, 1122.5), (1654, 2339), "A4");
        assert_eq!(size(10_000.0, 5_000.0), (6000, 3000));
        assert_eq!(size(0.0, 0.0), (1, 1));
    }
}
