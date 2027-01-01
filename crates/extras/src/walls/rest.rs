//! Still compositions for the screensaver and lock screen. No desktop action lives here.
use super::Trouble;
use crate::kept::rest::{valid_id, Composition, Image, Layout};
use smooth_platform::image::{self, Pixels};
use smooth_platform::util;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

const MAX_SIDE: u32 = 8192;
const MAX_PIXELS: u64 = 7680 * 4320;
const MAX_LOCAL_BYTES: u64 = 50 * 1024 * 1024;
const MAX_LOCAL_SIDE: u32 = 4096;
static CACHE_LOCK: Mutex<()> = Mutex::new(());
static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

fn checked_size((w, h): (u32, u32)) -> Result<usize, Trouble> {
    let pixels = u64::from(w) * u64::from(h);
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE || pixels > MAX_PIXELS {
        return Err(Trouble::NotSaved);
    }
    usize::try_from(pixels * 4).map_err(|_| Trouble::NotSaved)
}

fn validate(c: &Composition) -> Result<(), Trouble> {
    for index in 0..c.layout.count() {
        if c.slot(index).and_then(|image| image.id.as_deref()).is_some_and(|id| !valid_id(id)) {
            return Err(Trouble::Offline);
        }
    }
    Ok(())
}

fn cache_dir() -> PathBuf {
    util::data_dir().join("compositions").join("images")
}

fn cached(id: &str, allow_fetch: bool) -> Result<Pixels, Trouble> {
    cached_in(id, allow_fetch, &cache_dir())
}

fn cached_in(id: &str, allow_fetch: bool, cache: &Path) -> Result<Pixels, Trouble> {
    // Validate before constructing a path, even when a caller bypasses `render`.
    if !valid_id(id) {
        return Err(Trouble::Offline);
    }
    let _guard = CACHE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let local = id.starts_with("local-");
    let path = cache.join(format!("{id}.{}", if local { "png" } else { "jpg" }));
    let corrupted = if path.is_file() {
        match image::load(&path.to_string_lossy(), MAX_SIDE) {
            Ok(pixels) => return Ok(pixels),
            Err(_) if local || !allow_fetch => return Err(Trouble::NotSaved),
            Err(_) => true,
        }
    } else {
        false
    };
    if local || !allow_fetch {
        return Err(Trouble::Offline);
    }
    let bytes = super::fetched(id, (3840, 2160), false)?;
    let pixels = image::decode(&bytes, MAX_SIDE).map_err(|_| Trouble::Offline)?;
    fs::create_dir_all(cache).map_err(|_| Trouble::NotSaved)?;
    store_cached(&path, &bytes, corrupted)?;
    Ok(pixels)
}

/// Copy a chosen photo into the private composition cache as a normalized PNG.
/// The returned ID contains no part of the original path and is never fetched online.
pub fn import_local(path: &Path) -> Result<String, Trouble> {
    import_local_into(path, &cache_dir())
}

fn import_local_into(path: &Path, cache: &Path) -> Result<String, Trouble> {
    let bytes = fs::metadata(path).map_err(|_| Trouble::Offline)?.len();
    if bytes == 0 || bytes > MAX_LOCAL_BYTES {
        return Err(Trouble::NotSaved);
    }
    let pixels = image::load(&path.to_string_lossy(), MAX_LOCAL_SIDE).map_err(|_| Trouble::Offline)?;
    if pixels.w == 0 || pixels.h == 0 || u64::from(pixels.w) * u64::from(pixels.h) > MAX_PIXELS {
        return Err(Trouble::NotSaved);
    }
    let png = image::png(&pixels).map_err(|_| Trouble::NotSaved)?;
    fs::create_dir_all(cache).map_err(|_| Trouble::NotSaved)?;
    for _ in 0..32 {
        let id = format!("local-{:032x}", util::random_id().map_err(|_| Trouble::NotSaved)?);
        match write_new(&cache.join(format!("{id}.png")), &png) {
            Ok(()) => return Ok(id),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err(Trouble::NotSaved),
        }
    }
    Err(Trouble::NotSaved)
}

/// Remove a newly imported copy only when its picker result became stale.
pub fn discard_local(id: &str) {
    if id.starts_with("local-") && valid_id(id) {
        let _ = fs::remove_file(cache_dir().join(format!("{id}.png")));
    }
}

