//! Local compositions for Opaline's screensaver and the Windows lock background.
//! Image IDs refer to still gallery pictures or private local composition copies.
use super::scene;
use serde::{
    de::{DeserializeOwned, IgnoredAny, MapAccess, SeqAccess, Visitor},
    Deserialize, Deserializer, Serialize, Serializer,
};
use serde_json::Value;
use std::fmt;

/// A damaged optional setting must not prevent the rest of the profile from loading.
pub(crate) fn deserialize_or_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let value = Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

fn bounded_number(value: Value, default: u64, min: u64, max: u64) -> u64 {
    value.as_u64().map(|n| n.clamp(min, max)).or_else(|| value.as_i64().map(|n| if n < 0 { min } else { (n as u64).clamp(min, max) })).unwrap_or(default)
}

/// A percentage stored as a number and clamped when older or edited JSON is loaded.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Percent(u8);

impl Percent {
    pub fn new(value: u8) -> Self {
        Self(value.min(100))
    }

    pub fn get(self) -> u8 {
        self.0
    }
}

impl<'de> Deserialize<'de> for Percent {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self::new(bounded_number(Value::deserialize(deserializer)?, 0, 0, 100) as u8))
    }
}

/// Image magnification, from 100% to 400%.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Zoom(u16);

impl Default for Zoom {
    fn default() -> Self {
        Self(100)
    }
}

impl Zoom {
    pub fn new(value: u16) -> Self {
        Self(value.clamp(100, 400))
    }

    pub fn get(self) -> u16 {
        self.0
    }
}

impl<'de> Deserialize<'de> for Zoom {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self::new(bounded_number(Value::deserialize(deserializer)?, 100, 100, 400) as u16))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Position {
    #[serde(deserialize_with = "deserialize_position_percent")]
    pub x: Percent,
    #[serde(deserialize_with = "deserialize_position_percent")]
    pub y: Percent,
}

impl Default for Position {
    fn default() -> Self {
        Self { x: Percent::new(50), y: Percent::new(50) }
    }
}

fn deserialize_position_percent<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Percent, D::Error> {
    Ok(Percent::new(bounded_number(Value::deserialize(deserializer)?, 50, 0, 100) as u8))
}

/// Percentages trimmed from each edge of the source image.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "RawCrop")]
pub struct Crop {
    pub left: Percent,
    pub top: Percent,
    pub right: Percent,
    pub bottom: Percent,
}

impl Crop {
    /// Keep at least one percent of the source image on each axis.
    pub fn normalized(mut self) -> Self {
        self.left = Percent::new(self.left.get().min(99));
        self.top = Percent::new(self.top.get().min(99));
        self.right = Percent::new(self.right.get().min(99 - self.left.get()));
        self.bottom = Percent::new(self.bottom.get().min(99 - self.top.get()));
        self
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawCrop {
    #[serde(deserialize_with = "deserialize_or_default")]
    left: Percent,
    #[serde(deserialize_with = "deserialize_or_default")]
    top: Percent,
    #[serde(deserialize_with = "deserialize_or_default")]
    right: Percent,
    #[serde(deserialize_with = "deserialize_or_default")]
    bottom: Percent,
}

impl From<RawCrop> for Crop {
    fn from(raw: RawCrop) -> Self {
        Self { left: raw.left, top: raw.top, right: raw.right, bottom: raw.bottom }.normalized()
    }
}

/// Only public still pictures supported by the gallery can be composed.
pub fn valid_id(id: &str) -> bool {
    if let Some(hex) = id.strip_prefix("local-") {
        return hex.len() == 32 && hex.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase());
    }
    if !scene::public_picture(id) {
        return false;
    }
    if let Some(n) = id.strip_prefix("ps-") {
        return n.parse::<u32>().is_ok();
    }
    if let Some(n) = id.strip_prefix("cl-") {
        return !n.is_empty() && !n.starts_with('.') && !n.ends_with('.') && n.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    }
    if let Some(n) = id.strip_prefix("wh-") {
        return n.rsplit_once('-').is_some_and(|(name, ext)| name.len() >= 4 && name.bytes().all(|b| b.is_ascii_alphanumeric()) && matches!(ext, "jpg" | "png"));
    }
    ["OHR.", "na-"].iter().any(|prefix| id.strip_prefix(prefix).is_some_and(|tail| !tail.is_empty()))
}

fn deserialize_id<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_str().filter(|id| valid_id(id)).map(str::to_owned))
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Image {
    /// Gallery ID or opaque local composition ID; an absent ID leaves this slot empty.
    #[serde(deserialize_with = "deserialize_id")]
    pub id: Option<String>,
    #[serde(deserialize_with = "deserialize_or_default")]
    pub position: Position,
    #[serde(deserialize_with = "deserialize_or_default")]
    pub crop: Crop,
    #[serde(deserialize_with = "deserialize_or_default")]
    pub zoom: Zoom,
    /// Optional framing overrides for stable display keys; the source ID is shared.
    #[serde(default, deserialize_with = "deserialize_display_framings", serialize_with = "serialize_display_framings")]
    pub display_framings: Vec<DisplayFraming>,
}

