//! The pages of a PDF, drawn by Windows itself.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
use smooth_platform::image::{decode, Pixels};
use std::sync::Mutex;
use windows::core::*;
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Storage::StorageFile;
use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
use windows::Win32::Foundation::ERROR_WRONG_PASSWORD;

/// The one that is looked at. To open it again for every page would take longer than to draw it.
static KEPT: Mutex<Option<(String, PdfDocument)>> = Mutex::new(None);

/// So many pages are measured. In a longer one the rest is taken to be like the last of them.
const MEASURED: u32 = 400;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Trouble {
    /// It opens only with a password.
    Locked,
    Broken,
}
impl From<Error> for Trouble {
    fn from(e: Error) -> Self {
        if e.code() == ERROR_WRONG_PASSWORD.to_hresult() {
            Trouble::Locked
        } else {
            Trouble::Broken
        }
    }
}

/// A file as this part of Windows wants it. It takes no path with slashes that lean forward.
pub(crate) fn storage(path: &str) -> Result<StorageFile> {
    StorageFile::GetFileFromPathAsync(&HSTRING::from(path.replace('/', "\\")))?.join()
}
pub fn open(path: &str) -> std::result::Result<PdfDocument, Trouble> {
    let kept = KEPT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|k| k.0 == path).map(|k| k.1.clone());
    if let Some(d) = kept {
        return Ok(d);
    }
    Ok(storage(path).and_then(|f| PdfDocument::LoadFromFileAsync(&f)?.join())?)
}
/// How large each page is, in points of 1/96 inch. The document is kept until `forget`.
pub fn sizes(path: &str) -> std::result::Result<Vec<(f32, f32)>, Trouble> {
    let d = open(path)?;
    let n = d.PageCount()?;
    let mut out = Vec::with_capacity(n as usize);
    for i in 0..n {
        let last = out.last().copied().unwrap_or((794.0, 1123.0));
        let one = (i < MEASURED).then(|| d.GetPage(i).and_then(|p| p.Size()).ok()).flatten();
        out.push(one.map(|s| (s.Width, s.Height)).filter(|s| s.0 >= 1.0 && s.1 >= 1.0).unwrap_or(last));
    }
    *KEPT.lock().unwrap_or_else(|e| e.into_inner()) = Some((path.into(), d));
    if out.is_empty() {
        return Err(Trouble::Broken);
    }
    Ok(out)
}
/// Close it, so that its file can be moved or deleted.
pub fn forget() {
    *KEPT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}
/// A page as a picture file, so many pixels wide and high.
pub fn drawn(d: &PdfDocument, page: u32, (w, h): (u32, u32), encoder: Option<GUID>) -> Result<Vec<u8>> {
    let how = PdfPageRenderOptions::new()?;
    how.SetDestinationWidth(w)?;
    how.SetDestinationHeight(h)?;
    if let Some(e) = encoder {
        how.SetBitmapEncoderId(e)?;
    }
    let to = InMemoryRandomAccessStream::new()?;
    d.GetPage(page)?.RenderWithOptionsToStreamAsync(&to, &how)?.join()?;
    let len = to.Size()? as u32;
    let r = DataReader::CreateDataReader(&to.GetInputStreamAt(0)?)?;
    r.LoadAsync(len)?.join()?;
    let mut out = vec![0u8; len as usize];
    r.ReadBytes(&mut out)?;
    Ok(out)
}
/// A page of the document that is kept, so many pixels wide. Slow.
pub fn page(path: &str, n: u32, wide: u32) -> Option<Pixels> {
    let d = open(path).ok()?;
    let s = d.GetPage(n).and_then(|p| p.Size()).ok()?;
    let high = (wide as f32 * s.Height / s.Width.max(1.0)).round().clamp(1.0, 8000.0) as u32;
    // Of all its formats this one takes the least time to write and to read back.
    let bmp = windows::Win32::Graphics::Imaging::CLSID_WICBmpEncoder;
    decode(&drawn(&d, n, (wide, high), Some(bmp)).ok()?, 0).ok()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A PDF of so many pages, with a word on each.
    pub fn pdf(pages: usize) -> Vec<u8> {
        let mut parts = vec!["<</Type/Catalog/Pages 2 0 R>>".to_string()];
        let kids: String = (0..pages).map(|i| format!("{} 0 R ", 4 + i * 2)).collect();
        parts.push(format!("<</Type/Pages/Count {pages}/Kids[{kids}]>>"));
        parts.push("<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into());
        for i in 0..pages {
            let text = format!("BT /F1 48 Tf 20 60 Td (Page {}) Tj ET", i + 1);
            parts.push(format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 150]/Resources<</Font<</F1 3 0 R>>>>/Contents {} 0 R>>", 5 + i * 2));
            parts.push(format!("<</Length {}>>\nstream\n{text}\nendstream", text.len()));
        }
        let (mut out, mut at) = ("%PDF-1.4\n".to_string(), vec![]);
        for (i, p) in parts.iter().enumerate() {
            at.push(out.len());
            out += &format!("{} 0 obj\n{p}\nendobj\n", i + 1);
        }
        let start = out.len();
        out += &format!("xref\n0 {}\n0000000000 65535 f \n", parts.len() + 1);
        out.extend(at.iter().map(|a| format!("{a:010} 00000 n \n")));
        out += &format!("trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n", parts.len() + 1);
        out.into_bytes()
    }

    #[test]
    fn a_pdf_shows_its_pages() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let at = std::env::temp_dir().join(format!("smooth-pages-{}.pdf", std::process::id()));
        std::fs::write(&at, pdf(3)).unwrap();
        let path = at.to_string_lossy();
        assert_eq!(sizes(&path).unwrap(), [(400.0, 200.0); 3]);
        let p = page(&path, 2, 200).unwrap();
        assert_eq!((p.w, p.h), (200, 100));
        assert!(p.bgra.chunks(4).any(|c| c[0] < 40) && p.bgra[..3] == [255; 3], "black letters on white");
        forget();
        std::fs::write(&at, "%PDF-1.4\nnothing").unwrap();
        assert_eq!(sizes(&path), Err(Trouble::Broken));
        std::fs::remove_file(&at).unwrap();
        assert_eq!(sizes(&path), Err(Trouble::Broken));
    }
}
