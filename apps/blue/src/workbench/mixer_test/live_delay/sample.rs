//! Ordinary Score playback with a project-scoped audio grant and no physical device.
use super::*;
use std::fs;

const XML: &str = include_str!("../../../../../../rust/fixtures/live-mixer-sample.blue");

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and double-precision Csound 7; paced null audio and disposable WAV only"]
fn missing_sample_paste_then_repaired_redo_on_one_score_pass(cx: &mut TestAppContext) {
    let xml = XML.replace("i1 0 0.5", "i1 0 5").replace(
        "<csoundBeats>1</csoundBeats>",
        "<csoundBeats>5</csoundBeats>",
    );
    let (dir, shell, project, mut view) = setup_with_xml_focus(cx, &xml, "mixer-entry-2-pre-0");
    let root = dir.path();
    cx.update(|cx| {
        project.update(cx, |editor, cx| {
            editor.grant_audio_folder(root.canonicalize().unwrap(), cx)
        });
    });
    view.run_until_parked();
    project_key(&mut view, "x");
    let dry = mixer(cx, &project);
    assert!(dry.channels[2].pre.is_empty());
    let base = cx.read(|cx| project.read(cx).history().unwrap().document().revision());

    let capture = root.join("score.pcm");
    let pass = Performance::start(&shell, &mut view, &capture);
    insertion::command(&mut view, "mixer-chain-2-pre", "mixer-paste");
    let pasted = mixer(cx, &project);
    assert_eq!(pasted.channels[2].pre.len(), 1);
    assert_history(cx, &project, true, Some("Paste Project Effect"));

    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        drive(&mut view);
        if cx.read(|cx| {
            let player = pass.player.read(cx);
            assert!(
                player.active() && player.runs_score(&pass.token) && Instant::now() < deadline,
                "waiting for missing sample notice: {}",
                player.messages()
            );
            player
                .mixer_warning()
                .is_some_and(|notice| notice.starts_with("Mixer sample unavailable"))
        }) {
            break;
        }
    }
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), dry);
    assert_history(cx, &project, true, Some("Cut Project Effect"));

    let source = root.join("present.wav");
    fs::write(&source, recording()).unwrap();
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), pasted);
    assert_history(cx, &project, true, Some("Paste Project Effect"));
    let adopted = pass.wait(&mut view, base + 3, 1);
    assert!(cx.read(|cx| pass.player.read(cx).mixer_warning().is_none()));
    // The reader should now play its private copy through to Score end.
    fs::remove_file(source).unwrap();
    pass.finish(&mut view, 5.1);
    verify(&fs::read(capture).unwrap(), adopted);
}

fn recording() -> Vec<u8> {
    // Exactly one 64-frame loop of 48 kHz mono PCM16.
    let mut bytes = b"RIFF\xa4\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    bytes.extend(48_000u32.to_le_bytes());
    bytes.extend(96_000u32.to_le_bytes());
    bytes.extend(b"\x02\0\x10\0data\x80\0\0\0");
    for n in 0..64 {
        let value: i16 = if n < 32 { 8192 } else { 4096 };
        bytes.extend(value.to_le_bytes());
    }
    bytes
}

fn verify(bytes: &[u8], adopted: usize) {
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 48_000);
    assert_eq!(u32::from_le_bytes(bytes[12..16].try_into().unwrap()), 2);
    let frames = bytes[16..].as_chunks::<16>().0;
    let sample = |n: usize, lane: usize| {
        let offset = lane * 8;
        f64::from_le_bytes(frames[n][offset..offset + 8].try_into().unwrap())
    };
    // The dry right lane repeats every 1,200 frames. Compare both channels
    // against a pre-edit cycle through refusal, correction and the 10 ms fade.
    let first = 4800;
    assert!(adopted > first + 1200 && adopted + 4800 < 5 * 48_000);
    assert_eq!(adopted % 64, 0);
    assert!((first..first + 1200).any(|n| sample(n, 1).abs() > 0.15));
    for n in first..5 * 48_000 - 64 {
        let dry = sample(first + (n - first) % 1200, 1);
        let mono = if n % 64 < 32 { 0.25 } else { 0.125 };
        let wet = dry * 0.8 + mono * 0.1;
        let weight = (n.saturating_sub(adopted) as f64 / 479.).min(1.);
        for (lane, expected) in [dry + weight * (wet - dry), dry].into_iter().enumerate() {
            let actual = sample(n, lane);
            assert!(
                (actual - expected).abs() < 1e-5,
                "frame {n}, lane {lane}, adoption {adopted}: {actual} vs {expected}"
            );
        }
    }
}

#[gpui::test]
fn regrant_retires_only_the_owning_project_sample(cx: &mut TestAppContext) {
    let (dir, _shell, project, mut view) = setup_with_xml_focus(cx, XML, "mixer-entry-2-pre-0");
    let root = dir.path().canonicalize().unwrap();
    let other = root.join("another project");
    fs::create_dir(&other).unwrap();
    for path in [&root, &other] {
        fs::write(path.join("present.wav"), recording()).unwrap();
    }
    let grant = |view: &mut VisualTestContext, path: &Path| {
        view.update(|_, cx| {
            project.update(cx, |editor, cx| {
                editor.grant_audio_folder(path.to_owned(), cx);
                editor.audio_probe_options().unwrap()
            })
        })
    };
    let capture = |options: &blue_host::Options| {
        blue_host::prepare_mixer_sample("present.wav", options, 48_000).unwrap()
    };
    let original = grant(&mut view, &root);
    let reader = capture(&original);
    fs::write(root.join("neighbor.blue"), XML).unwrap();
    let neighbor =
        ProjectEditor::with_runtime(root.join("neighbor.blue"), true, None, Some(other.clone()));
    let independent = capture(&neighbor.audio_probe_options().unwrap());
    let new = grant(&mut view, &other);
    assert!(reader.verify().is_err());
    assert!(blue_host::prepare_mixer_sample("present.wav", &original, 48_000).is_err());
    capture(&new).verify().unwrap();
    independent.verify().unwrap();
}
