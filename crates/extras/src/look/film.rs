//! Videos and music, played by Windows. What is on the screen is handed to the compositor as it is, so nothing of ours runs for
//! each picture.
use smooth_platform::Post;
use std::time::Duration;
use windows::core::*;
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Media::Core::MediaSource;
use windows::Media::Playback::*;
use windows::Storage::StorageFile;
use windows::UI::Composition::{Compositor, ICompositionSurface};

/// What comes to pass while it plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// It can be played: as wide and high as this, or neither if there is only sound, and so many seconds long.
    Ready { size: (u32, u32), length: f64 },
    /// It plays, or it has stopped.
    Plays(bool),
    /// It is over, and stands at its end.
    Ended,
    /// Windows cannot play it.
    Failed,
}

pub struct Film {
    player: MediaPlayer,
}
impl Film {
    /// Slow, so not for the thread of the interface.
    pub fn open(path: &str, plays: bool, post: Post<Event>) -> Result<Film> {
        let player = MediaPlayer::new()?;
        // The keys for music go on to whatever plays music.
        player.CommandManager()?.SetIsEnabled(false)?;
        player.SetAudioCategory(MediaPlayerAudioCategory::Movie)?;
        player.SetAutoPlay(plays)?;
        let p = post.clone();
        player.MediaOpened(&TypedEventHandler::new(move |m: Ref<MediaPlayer>, _| {
            let s = m.ok()?.PlaybackSession()?;
            p(Event::Ready { size: (s.NaturalVideoWidth()?, s.NaturalVideoHeight()?), length: seconds(s.NaturalDuration()?) });
            Ok(())
        }))?;
        let p = post.clone();
        player.MediaEnded(&TypedEventHandler::new(move |_, _| {
            p(Event::Ended);
            Ok(())
        }))?;
        let p = post.clone();
        player.MediaFailed(&TypedEventHandler::new(move |_, _| {
            p(Event::Failed);
            Ok(())
        }))?;
        player.PlaybackSession()?.PlaybackStateChanged(&TypedEventHandler::new(move |s: Ref<MediaPlaybackSession>, _| {
            match s.ok()?.PlaybackState()? {
                MediaPlaybackState::Playing => post(Event::Plays(true)),
                MediaPlaybackState::Paused => post(Event::Plays(false)),
                _ => {}
            }
            Ok(())
        }))?;
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path))?.join()?;
        player.SetSource(&MediaSource::CreateFromStorageFile(&file)?)?;
        Ok(Film { player })
    }
    /// What it shows, for the compositor. It follows by itself.
    pub fn picture(&self, c: &Compositor, (w, h): (f32, f32)) -> Result<ICompositionSurface> {
        self.player.SetSurfaceSize(windows::Foundation::Size { Width: w.max(1.0), Height: h.max(1.0) })?;
        self.player.GetSurface(c)?.CompositionSurface()
    }
    pub fn play(&self, on: bool) {
        let _ = if on { self.player.Play() } else { self.player.Pause() };
    }
    /// Where it is, in seconds.
    pub fn at(&self) -> f64 {
        self.player.PlaybackSession().and_then(|s| s.Position()).map_or(0.0, seconds)
    }
    pub fn go(&self, to: f64) {
        let _ = self.player.PlaybackSession().and_then(|s| s.SetPosition(TimeSpan::from(Duration::from_secs_f64(to.clamp(0.0, 1e6)))));
    }
    pub fn mute(&self, on: bool) {
        let _ = self.player.SetIsMuted(on);
    }
}
impl Drop for Film {
    fn drop(&mut self) {
        let _ = self.player.Pause();
        let _ = self.player.Close();
    }
}
fn seconds(t: TimeSpan) -> f64 {
    t.Duration as f64 / 1e7
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::sync::Arc;

    /// Half a second of nothing to hear.
    pub fn silence() -> Vec<u8> {
        let n = 8000u32;
        let mut b = b"RIFF".to_vec();
        b.extend((36 + n).to_le_bytes());
        b.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
        b.extend(8000u32.to_le_bytes());
        b.extend(16_000u32.to_le_bytes());
        b.extend(b"\x02\0\x10\0data");
        b.extend(n.to_le_bytes());
        b.resize(44 + n as usize, 0);
        b
    }

    /// Needs what plays sound, which a machine for tests may not have.
    #[test]
    #[ignore]
    fn sound_says_how_long_it_is() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let at = std::env::temp_dir().join(format!("smooth-film-{}.wav", std::process::id()));
        std::fs::write(&at, silence()).unwrap();
        let (tx, rx) = channel();
        let f = Film::open(&at.to_string_lossy(), false, Arc::new(move |e| tx.send(e).unwrap_or_default())).unwrap();
        let wait = |e: Event| while rx.recv_timeout(Duration::from_secs(10)).expect("never came") != e {};
        wait(Event::Ready { size: (0, 0), length: 0.5 });
        f.play(true);
        wait(Event::Plays(true));
        wait(Event::Ended);
        drop(f);
        let _ = std::fs::remove_file(&at);
    }
}
