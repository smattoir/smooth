//! Writing picture files.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
use crate::look::picture::{factory, size};
use smooth_platform::image::Pixels;
use std::path::Path;
use windows::core::*;
use windows::Win32::Foundation::{E_UNEXPECTED, GENERIC_WRITE};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, PROPBAG2};
use windows::Win32::System::Com::{IStream, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET};
use windows::Win32::System::Variant::VARIANT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    Bmp,
    Tiff,
}
impl Format {
    fn container(self) -> GUID {
        match self {
            Format::Png => GUID_ContainerFormatPng,
            Format::Jpeg => GUID_ContainerFormatJpeg,
            Format::Bmp => GUID_ContainerFormatBmp,
            Format::Tiff => GUID_ContainerFormatTiff,
        }
    }
    /// Whether something can show through a picture of this kind.
    fn clear(self) -> bool {
        matches!(self, Format::Png | Format::Tiff)
    }
}
/// High enough that nobody sees the blocks a JPEG is made of.
const QUALITY: f32 = 0.93;

/// On white paper, as blue, green and red.
fn on_paper(p: &Pixels) -> Vec<u8> {
    p.bgra.as_chunks::<4>().0.iter().flat_map(|p| [0, 1, 2].map(|i| p[i].saturating_add(255 - p[3]))).collect()
}
/// The bytes of a picture file.
pub fn encode(f: &IWICImagingFactory, p: &Pixels, to: Format) -> Result<Vec<u8>> {
    unsafe {
        let solid = !to.clear() || p.bgra.as_chunks::<4>().0.iter().all(|p| p[3] == 255);
        let from: IWICBitmapSource = if solid {
            f.CreateBitmapFromMemory(p.w, p.h, &GUID_WICPixelFormat24bppBGR, p.w * 3, &on_paper(p))?.cast()?
        } else {
            let all = f.CreateBitmapFromMemory(p.w, p.h, &GUID_WICPixelFormat32bppPBGRA, p.w * 4, &p.bgra)?;
            let c = f.CreateFormatConverter()?;
            c.Initialize(&all, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
            c.cast()?
        };
        let to_memory = CreateStreamOnHGlobal(Default::default(), true)?;
        write(f, &from, to, &to_memory)?;
        bytes(&to_memory)
    }
}
fn write(f: &IWICImagingFactory, from: &IWICBitmapSource, to: Format, into: &IStream) -> Result<()> {
    unsafe {
        let e = f.CreateEncoder(&to.container(), std::ptr::null())?;
        e.Initialize(into, WICBitmapEncoderNoCache)?;
        let (mut page, mut options) = (None, None);
        e.CreateNewFrame(&mut page, &mut options)?;
        let page = page.ok_or(E_UNEXPECTED)?;
        if let (Format::Jpeg, Some(o)) = (to, &options) {
            let mut name: Vec<u16> = w!("ImageQuality").as_wide().iter().copied().chain([0]).collect();
            let quality = PROPBAG2 { pstrName: PWSTR(name.as_mut_ptr()), ..Default::default() };
            o.Write(1, &quality, &VARIANT::from(QUALITY))?;
        }
        page.Initialize(options.as_ref())?;
        let (w, h) = size(from)?;
        page.SetSize(w, h)?;
        page.WriteSource(from, std::ptr::null())?;
        page.Commit()?;
        e.Commit()
    }
}
fn bytes(s: &IStream) -> Result<Vec<u8>> {
    unsafe {
        let mut about = STATSTG::default();
        s.Stat(&mut about, STATFLAG_NONAME)?;
        s.Seek(0, STREAM_SEEK_SET, None)?;
        let mut out = vec![0u8; about.cbSize as usize];
        let mut n = 0;
        s.Read(out.as_mut_ptr().cast(), out.len() as u32, Some(&mut n)).ok()?;
        out.truncate(n as usize);
        Ok(out)
    }
}

/// What to keep of a picture so that it has the shape of `to`: the middle, as large as there is. As x, y, width and height.
fn middle((w, h): (u32, u32), to: (u32, u32)) -> (u32, u32, u32, u32) {
    let (tw, th) = (to.0.max(1) as u64, to.1.max(1) as u64);
    let wide = (h as u64 * tw / th).clamp(1, w.max(1) as u64) as u32;
    let high = (w as u64 * th / tw).clamp(1, h.max(1) as u64) as u32;
    ((w - wide.min(w)) / 2, (h - high.min(h)) / 2, wide, high)
}
/// The bytes of a picture file as a JPEG of exactly that size.
pub fn cut(b: &[u8], to: (u32, u32), file: &Path) -> Result<()> {
    unsafe {
        let f = factory()?;
        let from = f.CreateStream()?;
        from.InitializeFromMemory(b)?;
        let frame = f.CreateDecoderFromStream(&from, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (x, y, w, h) = middle(size(&frame.cast()?)?, to);
        let part = f.CreateBitmapClipper()?;
        part.Initialize(&frame, &WICRect { X: x as i32, Y: y as i32, Width: w as i32, Height: h as i32 })?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&part, &GUID_WICPixelFormat24bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
        let s = f.CreateBitmapScaler()?;
        s.Initialize(&c, to.0, to.1, WICBitmapInterpolationModeFant)?;
        let into = f.CreateStream()?;
        into.InitializeFromFilename(&HSTRING::from(file), GENERIC_WRITE.0)?;
        write(&f, &s.cast()?, Format::Jpeg, &into.cast()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_platform::image::decode;
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

    #[test]
    fn every_kind_can_be_read_again() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let f = factory().unwrap();
        // Something red one can half see through, next to blue.
        let p = Pixels { w: 2, h: 1, bgra: vec![0, 0, 128, 128, 255, 0, 0, 255] };
        for to in [Format::Png, Format::Jpeg, Format::Bmp, Format::Tiff] {
            let back = decode(&encode(&f, &p, to).unwrap(), 100).unwrap();
            assert_eq!(((back.w, back.h), back.bgra[3] < 255), ((2, 1), to.clear()), "{to:?}");
        }
    }
    #[test]
    fn what_is_clear_is_white_on_paper() {
        let on = |bgra: &[u8]| on_paper(&Pixels { w: bgra.len() as u32 / 4, h: 1, bgra: bgra.into() });
        assert_eq!(on(&[0, 0, 0, 0, 10, 20, 30, 255]), [255, 255, 255, 10, 20, 30]);
        assert_eq!(on(&[0, 0, 128, 128]), [127, 127, 255]);
    }
    #[test]
    fn a_picture_is_cut_to_the_shape_of_the_screen() {
        assert_eq!(middle((4000, 3000), (1920, 1080)), (0, 375, 4000, 2250));
        assert_eq!(middle((4000, 1000), (1000, 1000)), (1500, 0, 1000, 1000));
        assert_eq!(middle((1920, 1080), (1920, 1080)), (0, 0, 1920, 1080));
        assert_eq!(middle((1, 1), (3000, 1)), (0, 0, 1, 1));
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let png = encode(&factory().unwrap(), &Pixels { w: 40, h: 40, bgra: [10, 20, 30, 255].repeat(1600) }, Format::Png).unwrap();
        let at = std::env::temp_dir().join(format!("smooth-cut-{}.jpg", std::process::id()));
        cut(&png, (64, 36), &at).unwrap();
        let back = decode(&std::fs::read(&at).unwrap(), 1000).unwrap();
        let _ = std::fs::remove_file(&at);
        assert_eq!((back.w, back.h), (64, 36));
    }
}