fn store_cached(path: &Path, bytes: &[u8], replace_corrupt: bool) -> Result<(), Trouble> {
    let suffix = format!("{}.{}", std::process::id(), NEXT_FILE.fetch_add(1, Ordering::Relaxed));
    let temp = path.with_extension(format!("{suffix}.part"));
    write_new(&temp, bytes).map_err(|_| Trouble::NotSaved)?;
    if !replace_corrupt {
        let linked = fs::hard_link(&temp, path).is_ok();
        let _ = fs::remove_file(&temp);
        return linked.then_some(()).ok_or(Trouble::NotSaved);
    }
    let backup = path.with_extension(format!("{suffix}.bak"));
    if fs::rename(path, &backup).is_err() {
        let _ = fs::remove_file(&temp);
        return Err(Trouble::NotSaved);
    }
    if fs::rename(&temp, path).is_err() {
        let _ = fs::rename(&backup, path);
        let _ = fs::remove_file(&temp);
        return Err(Trouble::NotSaved);
    }
    let _ = fs::remove_file(&backup);
    Ok(())
}

fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    if result.is_err() {
        drop(file);
        let _ = fs::remove_file(path);
    }
    result
}

fn source_rect(src: &Pixels, image: &Image, dst: (u32, u32)) -> (f64, f64, f64, f64) {
    let crop = image.crop.normalized();
    let sw = f64::from(src.w);
    let sh = f64::from(src.h);
    let left = sw * f64::from(crop.left.get()) / 100.0;
    let top = sh * f64::from(crop.top.get()) / 100.0;
    let cw = sw * (1.0 - f64::from(crop.left.get() + crop.right.get()) / 100.0);
    let ch = sh * (1.0 - f64::from(crop.top.get() + crop.bottom.get()) / 100.0);
    let scale = (f64::from(dst.0) / cw).max(f64::from(dst.1) / ch) * f64::from(image.zoom.get()) / 100.0;
    let vw = f64::from(dst.0) / scale;
    let vh = f64::from(dst.1) / scale;
    (left + (cw - vw) * f64::from(image.position.x.get()) / 100.0, top + (ch - vh) * f64::from(image.position.y.get()) / 100.0, vw, vh)
}

fn bilinear(src: &Pixels, x: f64, y: f64) -> [u8; 4] {
    let x = x.clamp(0.0, f64::from(src.w - 1));
    let y = y.clamp(0.0, f64::from(src.h - 1));
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(src.w as usize - 1), (y0 + 1).min(src.h as usize - 1));
    let (fx, fy) = (x - x0 as f64, y - y0 as f64);
    let at = |xx: usize, yy: usize, channel: usize| src.bgra[(yy * src.w as usize + xx) * 4 + channel] as f64;
    std::array::from_fn(|channel| {
        let upper = at(x0, y0, channel) * (1.0 - fx) + at(x1, y0, channel) * fx;
        let lower = at(x0, y1, channel) * (1.0 - fx) + at(x1, y1, channel) * fx;
        (upper * (1.0 - fy) + lower * fy).round() as u8
    })
}

fn paint(out: &mut Pixels, rect: (u32, u32, u32, u32), src: &Pixels, framing: &Image) -> Result<(), Trouble> {
    if src.w == 0 || src.h == 0 || src.bgra.len() != checked_size((src.w, src.h))? {
        return Err(Trouble::NotSaved);
    }
    let (x, y, w, h) = rect;
    let (left, top, vw, vh) = source_rect(src, framing, (w, h));
    for dy in 0..h {
        for dx in 0..w {
            let sample = bilinear(src, left + (f64::from(dx) + 0.5) * vw / f64::from(w) - 0.5, top + (f64::from(dy) + 0.5) * vh / f64::from(h) - 0.5);
            let at = (((y + dy) * out.w + x + dx) * 4) as usize;
            out.bgra[at..at + 3].copy_from_slice(&sample[..3]);
            out.bgra[at + 3] = 255;
        }
    }
    Ok(())
}

