use super::{capture, editable, finish, open_input};
use crate::{test_support::SINE, workbench::Playback};
use gpui_kit::{self as gpui, Modifiers, TestAppContext};

#[gpui::test]
#[ignore = "requires the managed engine and paced null PCM"]
fn audition_plays_only_the_selected_voice_without_changing_the_project(cx: &mut TestAppContext) {
    let begin = SINE.find("<soundLayer ").unwrap();
    let end = SINE.find("</soundLayer>").unwrap() + "</soundLayer>".len();
    let other = SINE[begin..end]
        .replace("Layer 1", "Other")
        .replace("440", "880");
    let xml = format!("{}{}{}", &SINE[..end], other, &SINE[end..]);
    let (dir, _, input) = editable(&xml);
    let (shell, view) = open_input(cx, input);
    let path = dir.path().join("audition.pcm");
    let player = capture(&shell, view, &path);
    view.run_until_parked();
    let block = view.debug_bounds("timeline-block-0-0-0").unwrap();
    view.simulate_click(block.center(), Modifiers::default());
    view.run_until_parked();
    let state = |cx: &gpui::App| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        let editor = project.read(cx);
        let history = editor.history().unwrap();
        (
            history.document().project().unwrap().save_xml(),
            history.dirty(),
            editor.score_selection().to_vec(),
        )
    };
    let before = view.update(|_, cx| state(cx));
    assert_eq!(before.2.len(), 1);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-shift-a"
    } else {
        "ctrl-shift-a"
    });
    view.run_until_parked();
    let (status, log, _) = finish(&player, view, 2.2);
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{status}: {log}: {e}"));
    assert_eq!(&bytes[..8], b"BLUEMAST");
    let rate = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    let data = &bytes[16 + rate / 4 * 16..16 + rate / 2 * 16];
    let tone = |hz: f64| {
        let mut power = [0.0_f64; 2];
        for (i, frame) in data.as_chunks::<16>().0.iter().enumerate() {
            let value = f64::from_le_bytes(frame[..8].try_into().unwrap());
            let phase = std::f64::consts::TAU * hz * i as f64 / rate as f64;
            power[0] += value * phase.sin();
            power[1] += value * phase.cos();
        }
        power[0].hypot(power[1]) * 8. / rate as f64
    };
    assert!(tone(440.) > 0.1 && tone(880.) < 0.001, "{status}: {log}");
    assert_eq!(view.update(|_, cx| state(cx)), before);
}
#[gpui::test]
#[ignore = "requires the managed engine and paced null PCM"]
fn track_clip_preview_isolates_the_selected_excerpt(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let xml = include_str!("../../../../../../rust/fixtures/scheduled-track-excerpt.blue");
    let start = xml.find("<audioClip>").unwrap();
    let end = xml.find("</audioClip>").unwrap() + "</audioClip>".len();
    let other = xml[start..end]
        .replace("source.wav", "other.wav")
        .replace("Source", "Unselected");
    let xml = format!("{}{}{}", &xml[..end], other, &xml[end..]);
    let path = root.join("excerpt.blue");
    std::fs::write(&path, xml).unwrap();
    for (file, gain) in [("source.wav", 4096), ("other.wav", 8192)] {
        crate::test_support::write_track_wave(&root.join(file), gain, -gain);
    }
    let input = crate::parse_input(
        [
            "--edit-project".into(),
            "--audio-root".into(),
            root.as_os_str().to_owned(),
            path.into_os_string(),
        ]
        .into_iter(),
    )
    .unwrap();
    let (shell, view) = open_input(cx, input);
    let pcm = root.join("excerpt.pcm");
    let player = capture(&shell, view, &pcm);
    view.run_until_parked();
    // The second overlapping bar receives the click. Only its samples may play.
    for selector in ["timeline-clip-0-0-1", "track-clip-preview"] {
        let bounds = view
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("missing {selector}"));
        view.simulate_click(bounds.center(), Modifiers::default());
        view.run_until_parked();
    }
    let (status, log, _) = finish(&player, view, 2.);
    let bytes = std::fs::read(pcm).unwrap_or_else(|e| panic!("{status}: {log}: {e}"));
    assert_eq!(&bytes[..8], b"BLUEMAST");
    let frames = bytes[16..].as_chunks::<16>().0;
    let active = frames
        .iter()
        .filter(|frame| {
            let l = f64::from_le_bytes(frame[..8].try_into().unwrap());
            let r = f64::from_le_bytes(frame[8..].try_into().unwrap());
            (l - 0.25).abs() < 1e-5 && (r + 0.25).abs() < 1e-5
        })
        .count();
    assert!(
        active.abs_diff(24144) <= 128,
        "{status}: {log}: {active} of {} frames",
        frames.len()
    );
    view.update(|_, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        assert!(!project.read(cx).history().unwrap().dirty());
    });
}
