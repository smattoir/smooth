//! Dual-output Soundboard player: decodes MP3/WAV/OGG/FLAC/M4A via Windows Media Foundation (`IMFSourceReader`)
//! to 48 kHz stereo f32 PCM and plays simultaneously to the chosen microphone/virtual-cable output and optional local monitor.
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};

const RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
/// Maximum soundboard clip length (2 minutes) to prevent accidental huge files consuming memory.
const MAX_FRAMES: usize = RATE as usize * 120;

/// Live playback controller. Dropping or calling `stop()` halts every playing clip immediately.
#[derive(Default)]
pub struct Player {
    stop: Arc<AtomicBool>,
    active: Arc<AtomicUsize>,
}
impl Player {
    pub fn playing(&self) -> bool {
        self.active.load(Relaxed) > 0
    }
    pub fn stop(&mut self) {
        self.stop.store(true, Relaxed);
        self.stop = Arc::new(AtomicBool::new(false));
    }
    /// Play `path` to all target device IDs (`""` means Windows default output) with `volume` (0.0..=1.0).
    pub fn play(&mut self, path: String, devices: Vec<String>, volume: f32, on_done: smooth_platform::Post<Option<String>>) {
        let stop = self.stop.clone();
        let active = self.active.clone();
        active.fetch_add(1, Relaxed);
        std::thread::spawn(move || {
            let err = run_clip(&path, &devices, volume.clamp(0.0, 1.0), &stop).err();
            active.fetch_sub(1, Relaxed);
            on_done(err);
        });
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

/// Decode any Windows-supported audio file to interleaved 48 kHz stereo `f32` samples.
pub fn decode_pcm(path: &str) -> Result<Vec<f32>, String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let res = (|| -> Result<Vec<f32>, String> {
            MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET).map_err(|e| e.message())?;
            let out = decode_inner(path);
            let _ = MFShutdown();
            out
        })();
        CoUninitialize();
        res
    }
}

unsafe fn decode_inner(path: &str) -> Result<Vec<f32>, String> {
    let url = HSTRING::from(path);
    let reader: IMFSourceReader = MFCreateSourceReaderFromURL(&url, None).map_err(|e| e.message())?;
    reader.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false).map_err(|e| e.message())?;
    reader.SetStreamSelection(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, true).map_err(|e| e.message())?;

    let mt: IMFMediaType = MFCreateMediaType().map_err(|e| e.message())?;
    mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).map_err(|e| e.message())?;
    mt.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float).map_err(|e| e.message())?;
    mt.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, CHANNELS as u32).map_err(|e| e.message())?;
    mt.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE).map_err(|e| e.message())?;
    mt.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 32).map_err(|e| e.message())?;
    reader.SetCurrentMediaType(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, None, &mt).map_err(|e| e.message())?;

    let mut pcm: Vec<f32> = Vec::new();
    let max_samples = MAX_FRAMES * CHANNELS as usize;
    loop {
        let mut flags = 0u32;
        let mut sample = None;
        reader.ReadSample(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32, 0, None, Some(&mut flags), None, Some(&mut sample)).map_err(|e| e.message())?;
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            break;
        }
        let Some(sample) = sample else { continue };
        let buf = sample.ConvertToContiguousBuffer().map_err(|e| e.message())?;
        let mut ptr = std::ptr::null_mut();
        let mut len = 0u32;
        buf.Lock(&mut ptr, None, Some(&mut len)).map_err(|e| e.message())?;
        let count = (len as usize) / 4;
        if count > 0 && !ptr.is_null() {
            let slice = std::slice::from_raw_parts(ptr as *const f32, count);
            let take = slice.len().min(max_samples.saturating_sub(pcm.len()));
            pcm.extend_from_slice(&slice[..take]);
        }
        let _ = buf.Unlock();
        if pcm.len() >= max_samples {
            break;
        }
    }
    if pcm.is_empty() {
        return Err("empty".into());
    }
    Ok(pcm)
}

fn run_clip(path: &str, devices: &[String], volume: f32, stop: &Arc<AtomicBool>) -> Result<(), String> {
    let mut pcm = decode_pcm(path)?;
    if volume < 0.999 {
        for s in &mut pcm {
            *s *= volume;
        }
    }
    let pcm = Arc::new(pcm);
    let mut uniq: Vec<String> = vec![];
    for d in devices {
        if !uniq.iter().any(|u| u == d) {
            uniq.push(d.clone());
        }
    }
    if uniq.is_empty() {
        uniq.push(String::new());
    }
    let handles: Vec<_> = uniq
        .into_iter()
        .map(|dev| {
            let pcm = pcm.clone();
            let stop = stop.clone();
            std::thread::spawn(move || play_on_device(&dev, &pcm, &stop))
        })
        .collect();
    let mut any_ok = false;
    let mut last_err = None;
    for h in handles {
        match h.join() {
            Ok(Ok(())) => any_ok = true,
            Ok(Err(e)) => last_err = Some(e),
            Err(_) => last_err = Some("thread".into()),
        }
    }
    if any_ok {
        Ok(())
    } else {
        Err(last_err.unwrap_or_else(|| "no output".into()))
    }
}

fn play_on_device(device_id: &str, pcm: &[f32], stop: &AtomicBool) -> Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let res = play_wasapi(device_id, pcm, stop);
        CoUninitialize();
        res
    }
}

unsafe fn play_wasapi(device_id: &str, pcm: &[f32], stop: &AtomicBool) -> Result<(), String> {
    let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| e.message())?;
    let device = if device_id.is_empty() {
        enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia).map_err(|e| e.message())?
    } else {
        let w = HSTRING::from(device_id);
        enumerator.GetDevice(PCWSTR(w.as_ptr())).map_err(|e| e.message())?
    };
    let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(|e| e.message())?;
    let fmt = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_IEEE_FLOAT,
        nChannels: CHANNELS,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * CHANNELS as u32 * 4,
        nBlockAlign: CHANNELS * 4,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    // 100 ms buffer in 100-ns units.
    client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 1_000_000, 0, &fmt, None).map_err(|e| e.message())?;
    let buf_frames = client.GetBufferSize().map_err(|e| e.message())? as usize;
    let render: IAudioRenderClient = client.GetService().map_err(|e| e.message())?;
    client.Start().map_err(|e| e.message())?;

    let total_frames = pcm.len() / CHANNELS as usize;
    let mut pos = 0usize;
    while pos < total_frames && !stop.load(Relaxed) {
        let pad = client.GetCurrentPadding().map_err(|e| e.message())? as usize;
        let avail = buf_frames.saturating_sub(pad);
        if avail == 0 {
            std::thread::sleep(Duration::from_millis(8));
            continue;
        }
        let n = avail.min(total_frames - pos);
        let dst = render.GetBuffer(n as u32).map_err(|e| e.message())?;
        let src = &pcm[pos * CHANNELS as usize..(pos + n) * CHANNELS as usize];
        std::ptr::copy_nonoverlapping(src.as_ptr(), dst as *mut f32, src.len());
        render.ReleaseBuffer(n as u32, 0).map_err(|e| e.message())?;
        pos += n;
    }
    // Wait for remaining buffered frames to drain unless stopped early.
    while !stop.load(Relaxed) {
        if client.GetCurrentPadding().unwrap_or(0) == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = client.Stop();
    Ok(())
}