fn render_with(c: &Composition, size: (u32, u32), mut load: impl FnMut(&str) -> Result<Pixels, Trouble>) -> Result<Pixels, Trouble> {
    validate(c)?;
    let len = checked_size(size)?;
    let (w, h) = size;
    match c.layout {
        Layout::OneImage => {}
        Layout::TwoImages if w.max(h) < 2 => return Err(Trouble::NotSaved),
        Layout::ThreeImages if w < 2 || h < 2 => return Err(Trouble::NotSaved),
        Layout::FourImages if w < 2 || h < 2 => return Err(Trouble::NotSaved),
        _ => {}
    }
    let mut bgra = Vec::new();
    bgra.try_reserve_exact(len).map_err(|_| Trouble::NotSaved)?;
    bgra.resize(len, 0);
    for alpha in bgra.iter_mut().skip(3).step_by(4) {
        *alpha = 255;
    }
    let mut out = Pixels { w: size.0, h: size.1, bgra };
    let left = w / 2;
    let top = h / 2;
    let rects = match c.layout {
        Layout::OneImage => [(0, 0, w, h), (0, 0, 0, 0), (0, 0, 0, 0), (0, 0, 0, 0)],
        Layout::TwoImages if w >= h => [(0, 0, left, h), (left, 0, w - left, h), (0, 0, 0, 0), (0, 0, 0, 0)],
        Layout::TwoImages => [(0, 0, w, top), (0, top, w, h - top), (0, 0, 0, 0), (0, 0, 0, 0)],
        Layout::ThreeImages => [(0, 0, left, h), (left, 0, w - left, top), (left, top, w - left, h - top), (0, 0, 0, 0)],
        Layout::FourImages => [(0, 0, left, top), (left, 0, w - left, top), (0, top, left, h - top), (left, top, w - left, h - top)],
    };
    for (index, rect) in rects.into_iter().enumerate().take(c.layout.count()) {
        let framing = c.slot(index).expect("active composition slot");
        if let Some(id) = framing.id.as_deref() {
            let src = load(id)?;
            paint(&mut out, rect, &src, framing)?;
        }
    }
    let keep = u16::from(100 - c.veil.get());
    if keep < 100 {
        for pixel in out.bgra.as_chunks_mut::<4>().0 {
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * keep + 50) / 100) as u8;
            }
        }
    }
    Ok(out)
}

/// Compose public still images. Fetch missing sources only when explicitly allowed.
/// Call from a COM initialized worker because image decoding uses WIC.
pub fn render(c: &Composition, size: (u32, u32), allow_fetch: bool) -> Result<Pixels, Trouble> {
    render_with(c, size, |id| cached(id, allow_fetch))
}

