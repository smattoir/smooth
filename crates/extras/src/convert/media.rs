//! Sounds and films into other formats, with what Windows has for it.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.
use super::{To, Why};
use crate::lang::xt;
use crate::look::pages::storage;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::time::Duration;
use windows::core::Result;
use windows::Media::MediaProperties::{AudioEncodingQuality, MediaEncodingProfile, VideoEncodingQuality};
use windows::Media::Transcoding::{MediaTranscoder, TranscodeFailureReason};
use windows::Storage::StorageFile;
use windows_future::{AsyncActionProgressHandler, AsyncActionWithProgressCompletedHandler, AsyncStatus};

/// How often it is looked whether it should stop.
const LOOK: Duration = Duration::from_millis(100);
/// The short side of a smaller film.
const SMALL: f64 = 720.0;

fn profile(to: To) -> Result<MediaEncodingProfile> {
    match to {
        To::Mp3 => MediaEncodingProfile::CreateMp3(AudioEncodingQuality::High),
        To::M4a => MediaEncodingProfile::CreateM4a(AudioEncodingQuality::High),
        To::Flac => MediaEncodingProfile::CreateFlac(AudioEncodingQuality::High),
        To::Mp4 => MediaEncodingProfile::CreateMp4(VideoEncodingQuality::Auto),
        To::Mp4Small => MediaEncodingProfile::CreateMp4(VideoEncodingQuality::HD720p),
        _ => MediaEncodingProfile::CreateWav(AudioEncodingQuality::High),
    }
}
/// The size of a smaller film, upright or not. One that is small already is not blown up, and only even numbers can be written.
fn small_size(w: u32, h: u32) -> (u32, u32) {
    let k = (SMALL / w.min(h).max(1) as f64).min(1.0);
    let even = |v: u32| ((v as f64 * k / 2.0).round() as u32 * 2).max(2);
    (even(w), even(h))
}
/// How many bits each second gets: as many for a pixel as it had, or else the smaller film would not take less room.
fn small_rate(rate: u32, own: (u32, u32), new: (u32, u32)) -> u32 {
    let pixels = |s: (u32, u32)| s.0.max(1) as f64 * s.1.max(1) as f64;
    (rate as f64 * (pixels(new) / pixels(own)).min(1.0)) as u32
}
/// Make the smaller film in the shape of the one it comes from.
fn fit(profile: &MediaEncodingProfile, from: &StorageFile) -> Result<()> {
    let own = MediaEncodingProfile::CreateFromFileAsync(from)?.join()?.Video()?;
    let made = profile.Video()?;
    let (w, h) = (own.Width()?, own.Height()?);
    if w == 0 || h == 0 {
        return Ok(());
    }
    let new = small_size(w, h);
    made.SetWidth(new.0)?;
    made.SetHeight(new.1)?;
    let rate = small_rate(own.Bitrate()?, (w, h), new);
    if rate > 0 {
        made.SetBitrate(rate.min(made.Bitrate()?))?;
    }
    Ok(())
}