const MAX_DISPLAY_FRAMINGS: usize = 16;
const MAX_DISPLAY_KEY_BYTES: usize = 512;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Framing {
    #[serde(deserialize_with = "deserialize_or_default")]
    pub position: Position,
    #[serde(deserialize_with = "deserialize_or_default")]
    pub crop: Crop,
    #[serde(deserialize_with = "deserialize_or_default")]
    pub zoom: Zoom,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayFraming {
    key: String,
    framing: Framing,
}

fn valid_display_key(key: &str) -> bool {
    !key.trim().is_empty() && key.len() <= MAX_DISPLAY_KEY_BYTES && !key.chars().any(char::is_control)
}

fn serialize_display_framings<S: Serializer>(entries: &[DisplayFraming], serializer: S) -> Result<S::Ok, S::Error> {
    entries.iter().filter(|entry| valid_display_key(&entry.key)).take(MAX_DISPLAY_FRAMINGS).collect::<Vec<_>>().serialize(serializer)
}

fn deserialize_display_framings<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<DisplayFraming>, D::Error> {
    struct FramingsVisitor;

    impl<'de> Visitor<'de> for FramingsVisitor {
        type Value = Vec<DisplayFraming>;

        fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
            formatter.write_str("up to 16 display framing overrides")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut entries = Vec::new();
            for _ in 0..MAX_DISPLAY_FRAMINGS {
                let Some(value) = seq.next_element::<Value>()? else { return Ok(entries) };
                if let Ok(mut entry) = serde_json::from_value::<DisplayFraming>(value) {
                    if valid_display_key(&entry.key) && !entries.iter().any(|old: &DisplayFraming| old.key == entry.key) {
                        entry.framing.crop = entry.framing.crop.normalized();
                        entries.push(entry);
                    }
                }
            }
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(entries)
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            Ok(Vec::new())
        }

        fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
        fn visit_i64<E: serde::de::Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
        fn visit_u64<E: serde::de::Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
        fn visit_f64<E: serde::de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
        fn visit_str<E: serde::de::Error>(self, _: &str) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
        fn visit_string<E: serde::de::Error>(self, _: String) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
        fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
    }

    deserializer.deserialize_any(FramingsVisitor)
}

impl Image {
    pub fn framing(&self, key: &str) -> Framing {
        self.display_framings.iter().find(|entry| !key.is_empty() && entry.key == key).map(|entry| entry.framing).unwrap_or(Framing { position: self.position, crop: self.crop, zoom: self.zoom })
    }

    pub fn set_framing(&mut self, key: &str, mut value: Framing) -> bool {
        value.crop = value.crop.normalized();
        if key.is_empty() {
            self.position = value.position;
            self.crop = value.crop;
            self.zoom = value.zoom;
            return true;
        }
        if !valid_display_key(key) {
            return false;
        }
        if let Some(entry) = self.display_framings.iter_mut().find(|entry| entry.key == key) {
            entry.framing = value;
            return true;
        }
        if self.display_framings.len() == MAX_DISPLAY_FRAMINGS {
            return false;
        }
        self.display_framings.push(DisplayFraming { key: key.to_owned(), framing: value });
        true
    }

    pub fn reset_framing(&mut self, key: &str) {
        if key.is_empty() {
            self.position = Position::default();
            self.crop = Crop::default();
            self.zoom = Zoom::default();
        } else {
            self.display_framings.retain(|entry| entry.key != key);
        }
    }