/// Export one opaque PNG without replacing an earlier export; reads only cached images.
pub fn export(c: &Composition, size: (u32, u32)) -> Result<PathBuf, Trouble> {
    validate(c)?;
    if !c.complete() {
        return Err(Trouble::Offline);
    }
    let pixels = render(c, size, false)?;
    let bytes = image::png(&pixels).map_err(|_| Trouble::NotSaved)?;
    let folder = util::data_dir().join("compositions");
    fs::create_dir_all(&folder).map_err(|_| Trouble::NotSaved)?;
    for _ in 0..32 {
        let path = folder.join(format!("composition-{}-{}.png", util::now(), NEXT_FILE.fetch_add(1, Ordering::Relaxed)));
        match write_new(&path, &bytes) {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err(Trouble::NotSaved),
        }
    }
    Err(Trouble::NotSaved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::rest::{Crop, Percent, Position, Rest, Zoom};

    fn image(w: u32, h: u32, colors: &[[u8; 4]]) -> Pixels {
        Pixels { w, h, bgra: colors.iter().flat_map(|p| *p).collect() }
    }
    fn selected(id: &str) -> Composition {
        Composition { primary: Image { id: Some(id.into()), ..Default::default() }, ..Default::default() }
    }
    #[test]
    fn framing_uses_both_axes_and_zoom() {
        let src = image(3, 3, &[[10, 0, 0, 255], [20, 0, 0, 255], [30, 0, 0, 255], [40, 0, 0, 255], [50, 0, 0, 255], [60, 0, 0, 255], [70, 0, 0, 255], [80, 0, 0, 255], [90, 0, 0, 255]]);
        let mut c = selected("ps-1");
        c.primary.zoom = Zoom::new(300);
        c.primary.position = Position { x: Percent::new(100), y: Percent::new(0) };
        assert_eq!(render_with(&c, (1, 1), |_| Ok(src.clone())).unwrap().bgra[0], 30);
        c.primary.position.y = Percent::new(100);
        assert_eq!(render_with(&c, (1, 1), |_| Ok(src.clone())).unwrap().bgra[0], 90);
    }
    #[test]
    fn portrait_stacks_and_veil_darkens() {
        let mut c = selected("ps-1");
        c.layout = Layout::TwoImages;
        c.secondary.id = Some("ps-2".into());
        c.veil = Percent::new(50);
        let out = render_with(&c, (1, 2), |id| Ok(image(1, 1, &[if id == "ps-1" { [100, 0, 0, 255] } else { [200, 0, 0, 255] }]))).unwrap();
        assert_eq!(out.bgra, [50, 0, 0, 255, 100, 0, 0, 255]);
    }
    #[test]
    fn landscape_places_images_side_by_side_and_empty_preview_is_black() {
        let mut c = selected("ps-1");
        c.layout = Layout::TwoImages;
        let out = render_with(&c, (2, 1), |_| Ok(image(1, 1, &[[77, 0, 0, 255]]))).unwrap();
        assert_eq!(out.bgra, [77, 0, 0, 255, 0, 0, 0, 255]);
    }
    #[test]
    fn three_and_four_image_regions_cover_odd_sizes_and_only_missing_slots_are_black() {
        let mut c = selected("ps-1");
        c.layout = Layout::ThreeImages;
        c.secondary.id = Some("ps-2".into());
        let render = |composition: &Composition| {
            render_with(composition, (5, 3), |id| {
                let color = match id {
                    "ps-1" => 10,
                    "ps-2" => 20,
                    "ps-3" => 30,
                    "ps-4" => 40,
                    _ => panic!("unexpected ID"),
                };
                Ok(image(1, 1, &[[color, 0, 0, 255]]))
            })
            .unwrap()
        };
        let out = render(&c);
        let row = |pixels: &Pixels, y: usize| (0..5).map(|x| pixels.bgra[(y * 5 + x) * 4]).collect::<Vec<_>>();
        assert_eq!(row(&out, 0), [10, 10, 20, 20, 20]);
        assert_eq!(row(&out, 1), [10, 10, 0, 0, 0]);
        assert_eq!(row(&out, 2), [10, 10, 0, 0, 0]);
        c.tertiary.id = Some("ps-3".into());
        let out = render(&c);
        assert_eq!(row(&out, 2), [10, 10, 30, 30, 30]);
        c.layout = Layout::FourImages;
        c.quaternary.id = Some("ps-4".into());
        let out = render(&c);
        assert_eq!(row(&out, 0), [10, 10, 20, 20, 20]);
        assert_eq!(row(&out, 1), [30, 30, 40, 40, 40]);
        assert_eq!(row(&out, 2), [30, 30, 40, 40, 40]);
    }
    #[test]
    fn each_slot_uses_its_own_framing_and_too_small_grids_reject_before_loading() {
        let mut c = selected("ps-1");
        c.layout = Layout::FourImages;
        for index in 1..4 {
            c.slot_mut(index).unwrap().id = Some("ps-1".into());
            c.slot_mut(index).unwrap().position.x = Percent::new(100);
        }
        c.primary.position.x = Percent::new(0);
        let out = render_with(&c, (2, 2), |_| Ok(image(2, 1, &[[10, 0, 0, 255], [90, 0, 0, 255]]))).unwrap();
        assert_eq!((out.bgra[0], out.bgra[4], out.bgra[8], out.bgra[12]), (10, 90, 90, 90));
        for layout in [Layout::ThreeImages, Layout::FourImages] {
            c.layout = layout;
            assert_eq!(render_with(&c, (1, 2), |_| panic!("loaded")), Err(Trouble::NotSaved));
            assert_eq!(render_with(&c, (2, 1), |_| panic!("loaded")), Err(Trouble::NotSaved));
        }
    }
    #[test]
    fn crop_and_bilinear_sampling_are_applied() {
        let mut c = selected("cl-1984.59");
        c.primary.crop = Crop { left: Percent::new(50), ..Default::default() };
        let src = image(4, 1, &[[0, 0, 0, 255], [40, 0, 0, 255], [80, 0, 0, 255], [120, 0, 0, 255]]);
        c.primary.position.x = Percent::new(0);
        assert_eq!(render_with(&c, (1, 1), |_| Ok(src.clone())).unwrap().bgra[0], 80);
        c.primary.position.x = Percent::new(50);
        assert_eq!(render_with(&c, (1, 1), |_| Ok(src.clone())).unwrap().bgra[0], 100);
        c.primary.crop = Crop::default();
        let src = image(2, 1, &[[0, 0, 0, 255], [100, 0, 0, 255]]);
        assert_eq!(render_with(&c, (1, 1), |_| Ok(src.clone())).unwrap().bgra[0], 50);
    }
    #[test]
    fn invalid_ids_and_sizes_reject_before_loading() {
        let mut c = selected("../private");
        assert_eq!(render_with(&c, (2, 2), |_| panic!("loaded")), Err(Trouble::Offline));
        c = selected("ps-1");
        assert_eq!(render_with(&c, (0, 2), |_| panic!("loaded")), Err(Trouble::NotSaved));
        assert_eq!(render_with(&c, (2, 2), |_| Err(Trouble::Offline)), Err(Trouble::Offline));
        assert!(checked_size((3840, 2160)).is_ok());
        assert_eq!(checked_size((8193, 1)), Err(Trouble::NotSaved));
    }
    #[test]
    fn export_rejects_empty_slots_without_creating_a_file() {
        assert_eq!(export(&Composition::default(), (2, 2)), Err(Trouble::Offline));
        let mut c = selected("ps-1");
        c.layout = Layout::TwoImages;
        assert_eq!(export(&c, (2, 2)), Err(Trouble::Offline));
        for layout in [Layout::ThreeImages, Layout::FourImages] {
            c.layout = layout;
            c.secondary.id = Some("ps-2".into());
            assert_eq!(export(&c, (2, 2)), Err(Trouble::Offline));
        }
    }
    #[test]
    fn cache_replace_requires_explicit_recovery() {
        let folder = std::env::temp_dir().join(format!("smooth-rest-test-{}-{}-{}", util::now(), std::process::id(), NEXT_FILE.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir(&folder).unwrap();
        let path = folder.join("ps-1.image");
        fs::write(&path, b"corrupt").unwrap();
        assert_eq!(store_cached(&path, b"fixed", false), Err(Trouble::NotSaved));
        assert_eq!(fs::read(&path).unwrap(), b"corrupt");
        store_cached(&path, b"fixed", true).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"fixed");
        fs::remove_file(path).unwrap();
        fs::remove_dir(folder).unwrap();
    }

    #[test]
    fn local_photo_is_private_and_available_offline_after_source_removal() {
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
        let folder = std::env::temp_dir().join(format!("smooth-local-test-{:032x}", util::random_id().unwrap()));
        fs::create_dir(&folder).unwrap();
        let source = folder.join("private-original.png");
        image::save_png(&source, &image(2, 2, &[[10, 20, 30, 255]; 4])).unwrap();
        let id = import_local_into(&source, &folder).unwrap();
        assert!(valid_id(&id) && id.starts_with("local-") && !id.contains("private"));
        fs::remove_file(&source).unwrap();
        let mut profile = Rest::default();
        profile.screensaver.composition.primary.id = Some(id.clone());
        profile.lock_screen.composition.primary.id = Some(id.clone());
        let read: Rest = serde_json::from_str(&serde_json::to_string(&profile).unwrap()).unwrap();
        assert_eq!(read.screensaver.composition.primary.id.as_deref(), Some(id.as_str()));
        assert_eq!(read.lock_screen.composition.primary.id.as_deref(), Some(id.as_str()));
        assert_eq!(cached_in(&id, false, &folder).unwrap().w, 2);
        let copy = folder.join(format!("{id}.png"));
        fs::remove_file(copy).unwrap();
        assert_eq!(cached_in(&id, true, &folder), Err(Trouble::Offline));
        fs::remove_dir(folder).unwrap();
        unsafe { CoUninitialize() };
    }

    #[test]
    fn local_import_rejects_bad_file_and_bounds_tall_images() {
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap() };
        let folder = std::env::temp_dir().join(format!("smooth-local-test-{:032x}", util::random_id().unwrap()));
        fs::create_dir(&folder).unwrap();
        let source = folder.join("input.png");
        fs::write(&source, b"invalid image").unwrap();
        assert_eq!(import_local_into(&source, &folder), Err(Trouble::Offline));
        fs::remove_file(&source).unwrap();
        image::save_png(&source, &Pixels { w: 1, h: 5000, bgra: vec![30; 5000 * 4] }).unwrap();
        let id = import_local_into(&source, &folder).unwrap();
        let copy = cached_in(&id, false, &folder).unwrap();
        assert!(copy.h <= MAX_LOCAL_SIDE && copy.h > 0);
        fs::remove_file(source).unwrap();
        fs::remove_file(folder.join(format!("{id}.png"))).unwrap();
        fs::remove_dir(folder).unwrap();
        unsafe { CoUninitialize() };
    }
}
