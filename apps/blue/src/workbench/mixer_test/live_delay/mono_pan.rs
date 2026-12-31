//! The fade forces ordinary Score playback. Without it, a dry strip can
//! use the scheduled Track reader and its separate control writer.
use super::*;
use crate::test_support::{TRACK_MEDIA, write_mono_track_wave};
use std::{
    f64::consts::{FRAC_1_SQRT_2, FRAC_PI_8},
    fs,
};

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio only"]
fn mono_track_insert_undo_redo_on_one_ordinary_pass(cx: &mut TestAppContext) {
    exercise(cx, true);
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7 with scheduled Track media; paced null audio only"]
fn scheduled_mono_track_defers_stereo_insert_until_replay(cx: &mut TestAppContext) {
    exercise(cx, false);
}

fn exercise(cx: &mut TestAppContext, faded: bool) {
    let xml = mono_project(faded);
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &xml, "mixer-entry-0-post-0");
    let root = dir.path().canonicalize().unwrap();
    write_mono_track_wave(&root.join("source.wav"), 8192, 5);
    cx.update(|cx| project.update(cx, |editor, cx| editor.grant_audio_folder(root.clone(), cx)));
    view.run_until_parked();
    insertion::command(&mut view, "mixer-entry-0-post-0", "mixer-cut");
    let dry = mixer(cx, &project);
    assert!(dry.channels[0].post.is_empty());
    let base = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    let capture = root.join("mono.pcm");
    let pass = Performance::start(&shell, &mut view, &capture);
    insertion::command(&mut view, "mixer-chain-0-post", "mixer-paste");
    let wet = mixer(cx, &project);
    assert_eq!(wet.channels[0].post.len(), 1);
    assert_history(cx, &project, true, Some("Paste Project Effect"));
    let mono = [FRAC_PI_8.cos(), FRAC_PI_8.sin()];
    let stereo = [0.5 * FRAC_1_SQRT_2, 0.25 * FRAC_1_SQRT_2];
    if !faded {
        // Require actual shared admission, not just an eligible fixture or a
        // successful ordinary fallback after a capability refusal.
        let log = view.update(|_, cx| pass.player.update(cx, |player, _| player.test_log()));
        assert!(
            log.contains("[test] Scheduled Track media writer admitted"),
            "{log}"
        );
        wait_for_edit(&pass, &mut view, true);
        project_key(&mut view, "z");
        assert_eq!(mixer(cx, &project), dry);
        assert_history(cx, &project, true, Some("Cut Project Effect"));
        wait_for_edit(&pass, &mut view, false);
        project_key(&mut view, "shift-z");
        assert_eq!(mixer(cx, &project), wet);
        assert_history(cx, &project, true, Some("Paste Project Effect"));
        wait_for_edit(&pass, &mut view, true);
        let end = cx.read(|cx| pass.player.read(cx).elapsed().unwrap());
        click_transport(&mut view, "blue-stop");
        let deadline = Instant::now() + Duration::from_secs(8);
        while !cx.read(|cx| {
            let player = pass.player.read(cx);
            assert!(!player.active(), "{}", player.messages());
            player.generation.try_lock().is_ok()
        }) {
            assert!(Instant::now() < deadline, "Track worker did not retire");
            drive(&mut view);
        }
        // Parked blocks precede the scheduled Play clock. This unfaded
        // constant fixture starts on its first non-silent frame.
        let bytes = fs::read(&capture).unwrap();
        let (signal, remainder) = bytes[16..].as_chunks::<16>();
        assert!(remainder.is_empty());
        let origin = signal
            .iter()
            .position(|row| f64::from_le_bytes(row[..8].try_into().unwrap()).abs() > 1e-6)
            .expect("missing scheduled Track audio");
        let frames = (end * 48_000.).round() as usize;
        assert_image(&bytes, [(origin + 4800..origin + frames, mono)]);
        // An authored Post chain is outside the scheduled dry-strip profile.
        let replay_path = root.join("processed.pcm");
        let replay = Performance::start(&shell, &mut view, &replay_path);
        assert!(!Arc::ptr_eq(&pass.token, &replay.token));
        let log = view.update(|_, cx| replay.player.update(cx, |player, _| player.test_log()));
        assert!(
            log.contains("[test] Ordinary panned Score admitted"),
            "{log}"
        );
        replay.finish(&mut view, 5.1);
        assert_image(&fs::read(replay_path).unwrap(), [(4800..216_000, stereo)]);
        return;
    }
    let first = occupied::settled_frame(&pass, &mut view, base + 1, 1);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), dry);
    let undo = occupied::settled_frame(&pass, &mut view, base + 2, 2);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), wet);
    let redo = occupied::settled_frame(&pass, &mut view, base + 3, 3);
    pass.finish(&mut view, 5.1);
    assert_image(
        &fs::read(capture).unwrap(),
        [first - 2400, first + 1200, undo + 1200, redo + 1200]
            .into_iter()
            .zip([mono, stereo, mono, stereo])
            .map(|(start, expected)| (start..start + 1024, expected)),
    );
}