    pub fn has_framing(&self, key: &str) -> bool {
        if key.is_empty() {
            return true;
        }
        self.display_framings.iter().any(|entry| entry.key == key)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layout {
    #[default]
    OneImage,
    TwoImages,
    ThreeImages,
    FourImages,
}

impl Layout {
    pub fn count(self) -> usize {
        match self {
            Self::OneImage => 1,
            Self::TwoImages => 2,
            Self::ThreeImages => 3,
            Self::FourImages => 4,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Composition {
    #[serde(deserialize_with = "deserialize_or_default")]
    pub layout: Layout,
    #[serde(deserialize_with = "deserialize_or_default")]
    pub primary: Image,
    #[serde(deserialize_with = "deserialize_or_default")]
    pub secondary: Image,
    #[serde(deserialize_with = "deserialize_or_default")]
    pub tertiary: Image,
    #[serde(deserialize_with = "deserialize_or_default")]
    pub quaternary: Image,
    /// Readability veil over the complete composition.
    #[serde(deserialize_with = "deserialize_or_default")]
    pub veil: Percent,
}

impl Composition {
    pub fn for_display(&self, key: &str) -> Composition {
        let mut composition = self.clone();
        for index in 0..self.layout.count() {
            let framing = self.slot(index).expect("active slot").framing(key);
            let slot = composition.slot_mut(index).expect("active slot");
            slot.position = framing.position;
            slot.crop = framing.crop;
            slot.zoom = framing.zoom;
        }
        composition
    }

    pub fn complete(&self) -> bool {
        (0..self.layout.count()).all(|index| self.slot(index).and_then(|image| image.id.as_deref()).is_some_and(valid_id))
    }

    pub fn slot(&self, index: usize) -> Option<&Image> {
        if index >= self.layout.count() {
            return None;
        }
        match index {
            0 => Some(&self.primary),
            1 => Some(&self.secondary),
            2 => Some(&self.tertiary),
            3 => Some(&self.quaternary),
            _ => None,
        }
    }

    pub fn slot_mut(&mut self, index: usize) -> Option<&mut Image> {
        if index >= self.layout.count() {
            return None;
        }
        match index {
            0 => Some(&mut self.primary),
            1 => Some(&mut self.secondary),
            2 => Some(&mut self.tertiary),
            3 => Some(&mut self.quaternary),
            _ => None,
        }
    }
}

fn deserialize_playlist<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Composition>, D::Error> {
    struct PlaylistVisitor;

    impl<'de> Visitor<'de> for PlaylistVisitor {
        type Value = Vec<Composition>;

        fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
            formatter.write_str("a playlist of up to 24 complete compositions")
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut playlist = Vec::new();
            for _ in 0..24 {
                let Some(value) = seq.next_element::<Value>()? else { return Ok(playlist) };
                if let Ok(composition) = serde_json::from_value::<Composition>(value) {
                    if composition.complete() {
                        playlist.push(composition);
                    }
                }
            }
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(playlist)
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            Ok(Vec::new())
        }

        fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
        fn visit_i64<E: serde::de::Error>(self, _: i64) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
        fn visit_u64<E: serde::de::Error>(self, _: u64) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
        fn visit_f64<E: serde::de::Error>(self, _: f64) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
        fn visit_str<E: serde::de::Error>(self, _: &str) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
        fn visit_string<E: serde::de::Error>(self, _: String) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
        fn visit_unit<E: serde::de::Error>(self) -> Result<Self::Value, E> {
            Ok(Vec::new())
        }
    }

    deserializer.deserialize_any(PlaylistVisitor)
}

fn serialize_playlist<S: Serializer>(playlist: &[Composition], serializer: S) -> Result<S::Ok, S::Error> {
    playlist.iter().filter(|composition| composition.complete()).take(24).collect::<Vec<_>>().serialize(serializer)
}

fn deserialize_interval<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u16, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(match value.as_u64() {
        Some(minutes @ (1 | 5 | 15 | 30 | 60)) => minutes as u16,
        _ => 0,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Screensaver {
    #[serde(deserialize_with = "deserialize_or_default")]
    pub enabled: bool,
    #[serde(deserialize_with = "deserialize_or_default")]
    pub composition: Composition,
    /// Ordered complete compositions after the first one.
    #[serde(deserialize_with = "deserialize_playlist", serialize_with = "serialize_playlist")]
    pub playlist: Vec<Composition>,
    /// Zero disables rotation.
    #[serde(deserialize_with = "deserialize_interval")]
    pub interval_minutes: u16,
    #[serde(deserialize_with = "deserialize_or_default")]
    pub shuffle: bool,
    #[serde(deserialize_with = "deserialize_or_default")]
    pub motion: bool,
    #[serde(deserialize_with = "deserialize_or_default")]
    pub show_week: bool,
    #[serde(deserialize_with = "deserialize_or_default")]
    pub show_clock: bool,
    #[serde(deserialize_with = "deserialize_or_default")]
    pub show_date: bool,
}

impl Default for Screensaver {
    fn default() -> Self {
        Self { enabled: false, composition: Composition::default(), playlist: Vec::new(), interval_minutes: 0, shuffle: false, motion: false, show_week: false, show_clock: true, show_date: true }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LockScreen {
    #[serde(deserialize_with = "deserialize_or_default")]
    pub enabled: bool,
    /// Only a still background is exported; Windows owns its clock and sign-in UI.
    #[serde(deserialize_with = "deserialize_or_default")]
    pub composition: Composition,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rest {
    #[serde(deserialize_with = "deserialize_or_default")]
    pub screensaver: Screensaver,
    #[serde(deserialize_with = "deserialize_or_default")]
    pub lock_screen: LockScreen,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kept::Kept;

    #[test]
    fn display_framing_inherits_general_and_resets_independently() {
        let mut image = Image { id: Some("ps-1".into()), ..Default::default() };
        let general = Framing { position: Position { x: Percent::new(25), y: Percent::new(75) }, zoom: Zoom::new(125), ..Default::default() };
        assert!(image.set_framing("", general));
        assert_eq!(image.framing("unknown"), general);
        assert!(image.has_framing(""));
        assert!(!image.has_framing("screen-a"));

        let local = Framing { crop: Crop { left: Percent::new(80), right: Percent::new(60), ..Default::default() }, zoom: Zoom::new(250), ..Default::default() };
        assert!(image.set_framing("screen-a", local));
        assert_eq!(image.framing("screen-a").crop.right.get(), 19);
        assert_eq!(image.framing("screen-b"), general);
        assert_eq!(image.id.as_deref(), Some("ps-1"));
        image.reset_framing("screen-a");
        assert!(!image.has_framing("screen-a"));
        assert_eq!(image.framing("screen-a"), general);
        image.reset_framing("");
        assert_eq!(image.framing(""), Framing::default());
    }

    #[test]
    fn display_framings_are_bounded_and_invalid_entries_do_not_poison_image() {
        let mut image = Image::default();
        let value = Framing::default();
        assert!(!image.set_framing("   ", value));
        assert!(!image.set_framing(&"x".repeat(MAX_DISPLAY_KEY_BYTES + 1), value));
        assert!(!image.set_framing("screen\nkey", value));
        for index in 0..MAX_DISPLAY_FRAMINGS {
            assert!(image.set_framing(&format!("screen-{index}"), value));
        }
        assert!(!image.set_framing("overflow", value));
        assert!(image.set_framing("screen-0", value));
        image.reset_framing("screen-0");
        assert!(image.set_framing("new", value));

        let loaded: Image = serde_json::from_value(serde_json::json!({
            "id": "ps-1",
            "display_framings": [
                {"key":"screen-a","framing":{"zoom":999,"crop":{"left":80,"right":60}}},
                {"key":"screen-a","framing":{"zoom":150}},
                {"key":" ","framing":{"zoom":200}},
                {"key":"screen-b","framing":{"position":{"x":20}}}
            ]
        }))
        .unwrap();
        assert_eq!(loaded.id.as_deref(), Some("ps-1"));
        assert_eq!(loaded.display_framings.len(), 2);
        assert_eq!(loaded.framing("screen-a").zoom.get(), 400);
        assert_eq!(loaded.framing("screen-a").crop.right.get(), 19);
        assert_eq!(loaded.framing("screen-b").position.x.get(), 20);
    }

    #[test]
    fn old_kept_defaults_to_two_independent_inactive_destinations() {
        let mut kept: Kept = serde_json::from_str("{}").unwrap();
        assert!(!kept.rest.screensaver.enabled && !kept.rest.lock_screen.enabled);
        kept.rest.screensaver.composition.primary.id = Some("ps-231".into());
        kept.rest.lock_screen.composition.layout = Layout::TwoImages;
        assert_eq!(kept.rest.lock_screen.composition.primary.id, None);
        let saved = serde_json::to_string(&kept).unwrap();
        assert_eq!(serde_json::from_str::<Kept>(&saved).unwrap(), kept);
    }

    #[test]
    fn framing_values_are_bounded_on_load() {
        let composition: Composition = serde_json::from_str(r#"{"primary":{"position":{"x":255},"crop":{"left":200},"zoom":999},"veil":201}"#).unwrap();
        assert_eq!(composition.primary.position.x.get(), 100);
        assert_eq!(composition.primary.position.y.get(), 50);
        assert_eq!(composition.primary.crop.left.get(), 99);
        assert_eq!(composition.primary.zoom.get(), 400);
        assert_eq!(composition.veil.get(), 100);
    }

    #[test]
    fn crop_normalizes_mutated_edges_and_json() {
        let crop = Crop { left: Percent::new(80), right: Percent::new(60), top: Percent::new(100), bottom: Percent::new(100) };
        let crop = crop.normalized();
        assert_eq!((crop.left.get(), crop.right.get()), (80, 19));
        assert_eq!((crop.top.get(), crop.bottom.get()), (99, 0));
        let decoded: Crop = serde_json::from_str(r#"{"left":80,"right":60,"top":90,"bottom":90}"#).unwrap();
        assert_eq!((decoded.left.get(), decoded.right.get(), decoded.top.get(), decoded.bottom.get()), (80, 19, 90, 9));
    }

    #[test]
    fn gallery_still_ids_survive_round_trip_and_bad_ids_clear() {
        for id in ["OHR.OldTown_EN-US123", "wh-ly9qzq-jpg", "ps-231", "na-PIA1", "cl-1984.59", "local-0123456789abcdef0123456789abcdef"] {
            assert!(valid_id(id), "{id}");
            let image: Image = serde_json::from_value(serde_json::json!({"id": id})).unwrap();
            let saved = serde_json::to_string(&image).unwrap();
            assert_eq!(serde_json::from_str::<Image>(&saved).unwrap().id.as_deref(), Some(id));
        }
        for id in ["", "../secret", "we-123", "cv-123", "sw-123", "ps-oops", "cl-", "wh-ly9qzq-gif", "local-abc", "local-0123456789ABCDEF0123456789abcdef", "https://example.test/a", r"C:\private"] {
            assert!(!valid_id(id), "{id}");
            let image: Image = serde_json::from_value(serde_json::json!({"id": id})).unwrap();
            assert_eq!(image.id, None, "{id}");
        }
    }

    #[test]
    fn malformed_rest_preserves_profile_and_healthy_destination() {
        for (bad, expected_veil) in [(serde_json::json!(-1), 0), (serde_json::json!(256), 100), (serde_json::json!("bad"), 0)] {
            let kept: Kept = serde_json::from_value(serde_json::json!({
                "privacy_on_share": true,
                "classic_pill": true,
                "rest": {
                    "screensaver": {"enabled": true, "composition": {"veil": bad, "primary": {"id": "ps-231", "zoom": -1}}},
                    "lock_screen": {"enabled": true, "composition": {"primary": {"id": "cl-1984.59"}}}
                }
            }))
            .unwrap();
            assert!(kept.privacy_on_share && kept.classic_pill);
            assert!(kept.rest.screensaver.enabled && kept.rest.lock_screen.enabled);
            assert_eq!(kept.rest.screensaver.composition.primary.id.as_deref(), Some("ps-231"));
            assert_eq!(kept.rest.lock_screen.composition.primary.id.as_deref(), Some("cl-1984.59"));
            assert_eq!(kept.rest.screensaver.composition.veil.get(), expected_veil);
            assert_eq!(kept.rest.screensaver.composition.primary.zoom.get(), 100);
            assert_eq!(serde_json::from_str::<Kept>(&serde_json::to_string(&kept).unwrap()).unwrap(), kept);
        }
        let kept: Kept = serde_json::from_str(r#"{"privacy_on_share":true,"rest":false}"#).unwrap();
        assert!(kept.privacy_on_share);
        assert_eq!(kept.rest, Rest::default());
    }

    #[test]
    fn malformed_nested_fields_only_reset_themselves() {
        let kept: Kept = serde_json::from_str(r#"{"rest":{"screensaver":{"enabled":true,"composition":{"primary":{"id":"ps-231","position":{"x":"bad","y":75},"crop":{"left":"bad","right":40},"zoom":"bad"},"secondary":{"id":[],"zoom":999},"veil":false}},"lock_screen":{"enabled":true,"composition":{"primary":{"id":"na-PIA1"}}}}}"#).unwrap();
        let composition = &kept.rest.screensaver.composition;
        assert!(kept.rest.screensaver.enabled && kept.rest.lock_screen.enabled);
        assert_eq!(composition.primary.id.as_deref(), Some("ps-231"));
        assert_eq!(composition.primary.position.y.get(), 75);
        assert_eq!(composition.primary.position.x.get(), 50);
        assert_eq!(composition.primary.crop.right.get(), 40);
        assert_eq!(composition.primary.zoom.get(), 100);
        assert_eq!(composition.secondary.id, None);
        assert_eq!(composition.secondary.zoom.get(), 400);
        assert_eq!(composition.veil.get(), 0);
        assert_eq!(kept.rest.lock_screen.composition.primary.id.as_deref(), Some("na-PIA1"));
    }

    #[test]
    fn all_layout_slots_are_active_only_when_selected() {
        let mut composition = Composition::default();
        for (layout, count) in [(Layout::OneImage, 1), (Layout::TwoImages, 2), (Layout::ThreeImages, 3), (Layout::FourImages, 4)] {
            composition.layout = layout;
            assert_eq!(layout.count(), count);
            for index in 0..count {
                composition.slot_mut(index).unwrap().id = Some(format!("ps-{}", index + 1));
                assert!(composition.slot(index).is_some());
            }
            assert!(composition.slot(count).is_none());
            assert!(composition.slot_mut(count).is_none());
            assert!(composition.complete());
        }
        composition.quaternary.id = Some("../private".into());
        composition.layout = Layout::ThreeImages;
        assert!(composition.complete());
        composition.layout = Layout::FourImages;
        assert!(!composition.complete());
    }

    #[test]
    fn playlist_and_rotation_load_bounded_without_damaging_old_fields() {
        let complete = serde_json::json!({"layout":"ThreeImages","primary":{"id":"ps-1"},"secondary":{"id":"ps-2"},"tertiary":{"id":"ps-3"}});
        let mut entries = vec![complete.clone(); 30];
        entries[1] = serde_json::json!({"layout":"FourImages","primary":{"id":"ps-1"}});
        let profile: Kept = serde_json::from_value(serde_json::json!({"classic_pill":true,"rest":{"screensaver":{"enabled":true,"composition":{"primary":{"id":"ps-1"}},"playlist":entries,"interval_minutes":15,"shuffle":true,"motion":true,"show_week":true}}})).unwrap();
        let saver = &profile.rest.screensaver;
        assert!(profile.classic_pill && saver.enabled && saver.show_clock && saver.show_date);
        assert_eq!(saver.playlist.len(), 23);
        assert!(saver.playlist.iter().all(Composition::complete));
        assert_eq!(saver.interval_minutes, 15);
        assert!(saver.shuffle && saver.motion && saver.show_week);
        assert_eq!(serde_json::from_str::<Kept>(&serde_json::to_string(&profile).unwrap()).unwrap(), profile);

        let mut edited = profile.rest.screensaver.clone();
        edited.playlist = vec![complete.clone(); 30].into_iter().map(|value| serde_json::from_value(value).unwrap()).collect();
        let saved = serde_json::to_value(&edited).unwrap();
        assert_eq!(saved["playlist"].as_array().unwrap().len(), 24);

        for interval in [serde_json::json!(-1), serde_json::json!(2), serde_json::json!(65536), serde_json::json!("bad")] {
            let saver: Screensaver = serde_json::from_value(serde_json::json!({"interval_minutes":interval,"playlist":false,"show_week":"bad"})).unwrap();
            assert_eq!(saver.interval_minutes, 0);
            assert!(saver.playlist.is_empty() && !saver.show_week);
        }
    }
}
