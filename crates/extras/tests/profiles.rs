//! Upgrade fixtures never open the user's profile, media files or audio devices.
use smooth_core::store;
use smooth_extras::kept::rest::{Framing, Layout, Percent, Position, Zoom};
use smooth_extras::kept::{scene, Effect, Kept, Placement, Scene, Widget};

#[test]
fn v101_history_does_not_opt_in_to_new_features() {
    let profile: Kept = serde_json::from_str(r#"{"signs":["✨","🌊"]}"#).unwrap();
    assert_eq!(profile.signs, ["✨", "🌊"]);
    assert!(!profile.auto_sort_downloads && !profile.dim && !profile.reactive);
    assert!(profile.library.is_empty() && profile.community.is_empty() && profile.widgets.is_empty());
    assert_eq!(profile.effect, Effect::Off);
}

#[test]
fn v127_modes_layout_and_soundboard_survive_an_upgrade_and_restart() {
    let mut profile: Kept = serde_json::from_str(
        r#"{
            "privacy_on_share": true,
            "modes": {"3": {"privacy": true, "app": "sample", "output": ["mock", 32]}},
            "workspaces": {"3": [{"app": "sample", "screen": "test", "bounds": [0.0,0.0,0.5,1.0], "maximized": false}]},
            "pads": [{"name": "Été", "path": "mock.wav", "favorite": true}],
            "scenes": {"sample": {"tint": 0.4}}
        }"#,
    )
    .unwrap();
    assert!(profile.privacy_on_share && profile.modes[&3].privacy);
    assert_eq!(profile.modes[&3].output, Some(("mock".into(), 32)));
    assert_eq!(profile.workspaces[&3][0].app, "sample");
    assert_eq!(profile.pads[0].name, "Été");
    assert!(profile.pads[0].favorite && !profile.auto_sort_downloads);
    let scene = Scene { theme: profile.scenes["sample"].clone(), effect: Effect::Rain, ..Default::default() };
    assert!(profile.modes[&3].application_volumes.is_empty() && profile.modes[&3].communication_output.is_none());
    let mode = profile.modes.get_mut(&3).unwrap();
    mode.communication_output = Some("headset".into());
    mode.communication_microphone = Some("calls".into());
    mode.application_volumes.insert(r"C:\Apps\player.exe".into(), 47);
    profile.library.insert(11, scene::Slot { scene: scene.clone(), hour: Some(23), mode: Some(3), workspace: Some(3) });
    profile.community.push(scene);
    profile.auto_sort_downloads = true;
    profile.widgets.insert(Widget::Music, Placement { screen: "test".into(), x: 0.25, y: 0.75 });
    let saved = serde_json::to_vec(&profile).unwrap();
    let reopened: Kept = serde_json::from_slice(&saved).unwrap();
    assert_eq!(reopened, profile);
    assert_eq!(scene::due(&reopened.library, None, 0), Some(11));
}

#[test]
fn malformed_rest_values_survive_store_round_trips_without_quarantine() {
    struct Scratch(std::path::PathBuf);
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    let dir = Scratch(
        (0..1000)
            .find_map(|n| {
                let path = std::env::temp_dir().join(format!("smooth-rest-store-{}-{n}", std::process::id()));
                match std::fs::create_dir(&path) {
                    Ok(()) => Some(path),
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => None,
                    Err(error) => panic!("cannot create test directory: {error}"),
                }
            })
            .expect("no unique test directory"),
    );
    let path = dir.0.join("profile.json");

    for (veil, expected_veil) in [(-1, 0), (256, 100)] {
        let fixture = serde_json::json!({
            "privacy_on_share": true,
            "classic_pill": true,
            "dock_apps": {"sample.exe": ["alpha", "beta"]},
            "rest": {
                "screensaver": {
                    "enabled": true,
                    "composition": {
                        "veil": veil,
                        "primary": {"id": "ps-231", "crop": {"left": 80, "right": 60}}
                    }
                },
                "lock_screen": {
                    "enabled": true,
                    "composition": {"primary": {"id": "cl-1984.59"}}
                }
            }
        });
        store::save(&path, &fixture).unwrap();
        assert!(path.is_file());

        let loaded: Kept = store::load(&path);
        assert!(!path.with_extension("bad").exists());
        assert!(loaded.privacy_on_share && loaded.classic_pill);
        assert_eq!(loaded.dock_apps.get("sample.exe"), Some(&vec![String::from("alpha"), String::from("beta")]));
        assert!(loaded.rest.screensaver.enabled && loaded.rest.lock_screen.enabled);
        assert_eq!(loaded.rest.screensaver.composition.primary.id.as_deref(), Some("ps-231"));
        assert_eq!(loaded.rest.lock_screen.composition.primary.id.as_deref(), Some("cl-1984.59"));
        assert_eq!(loaded.rest.screensaver.composition.veil.get(), expected_veil);
        let crop = loaded.rest.screensaver.composition.primary.crop;
        assert_eq!((crop.left.get(), crop.right.get()), (80, 19));

        store::save(&path, &loaded).unwrap();
        let reopened: Kept = store::load(&path);
        assert_eq!(reopened, loaded);
        assert!(!path.with_extension("bad").exists());
    }
}

