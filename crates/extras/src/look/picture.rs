//! Picture files as they are meant to be seen: photos from a phone the right way up.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
use smooth_platform::image::{from_hbitmap, Pixels};
use windows::core::*;
use windows::Win32::Foundation::{E_OUTOFMEMORY, GENERIC_READ, SIZE};
use windows::Win32::Graphics::Gdi::DeleteObject;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{PropVariantToUInt16, PROPVARIANT};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::*;

/// The most pixels one picture may have. A file of a few bytes can claim to be any size.
const MOST_PIXELS: u64 = 600 << 20;

pub fn factory() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

/// How to turn a photo whose camera noted that it was held so.
fn turn(held: u16) -> WICBitmapTransformOptions {
    let both = |a: WICBitmapTransformOptions, b: WICBitmapTransformOptions| WICBitmapTransformOptions(a.0 | b.0);
    match held {
        2 => WICBitmapTransformFlipHorizontal,
        3 => WICBitmapTransformRotate180,
        4 => WICBitmapTransformFlipVertical,
        5 => both(WICBitmapTransformRotate270, WICBitmapTransformFlipHorizontal),
        6 => WICBitmapTransformRotate90,
        7 => both(WICBitmapTransformRotate90, WICBitmapTransformFlipHorizontal),
        8 => WICBitmapTransformRotate270,
        _ => WICBitmapTransformRotate0,
    }
}
/// Most pictures say nothing about it: they are upright.
fn held(frame: &IWICBitmapFrameDecode) -> u16 {
    let read = || unsafe {
        let mut v = PROPVARIANT::default();
        frame.GetMetadataQueryReader()?.GetMetadataByName(w!("System.Photo.Orientation"), &mut v)?;
        PropVariantToUInt16(&v)
    };
    read().unwrap_or(1)
}
pub fn size(p: &IWICBitmapSource) -> Result<(u32, u32)> {
    let (mut w, mut h) = (0, 0);
    unsafe { p.GetSize(&mut w, &mut h)? };
    Ok((w, h))
}

/// The picture in a file, upright; of several, as in an icon, the biggest.
pub fn open(f: &IWICImagingFactory, path: &str) -> Result<IWICBitmapSource> {
    unsafe {
        let d = f.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let mut best = d.GetFrame(0)?;
        // What follows in a photo of several pages is no better.
        if d.GetContainerFormat()? == GUID_ContainerFormatIco {
            for i in 1..d.GetFrameCount()?.min(32) {
                let one = d.GetFrame(i)?;
                if size(&one.cast()?)?.0 > size(&best.cast()?)?.0 {
                    best = one;
                }
            }
        }
        let turn = turn(held(&best));
        if turn == WICBitmapTransformRotate0 {
            return best.cast();
        }
        // Turning reads it sideways, so it is decoded once and not for every line.
        let all = f.CreateBitmapFromSource(&best, WICBitmapCacheOnLoad)?;
        let turned = f.CreateBitmapFlipRotator()?;
        turned.Initialize(&all, turn)?;
        turned.cast()
    }
}
/// Its pixels, with no side longer than `most`.
pub fn pixels(f: &IWICImagingFactory, p: &IWICBitmapSource, most: u32) -> Result<Pixels> {
    unsafe {
        let (w, h) = size(p)?;
        if w == 0 || h == 0 || w as u64 * h as u64 > MOST_PIXELS {
            return Err(E_OUTOFMEMORY.into());
        }
        let k = (most as f64 / w.max(h) as f64).min(1.0);
        let (tw, th) = (((w as f64 * k) as u32).max(1), ((h as f64 * k) as u32).max(1));
        let s = f.CreateBitmapScaler()?;
        s.Initialize(p, tw, th, WICBitmapInterpolationModeFant)?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&s, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        let mut bgra = vec![0u8; tw as usize * th as usize * 4];
        c.CopyPixels(std::ptr::null(), tw * 4, &mut bgra)?;
        Ok(Pixels { w: tw, h: th, bgra })
    }
}
/// A picture file with no side longer than `most`, and how large it really is.
pub fn load(path: &str, most: u32) -> Option<(Pixels, (u32, u32))> {
    let f = factory().ok()?;
    let p = open(&f, path).ok()?;
    Some((pixels(&f, &p, most).ok()?, size(&p).ok()?))
}

/// What Explorer shows of a file: a page or a frame of it, or else its icon. Says whether it is the icon.
pub fn still(path: &str, seen: bool) -> Option<(Pixels, bool)> {
    let get = |px: i32, how: SIIGBF| unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let b = f.GetImage(SIZE { cx: px, cy: px }, how).ok()?;
        let p = from_hbitmap(b);
        let _ = DeleteObject(b.into());
        p
    };
    let page = || get(1024, SIIGBF_THUMBNAILONLY | SIIGBF_RESIZETOFIT).map(|p| (p, false));
    seen.then(page).flatten().or_else(|| get(256, SIIGBF_ICONONLY).map(|p| (p, true)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_from_a_phone_are_turned_upright() {
        assert_eq!([1, 3, 6, 8, 99].map(turn), [WICBitmapTransformRotate0, WICBitmapTransformRotate180, WICBitmapTransformRotate90, WICBitmapTransformRotate270, WICBitmapTransformRotate0]);
    }
    #[test]
    fn a_picture_is_made_smaller_but_says_how_large_it_is() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let at = std::env::temp_dir().join(format!("smooth-look-{}.png", std::process::id()));
        smooth_platform::image::save_png(&at, &Pixels { w: 40, h: 20, bgra: [10, 20, 30, 255].repeat(800) }).unwrap();
        let (p, full) = load(&at.to_string_lossy(), 10).unwrap();
        assert_eq!(((p.w, p.h), full), ((10, 5), (40, 20)));
        assert_eq!(p.bgra[..4], [10, 20, 30, 255]);
        let _ = std::fs::remove_file(&at);
        assert!(load(&at.to_string_lossy(), 10).is_none());
    }
}
