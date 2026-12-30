//! Emojis as pictures. Windows takes some milliseconds for each of them that it has not drawn yet, and a page has a hundred: too
//! long for the thread of the interface. So they are painted on threads of their own, which are there only as long as there is
//! something to paint.
use smooth_core::color::Color;
use smooth_platform::image::Pixels;
use smooth_platform::Post;
use std::collections::HashSet;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;

/// How they are to look: so many pixels to a unit, and this colour for those that have none of their own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct How {
    pub scale: f32,
    pub ink: Color,
}
/// How large its letters are, and which one it is.
pub type Key = (u8, String);
/// What has been painted. Nothing in the place of one that could not be.
pub type Done = (How, Vec<(Key, Option<Pixels>)>);

/// More would not be done much sooner, as Windows lets them wait for each other.
const THREADS: usize = 2;
/// So long they are collected before they are shown.
const TOGETHER: Duration = Duration::from_millis(50);

struct Work {
    how: Option<How>,
    /// The next one is the last.
    todo: Vec<Key>,
    /// Taken by a thread, and not shown yet.
    begun: Option<HashSet<Key>>,
    threads: usize,
}
static WORK: Mutex<Work> = Mutex::new(Work { how: None, todo: vec![], begun: None, threads: 0 });
fn work() -> MutexGuard<'static, Work> {
    WORK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Paint these, the first of them first. What was asked for before and has not been begun is no longer wanted.
pub fn paint(how: How, wanted: Vec<Key>, post: Post<Done>) {
    let mut w = work();
    if w.how.replace(how) != Some(how) {
        w.begun = None;
    }
    w.todo = wanted.into_iter().rev().filter(|k| !w.begun.as_ref().is_some_and(|b| b.contains(k))).collect();
    for _ in w.threads..THREADS.min(w.todo.len()) {
        let post = post.clone();
        // It waits until this is over.
        w.threads += std::thread::Builder::new().name("emojis".into()).spawn(move || go_on(post)).is_ok() as usize;
    }
}
/// Nobody looks at them any more.
pub fn stop() {
    work().todo.clear();
}
/// They are where they can be seen.
pub fn arrived(done: &Done) {
    if let Some(b) = &mut work().begun {
        done.1.iter().for_each(|d| {
            b.remove(&d.0);
        });
    }
}

fn go_on(post: Post<Done>) {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut easel = None;
    let (mut done, mut since): (Option<Done>, _) = (None, Instant::now());
    loop {
        let next = {
            let mut w = work();
            let next = w.todo.pop().zip(w.how);
            match &next {
                Some((k, _)) => {
                    w.begun.get_or_insert_default().insert(k.clone());
                }
                None => w.threads -= 1,
            }
            next
        };
        let how = next.as_ref().map(|n| n.1);
        if let Some(d) = done.take_if(|d| Some(d.0) != how || since.elapsed() > TOGETHER) {
            post(d);
        }
        let Some((key, how)) = next else { break };
        if easel.as_ref().is_none_or(|e: &Easel| e.of != (key.0, how)) {
            easel = Easel::new(key.0, how).ok();
        }
        let painted = easel.as_ref().and_then(|e| e.paint(&key.1).ok());
        let d = done.get_or_insert_with(|| {
            since = Instant::now();
            (how, vec![])
        });
        d.1.push((key, painted));
    }
    drop(easel);
    unsafe { CoUninitialize() };
}

/// Where they are painted, one after the other.
struct Easel {
    of: (u8, How),
    side: u32,
    picture: IWICBitmap,
    target: ID2D1RenderTarget,
    format: IDWriteTextFormat,
    ink: ID2D1SolidColorBrush,
}
impl Easel {
    fn new(size: u8, how: How) -> Result<Easel> {
        // Some are a little wider than they are high.
        let side = (size as f32 * 1.5 * how.scale).round().max(1.0) as u32;
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let picture = wic.CreateBitmap(side, side, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)?;
            let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let pixels = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };
            let target = d2d.CreateWicBitmapRenderTarget(&picture, &D2D1_RENDER_TARGET_PROPERTIES { pixelFormat: pixels, dpiX: 96.0, dpiY: 96.0, ..Default::default() })?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let (weight, style, stretch) = (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL);
            let format = write.CreateTextFormat(w!("Segoe UI Emoji"), None, weight, style, stretch, size as f32 * how.scale, w!("en-us"))?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            let c = how.ink;
            let ink = target.CreateSolidColorBrush(&D2D1_COLOR_F { r: c.r, g: c.g, b: c.b, a: c.a }, None)?;
            Ok(Easel { of: (size, how), side, picture, target, format, ink })
        }
    }
    fn paint(&self, text: &str) -> Result<Pixels> {
        let (text, s): (Vec<u16>, _) = (text.encode_utf16().collect(), self.side as f32);
        let mut bgra = vec![0; (self.side * self.side * 4) as usize];
        unsafe {
            self.target.BeginDraw();
            self.target.Clear(None);
            let all = D2D_RECT_F { left: 0.0, top: 0.0, right: s, bottom: s };
            self.target.DrawText(&text, &self.format, &all, &self.ink, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, DWRITE_MEASURING_MODE_NATURAL);
            self.target.EndDraw(None, None)?;
            self.picture.CopyPixels(std::ptr::null(), self.side * 4, &mut bgra)?;
        }
        Ok(Pixels { w: self.side, h: self.side, bgra })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{mpsc, Arc};

    #[test]
    fn they_arrive_in_colour_and_none_is_painted_twice() {
        let how = How { scale: 1.5, ink: Color::WHITE };
        let key = |t: &str| (25, t.to_string());
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let post: Post<Done> = Arc::new(move |d| tx.lock().unwrap().send(d).unwrap());
        let asked = ["😀", "❤️", "🧑‍🚒", "➡️", "no emoji"];
        paint(how, asked.map(key).to_vec(), post.clone());
        // The same page is painted again before anything has come.
        paint(how, asked.map(key).to_vec(), post);
        let mut all: Vec<(Key, Option<Pixels>)> = vec![];
        while all.len() < asked.len() {
            let d = rx.recv_timeout(Duration::from_secs(20)).expect("they come");
            assert_eq!(d.0, how);
            arrived(&d);
            all.extend(d.1);
        }
        let mut names: Vec<&str> = all.iter().map(|d| d.0 .1.as_str()).collect();
        names.sort_unstable();
        let mut once = asked;
        once.sort_unstable();
        assert_eq!(names, once);
        for ((_, name), p) in &all {
            let p = p.as_ref().unwrap();
            assert_eq!((p.w, p.h, p.bgra.len()), (56, 56, 56 * 56 * 4));
            let dots = || p.bgra.as_chunks::<4>().0.iter();
            assert!(dots().any(|d| d[3] > 200), "{name}");
            // Blue, green and red are not the same: it has colours. Letters have that of the ink.
            assert_eq!(dots().any(|d| d[0].abs_diff(d[2]) > 60), name != "no emoji", "{name}");
        }
        assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
        let w = work();
        assert!(w.todo.is_empty() && w.begun.as_ref().is_some_and(|b| b.is_empty()) && w.threads == 0);
    }
}
