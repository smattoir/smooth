//! A scene may travel between PCs. Automation, app names and local paths never travel.
use super::Yours;
use crate::walls::sources;
use serde::{Deserialize, Serialize};
use smooth_core::color::Color;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effect {
    #[default]
    Off,
    Rain,
    Snow,
    Particles,
    Parallax,
}

impl Effect {
    pub const ALL: [Self; 5] = [Self::Off, Self::Rain, Self::Snow, Self::Particles, Self::Parallax];
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scene {
    pub theme: Yours,
    pub wall: Option<String>,
    pub effect: Effect,
    pub reactive: bool,
    pub dim: bool,
    pub smart: bool,
}

pub fn public_picture(id: &str) -> bool {
    sources::plain(id) && sources::address(id, (1920, 1080), false).is_some() && id.split_once(['-', '.']).is_some_and(|(_, tail)| !tail.is_empty())
}

impl Scene {
    /// Share a colour snapshot plus an explicit follow flag. Never serialize the whole profile.
    pub fn code(&self, accent: Color) -> String {
        let wall = self.wall.as_deref().filter(|id| public_picture(id)).unwrap_or("");
        let flags = self.reactive as u8 | (self.dim as u8) << 1 | (self.smart as u8) << 2;
        format!("scene1|{}|{}|{flags}|{wall}", self.theme.code(accent), self.effect as u8)
    }
    pub fn read(text: &str) -> Option<Self> {
        if text.len() > 220 {
            return None;
        }
        let mut fields = text.trim().strip_prefix("scene1|")?.split('|');
        let code = fields.next()?;
        if code.len() != 48 || !code.starts_with("opaline-") {
            return None;
        }
        let theme = Yours::from_code(code)?;
        let effect = *Effect::ALL.get(fields.next()?.parse::<usize>().ok()?)?;
        let flags = fields.next()?.parse::<u8>().ok()?;
        let id = fields.next()?;
        if fields.next().is_some() || flags > 7 || !id.is_empty() && !public_picture(id) {
            return None;
        }
        Some(Self { theme, wall: (!id.is_empty()).then(|| id.to_owned()), effect, reactive: flags & 1 != 0, dim: flags & 2 != 0, smart: flags & 4 != 0 })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Slot {
    pub scene: Scene,
    /// Local only. A deliberate Apply can place windows that are already open.
    pub workspace: Option<u8>,
    pub hour: Option<u8>,
    pub mode: Option<u8>,
}

pub type Library = std::collections::BTreeMap<u8, Slot>;
pub const SLOTS: u8 = 12;

/// An active mode wins over the clock. Carry the last scheduled scene across midnight.
pub fn due(library: &Library, mode: Option<u8>, hour: u8) -> Option<u8> {
    let mut timed: Option<(u8, u8)> = None;
    for (&n, slot) in library.range(..SLOTS) {
        if mode.is_some_and(|m| m < 4 && slot.mode == Some(m)) {
            return Some(n);
        }
        if let Some(h) = slot.hour.filter(|h| *h < 24) {
            let since = (hour % 24 + 24 - h) % 24;
            if timed.is_none_or(|old| (since, n) < old) {
                timed = Some((since, n));
            }
        }
    }
    timed.map(|(_, n)| n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::{color::rgb, config::Config};
    #[test]
    fn public_scene_can_travel_without_local_state() {
        let mut c = Config::default();
        c.look.accent = "#88aaff".into();
        for effect in Effect::ALL {
            let mut s = Scene { theme: Yours::of(&c), effect, wall: Some("ps-231".into()), smart: true, dim: true, reactive: true };
            let code = s.code(rgb(0x88aaff));
            let decoded = Scene::read(&code).unwrap();
            assert_eq!(decoded.code(rgb(0x88aaff)), code);
            for bad in ["../secret", "we-123", "cv-abc", "https://example.test/a", "na-X|extra", "OHR...hidden", r"C:\private"] {
                assert!(Scene::read(&code.replace("ps-231", bad)).is_none());
                s.wall = Some(bad.into());
                assert!(Scene::read(&s.code(rgb(0))).unwrap().wall.is_none());
            }
            assert!(Scene::read(&code.replace("|7|", "|8|")).is_none());
        }
    }
    #[test]
    fn modes_override_hours_and_schedules_wrap_at_midnight() {
        let mut slots = Library::new();
        assert_eq!(due(&slots, None, 6), None);
        for (n, h, m) in [(0, Some(8), None), (1, Some(21), None), (2, None, Some(3)), (3, Some(77), None), (18, Some(11), None)] {
            slots.insert(n, Slot { hour: h, mode: m, ..Default::default() });
        }
        assert_eq!(due(&slots, None, 7), Some(1));
        assert_eq!(due(&slots, None, 8), Some(0));
        assert_eq!(due(&slots, Some(0), 11), Some(0));
        assert_eq!(due(&slots, Some(3), 11), Some(2));
        assert_eq!(due(&slots, None, 21), Some(1));
    }
}