fn wait_for_edit(pass: &Performance, view: &mut VisualTestContext, pending: bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        drive(view);
        let ready = view.update(|_, cx| {
            let player = pass.player.read(cx);
            assert!(
                player.active() && player.runs_score(&pass.token) && Instant::now() < deadline,
                "waiting for pending={pending}: {}",
                player.messages()
            );
            assert!(!player.messages().contains("Live mixer revision"));
            match player.mixer_warning() {
                Some(line) => pending && line.contains("next Play"),
                None => !pending,
            }
        });
        if ready {
            break;
        }
    }
    pass.assert_unpublished(view);
}

fn assert_image(
    bytes: &[u8],
    windows: impl IntoIterator<Item = (std::ops::Range<usize>, [f64; 2])>,
) {
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 48000);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    for (frames, expected) in windows {
        assert!(!frames.is_empty());
        for frame in frames {
            for (lane, gain) in expected.into_iter().enumerate() {
                let i = 16 + frame * 16 + lane * 8;
                let value = f64::from_le_bytes(bytes[i..i + 8].try_into().unwrap());
                assert!(
                    (value - 0.25 * gain).abs() < 1e-5,
                    "frame {frame}, lane {lane}: {value} for {gain}"
                );
            }
        }
    }
}

fn mono_project(faded: bool) -> String {
    TRACK_MEDIA
        .replace(
            "<mixer>",
            r#"<mixer panningEnabled="true" panLawDb="-3" panOffCenterBoost="false">"#,
        )
        .replace("<enabled>false</enabled>", "<enabled>true</enabled>")
        .replace("<level>0</level>", "<level>0</level><pan>0.25</pan>")
        .replace(
            "<numChannels>2</numChannels>",
            "<numChannels>1</numChannels>",
        )
        .replace(
            "<fileStart>0.125</fileStart>",
            if faded {
                "<fileStart>0</fileStart><fadeIn>0.01</fadeIn>"
            } else {
                "<fileStart>0</fileStart>"
            },
        )
        .replace("<startTime>1</startTime>", "<startTime>0</startTime>")
        .replace("<duration>0.75</duration>", "<duration>5</duration>")
        .replace(
            "<renderStartTime>1.25</renderStartTime>",
            "<renderStartTime>0</renderStartTime>",
        )
        .replace(
            "<renderEndTime>1.625</renderEndTime>",
            "<renderEndTime>5</renderEndTime>",
        )
        .replace(
            r#"<effectsChain bin="post"/>"#,
            r#"<effectsChain bin="post"><effect><style>CLASSIC</style>
        <name>Half</name><enabled>true</enabled><numIns>2</numIns><numOuts>2</numOuts>
        <code>aout1 = ain1 * 0.5
aout2 = ain2 * 0.5</code></effect></effectsChain>"#,
        )
}
