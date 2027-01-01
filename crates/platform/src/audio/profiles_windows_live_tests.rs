use super::*;

struct Com;
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

#[test]
#[ignore = "read-only check of Windows multimedia and communications endpoints"]
fn default_roles_are_present_in_active_endpoints() -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let _com = Com;
    let e = enumerator()?;
    let outputs = devices(&e)?;
    let inputs = microphones(&e)?;
    println!("active outputs={} inputs={}", outputs.len(), inputs.len());
    for role in [eMultimedia, eCommunications] {
        let out = endpoint(&e, eRender, role)?;
        let mic = endpoint(&e, eCapture, role)?;
        assert!(outputs.iter().any(|d| d.id == out.id && d.name == out.name));
        assert!(inputs.iter().any(|(id, _)| *id == mic.id));
        assert!(current(&e, eRender, role)? == out.id);
        assert!(current(&e, eCapture, role)? == mic.id);
    }
    Ok(())
}

// Run only in a dedicated test process. This creates one silent render
// session; it does not inspect or change the endpoint's master volume.
#[test]
#[ignore = "requires a Windows render endpoint; run explicitly in a dedicated test process"]
fn silent_session_application_volume_and_restore() -> Result<()> {
    check_silent_session(None)
}

// Select a real render output by its exact Windows endpoint ID. The name
// guard prevents a stale ID or an accidentally copied ID from targeting a
// different output. No default endpoint or endpoint-wide volume is changed.
#[test]
#[ignore = "requires SMOOTH_TEST_RENDER_ENDPOINT_ID and SMOOTH_TEST_RENDER_NAME; run alone"]
fn targeted_render_silent_session_application_volume_and_restore() -> Result<()> {
    let id = std::env::var("SMOOTH_TEST_RENDER_ENDPOINT_ID").expect("set the exact active render endpoint ID before running this ignored test");
    let name = std::env::var("SMOOTH_TEST_RENDER_NAME").expect("set a distinctive substring of the render endpoint name");
    assert!(!id.trim().is_empty() && !name.trim().is_empty());
    check_silent_session(Some((id, name)))
}

fn check_silent_session(target_output: Option<(String, String)>) -> Result<()> {
    struct SilentSession {
        client: IAudioClient,
        volume: ISimpleAudioVolume,
        original: f32,
        muted: bool,
    }
    impl Drop for SilentSession {
        fn drop(&mut self) {
            unsafe {
                // This session belongs solely to this test. Restore it even
                // if an assertion fails, then stop the silent stream.
                let _ = self.volume.SetMasterVolume(self.original, std::ptr::null());
                let _ = self.volume.SetMute(self.muted, std::ptr::null());
                let _ = self.client.Stop();
            }
        }
    }

    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let _com = Com;
        let e = enumerator()?;
        let device = if let Some((id, expected_name)) = target_output {
            let listed = devices(&e)?;
            let matched = listed.iter().find(|d| d.id.eq_ignore_ascii_case(&id)).expect("requested render endpoint is not active");
            assert!(matched.name.to_lowercase().contains(&expected_name.to_lowercase()), "the selected endpoint name does not match the name guard");
            println!("declared headphones={}", matched.headphones);
            devices_of(&e)?.into_iter().find(|d| d.GetId().map(take).as_ref().ok() == Some(&matched.id)).expect("the selected output disappeared before the test began")
        } else {
            e.GetDefaultAudioEndpoint(eRender, eMultimedia)?
        };
        let client: IAudioClient = device.Activate(CLSCTX_ALL, None)?;
        let session_id = GUID::new()?;
        let format = client.GetMixFormat()?;
        let initialized = client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_NOPERSIST, 20_000_000, 0, format, Some(&session_id));
        CoTaskMemFree(Some(format as _));
        initialized?;

        let control: IAudioSessionControl = client.GetService()?;
        let control: IAudioSessionControl2 = control.cast()?;
        assert_eq!(control.GetProcessId()?, std::process::id());
        let volume: ISimpleAudioVolume = client.GetService()?;
        let original = volume.GetMasterVolume()?;
        let muted = volume.GetMute()?;
        let session = SilentSession { client, volume, original, muted: muted.as_bool() };

        let render: IAudioRenderClient = session.client.GetService()?;
        let frames = session.client.GetBufferSize()?;
        render.GetBuffer(frames)?;
        render.ReleaseBuffer(frames, AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)?;
        session.client.Start()?;
        assert_eq!(control.GetState()?, AudioSessionStateActive);

        let id = take(control.GetSessionInstanceIdentifier()?);
        // Never pass the other streams on the machine to mix() or step_sessions().
        let target = everywhere(&e, &device)
            .into_iter()
            .find(|(ctrl, _, _)| ctrl.GetProcessId() == Ok(std::process::id()) && ctrl.GetSessionInstanceIdentifier().map(take).as_ref() == Ok(&id))
            .expect("the active test stream must be visible to the mixer");
        assert!(Some(&target.2) == process_path(std::process::id()).as_ref());
        let exe = target.2.clone();
        let only = vec![target];
        let mut overrides = Overrides::default();
        let profile = |level| Profile { application_volumes: [(exe.clone(), level)].into(), ..Default::default() };
        overrides.apply(&e, &profile(35));
        overrides.mix(&only);
        assert_eq!(overrides.applications.len(), 1);
        assert!((session.volume.GetMasterVolume()? - 0.35).abs() < 0.0001);
        overrides.focus = true;
        for _ in 0..2 {
            overrides.mix(&only);
            assert!((session.volume.GetMasterVolume()? - 0.105).abs() < 0.0001);
            assert!((sessions_of(only.clone())[0].volume - 0.105).abs() < 0.0001);
        }
        overrides.focus = false;
        overrides.mix(&only);
        assert!((session.volume.GetMasterVolume()? - 0.35).abs() < 0.0001);
        overrides.apply(&e, &Profile::default());
        assert!((session.volume.GetMasterVolume()? - original).abs() < 0.0001);

        overrides.apply(&e, &profile(45));
        overrides.mix(&only);
        assert!((session.volume.GetMasterVolume()? - 0.45).abs() < 0.0001);
        overrides.focus = true;
        overrides.mix(&only);
        assert!((session.volume.GetMasterVolume()? - 0.135).abs() < 0.0001);
        let level = crate::outputs::step_sessions(&only, &exe, Some(std::process::id()), 47).unwrap();
        assert!((level - 0.61).abs() < 0.0001);
        overrides.mix(&only);
        overrides.focus = false;
        overrides.apply(&e, &Profile::default());
        overrides.mix(&only);
        assert!((session.volume.GetMasterVolume()? - 0.61).abs() < 0.0001);
        assert_eq!(session.volume.GetMute()?.as_bool(), muted.as_bool());
        drop(session);
        assert_eq!(only[0].1.GetMute()?, muted);
        Ok(())
    }
}