fn failed() -> &'static str {
    xt("That file cannot be converted")
}
/// Fill `into`, which is there and empty, from `from`.
pub fn convert(from: &Path, into: &Path, to: To, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> std::result::Result<(), Why> {
    run(from, into, to, stop, progress).unwrap_or(Err(Some(failed())))
}
fn run(from: &Path, into: &Path, to: To, stop: &AtomicBool, progress: &(dyn Fn(f32) + Sync)) -> Result<std::result::Result<(), Why>> {
    let (from, into) = (storage(&from.to_string_lossy())?, storage(&into.to_string_lossy())?);
    let profile = profile(to)?;
    if to == To::Mp4Small {
        fit(&profile, &from)?;
    }
    let ready = MediaTranscoder::new()?.PrepareFileTranscodeAsync(&from, &into, &profile)?.join()?;
    if !ready.CanTranscode()? {
        return Ok(Err(Some(match ready.FailureReason()? {
            TranscodeFailureReason::CodecNotFound => xt("Windows cannot play this kind of file"),
            TranscodeFailureReason::InvalidProfile => xt("That file cannot be made into this format"),
            _ => failed(),
        })));
    }
    enum Word {
        Part(f64),
        Over(AsyncStatus),
    }
    let job = ready.TranscodeAsync()?;
    let (say, hear) = channel();
    let over = say.clone();
    job.SetProgress(&AsyncActionProgressHandler::<f64>::new(move |_, p| {
        let _ = say.send(Word::Part(*p));
        Ok(())
    }))?;
    job.SetCompleted(&AsyncActionWithProgressCompletedHandler::new(move |_, s| {
        let _ = over.send(Word::Over(s));
        Ok(())
    }))?;
    let mut stopping = false;
    loop {
        match hear.recv_timeout(LOOK) {
            Ok(Word::Part(p)) => progress((p / 100.0).clamp(0.0, 1.0) as f32),
            Ok(Word::Over(AsyncStatus::Completed)) => return Ok(Ok(())),
            Ok(Word::Over(_)) if stopping => return Ok(Err(None)),
            Ok(Word::Over(_)) | Err(RecvTimeoutError::Disconnected) => return Ok(Err(Some(failed()))),
            Err(RecvTimeoutError::Timeout) => {}
        }
        if !stopping && stop.load(Relaxed) {
            stopping = true;
            job.Cancel()?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::folder;
    use super::super::{convert as convert_files, Kind, Outcome};
    use super::*;

    /// Half a second of a tone.
    fn tone() -> Vec<u8> {
        let data: Vec<u8> = (0..22_050).flat_map(|i| (((i as f64 * 0.06).sin() * 8_000.0) as i16).to_le_bytes()).collect();
        let mut b = b"RIFF".to_vec();
        b.extend((36 + data.len() as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend([16u32.to_le_bytes(), [1, 0, 1, 0], 44_100u32.to_le_bytes(), 88_200u32.to_le_bytes(), [2, 0, 16, 0]].concat());
        b.extend(b"data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        b
    }
    fn one(p: &Path) -> Vec<String> {
        vec![p.to_string_lossy().into_owned()]
    }

    #[test]
    fn a_sound_becomes_everything_that_is_offered_for_sounds() {
        let dir = folder("media");
        let from = dir.join("tone.wav");
        std::fs::write(&from, tone()).unwrap();
        let go = AtomicBool::new(false);
        for to in [To::Mp3, To::M4a, To::Flac, To::Wav] {
            let o = convert_files(&one(&from), Kind::Sound, to, &go, &|_| {});
            assert_eq!((o.made.len(), o.why), (1, ""), "{to:?}");
            assert!(o.made[0].ends_with(to.ending()) && std::fs::metadata(&o.made[0]).unwrap().len() > 1_000, "{to:?}");
        }
        // No sound at all: it says why, and nothing stays behind.
        let bad = dir.join("bad.mp3");
        std::fs::write(&bad, b"no sound here").unwrap();
        let o = convert_files(&one(&bad), Kind::Sound, To::Wav, &go, &|_| {});
        assert!(o.made.is_empty() && o.failed == one(&bad) && !o.why.is_empty());
        // The five sounds and the bad one, as they were.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 6);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn a_smaller_film_keeps_its_shape() {
        assert_eq!([small_size(1920, 1080), small_size(1080, 1920), small_size(2560, 1080)], [(1280, 720), (720, 1280), (1706, 720)]);
        // Small already: as it is, but even.
        assert_eq!(small_size(640, 360), (640, 360));
        assert_eq!(small_size(641, 361).0 % 2, 0);
        assert_eq!(small_rate(9_000_000, (1920, 1080), (1280, 720)), 4_000_000);
        assert_eq!(small_rate(1_000_000, (640, 360), (640, 360)), 1_000_000);
    }
    /// By hand. The film at SMOOTH_FILM becomes everything that is offered for films, and to stop leaves nothing behind.
    #[test]
    #[ignore]
    fn a_film_is_converted_and_can_be_stopped() {
        let from = std::path::PathBuf::from(std::env::var("SMOOTH_FILM").expect("SMOOTH_FILM"));
        let dir = folder("film");
        let own = dir.join(from.file_name().unwrap());
        std::fs::copy(&from, &own).unwrap();
        let go = AtomicBool::new(false);
        for to in [To::Mp4Small, To::Mp4, To::Mp3, To::Wav] {
            let (steps, since) = (std::sync::atomic::AtomicU32::new(0), std::time::Instant::now());
            let o = convert_files(&one(&own), Kind::Video, to, &go, &|_| {
                steps.fetch_add(1, Relaxed);
            });
            assert_eq!((o.made.len(), o.why), (1, ""), "{to:?}");
            println!("{to:?}: {steps:?} steps, {:?}, {} bytes", since.elapsed(), std::fs::metadata(&o.made[0]).unwrap().len());
        }
        let before = std::fs::read_dir(&dir).unwrap().count();
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                go.store(true, Relaxed);
            });
            assert_eq!(convert_files(&one(&own), Kind::Video, To::Mp4Small, &go, &|_| {}), Outcome { stopped: true, ..Default::default() });
        });
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), before);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