#[test]
fn four_image_playlist_survives_store_round_trip() {
    let profile: Kept = serde_json::from_value(serde_json::json!({
        "privacy_on_share": true,
        "rest": {
            "screensaver": {
                "composition": {"layout":"FourImages","primary":{"id":"ps-1"},"secondary":{"id":"ps-2"},"tertiary":{"id":"ps-3"},"quaternary":{"id":"ps-4"}},
                "playlist": [
                    {"layout":"ThreeImages","primary":{"id":"ps-5"},"secondary":{"id":"ps-6"},"tertiary":{"id":"ps-7"}},
                    {"layout":"TwoImages","primary":{"id":"ps-8"}}
                ],
                "interval_minutes": 30,
                "shuffle": true,
                "motion": true,
                "show_week": true
            }
        }
    }))
    .unwrap();
    let saver = &profile.rest.screensaver;
    assert!(profile.privacy_on_share && saver.composition.complete());
    assert_eq!(saver.composition.layout, Layout::FourImages);
    assert_eq!(saver.playlist.len(), 1);
    assert_eq!(saver.playlist[0].layout, Layout::ThreeImages);
    assert_eq!(saver.interval_minutes, 30);
    assert!(saver.shuffle && saver.motion && saver.show_week);
    let saved = serde_json::to_vec(&profile).unwrap();
    assert_eq!(serde_json::from_slice::<Kept>(&saved).unwrap(), profile);
}

#[test]
fn reloaded_profile_resolves_each_screen_for_initial_and_rotated_compositions() {
    let mut profile = Kept::default();
    let saver = &mut profile.rest.screensaver;
    saver.composition.layout = Layout::TwoImages;
    saver.composition.primary.id = Some("ps-1".into());
    saver.composition.secondary.id = Some("ps-2".into());
    let initial = Framing { position: Position { x: Percent::new(10), y: Percent::new(60) }, zoom: Zoom::new(175), ..Default::default() };
    assert!(saver.composition.primary.set_framing("", initial));
    let left = Framing { zoom: Zoom::new(225), ..Default::default() };
    let right = Framing { zoom: Zoom::new(300), ..Default::default() };
    assert!(saver.composition.primary.set_framing("display-left", left));
    assert!(saver.composition.secondary.set_framing("display-right", right));
    let mut rotated = saver.composition.clone();
    rotated.primary.id = Some("ps-3".into());
    rotated.primary.reset_framing("display-left");
    assert!(rotated.primary.set_framing("display-right", right));
    saver.playlist.push(rotated);

    let saved = serde_json::to_vec(&profile).unwrap();
    let reopened: Kept = serde_json::from_slice(&saved).unwrap();
    assert_eq!(reopened, profile);
    let saver = &reopened.rest.screensaver;
    assert_eq!(saver.composition.for_display("display-left").primary.zoom, left.zoom);
    assert_eq!(saver.composition.for_display("display-right").secondary.zoom, right.zoom);
    assert_eq!(saver.composition.for_display("unknown").primary.position, initial.position);
    assert_eq!(saver.playlist[0].for_display("display-left").primary.zoom, initial.zoom);
    assert_eq!(saver.playlist[0].for_display("display-right").primary.zoom, right.zoom);
    assert_eq!(saver.composition.for_display("display-left").primary.id, saver.composition.primary.id);
}
