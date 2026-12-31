use super::*;
use crate::{project::WaveformPreview, test_support};

const WAV: &str = "freeze.wav";
const OVERLAY: &str = "score-frozen-waveform";

fn source() -> String {
    let first = TARGETS
        .find(r#"<soundObject type="blue.soundObject.GenericScore">"#)
        .unwrap();
    let last = first + TARGETS[first..].find("</soundObject>").unwrap() + "</soundObject>".len();
    format!(
        r#"{}<soundObject type="blue.soundObject.FrozenSoundObject">
        <name>Frozen lead</name><backgroundColor>-4076083</backgroundColor>
        <startTime type="BEATS"><csoundBeats>0</csoundBeats></startTime>
        <subjectiveDuration type="BEATS"><csoundBeats>2</csoundBeats></subjectiveDuration>
        <numChannels>2</numChannels><frozenWaveFileName>{WAV}</frozenWaveFileName>
        {}</soundObject>{}"#,
        &TARGETS[..first],
        &TARGETS[first..last],
        &TARGETS[last..]
    )
}

fn menu(view: &mut VisualTestContext, command: &'static str) {
    let center = view.debug_bounds(FIRST).unwrap().center();
    view.simulate_mouse_move(center, None, Modifiers::default());
    view.simulate_mouse_down(center, gpui::MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(center, gpui::MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    click(view, command);
}

#[gpui::test]
fn authorized_overview_follows_zoom_and_unfreeze_history(cx: &mut TestAppContext) {
    let (dir, _, project, mut view) = setup(cx, &source());
    let path = dir.path().join(WAV);
    test_support::write_track_wave(&path, 8192, -4096);
    assert!(view.debug_bounds(OVERLAY).is_none());
    let state = |cx: &App| {
        let history = project.read(cx).history().unwrap();
        (
            history.document().project().unwrap().save_xml(),
            history.dirty(),
        )
    };
    let original = cx.read(state);
    assert!(!original.1);
    view.simulate_prompt_answer("Choose Folder…");
    view.run_until_parked();
    view.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files && !options.multiple);
        Some(vec![dir.path().to_owned()])
    });
    view.run_until_parked();
    let initial = view.debug_bounds(OVERLAY).unwrap();
    assert_eq!(initial, view.debug_bounds(FIRST).unwrap());
    zoom_score(&mut view, true);
    let wider = view.debug_bounds(OVERLAY).unwrap();
    assert!(wider.size.width > initial.size.width);
    assert_eq!(wider, view.debug_bounds(FIRST).unwrap());
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    assert_eq!(
        view.debug_bounds(OVERLAY).unwrap(),
        view.debug_bounds(FIRST).unwrap()
    );
    assert_eq!(cx.read(state), original);
    assert!(cx.pending_prompt().is_none());
    menu(&mut view, "score-freeze");
    assert!(view.debug_bounds(OVERLAY).is_none());
    assert!(cx.read(|cx| project.read(cx).waveform(WAV).is_none()));
    let restored = cx.read(state);
    assert!(restored.1 && restored.0.contains("Sine Phrase") && !restored.0.contains(WAV));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), original);
    assert!(view.debug_bounds(OVERLAY).is_some());
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(state), restored);
    assert!(view.debug_bounds(OVERLAY).is_none());
    assert!(path.is_file());
}

#[gpui::test]
fn refresh_missing_and_replaced_audio_without_history(cx: &mut TestAppContext) {
    let (dir, _, project, mut view) = setup(cx, &source());
    view.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    let path = dir.path().join(WAV);
    view.update(|_, cx| {
        project.update(cx, |p, cx| {
            p.grant_audio_folder(dir.path().canonicalize().unwrap(), cx)
        })
    });
    view.run_until_parked();
    assert!(cx.read(|cx| matches!(
        project.read(cx).waveform(WAV),
        Some(WaveformPreview::Missing)
    )));
    assert!(view.debug_bounds(OVERLAY).is_none());
    let peak = |cx: &App| {
        let Some(WaveformPreview::Ready(wave)) = project.read(cx).waveform(WAV) else {
            panic!("expected ready WAV")
        };
        wave.channels[0][0].1
    };
    test_support::write_track_wave(&path, 8192, -4096);
    menu(&mut view, "score-refresh-frozen");
    assert!(view.debug_bounds(OVERLAY).is_some());
    let before = cx.read(peak);
    test_support::write_track_wave(&path, 16384, -4096);
    menu(&mut view, "score-refresh-frozen");
    assert!(cx.read(peak) > before);
    std::fs::write(path, b"not wave data").unwrap();
    menu(&mut view, "score-refresh-frozen");
    assert!(view.debug_bounds(OVERLAY).is_none());
    assert!(view.debug_bounds(FIRST).is_some());
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn private_original_is_not_a_preview_and_channel_mismatch_stays_clear(cx: &mut TestAppContext) {
    let xml = source();
    let start = xml
        .find(r#"<soundObject type="blue.soundObject.GenericScore">"#)
        .unwrap();
    let end = start + xml[start..].find("</soundObject>").unwrap() + "</soundObject>".len();
    let xml = format!(
        r#"{}<soundObject type="AudioFile"><subjectiveDuration>2</subjectiveDuration>
      <soundFileName>private.wav</soundFileName></soundObject>{}"#,
        &xml[..start],
        &xml[end..]
    )
    .replace(
        "<numChannels>2</numChannels>",
        "<numChannels>1</numChannels>",
    );
    let (dir, _, project, mut view) = setup(cx, &xml);
    view.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    test_support::write_track_wave(&dir.path().join(WAV), 1000, -1000);
    test_support::write_track_wave(&dir.path().join("private.wav"), 1234, -1234);
    view.update(|_, cx| {
        project.update(cx, |p, cx| {
            p.grant_audio_folder(dir.path().canonicalize().unwrap(), cx)
        })
    });
    view.run_until_parked();
    cx.read(|cx| {
        let editor = project.read(cx);
        assert!(matches!(
            editor.waveform(WAV),
            Some(WaveformPreview::Ready(_))
        ));
        assert!(editor.waveform("private.wav").is_none());
        let doc = editor.history().unwrap().document();
        let timeline = doc.keyed_score_timeline();
        let wrapper = &timeline[0].layers[0].objects[0];
        assert_eq!(wrapper.frozen_wave, Some((WAV.to_owned(), Some(1))));
        assert!(wrapper.layers.is_empty());
        assert!(!serde_json::to_string(&timeline).unwrap().contains(".wav"));
        assert!(doc.project().unwrap().save_xml().contains("private.wav"));
    });
    assert!(view.debug_bounds(OVERLAY).is_none());
}

#[gpui::test]
fn regrant_retires_pending_observation_of_the_same_reference(cx: &mut TestAppContext) {
    let (dir, _, project, mut view) = setup(cx, &source());
    view.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    let empty = tempfile::tempdir().unwrap();
    test_support::write_track_wave(&dir.path().join(WAV), 8192, -4096);
    // Both grants change within one UI turn. The first worker cannot publish
    // until after the replacement grant has taken effect.
    view.update(|_, cx| {
        project.update(cx, |p, cx| {
            p.grant_audio_folder(dir.path().canonicalize().unwrap(), cx);
            p.grant_audio_folder(empty.path().canonicalize().unwrap(), cx);
        });
    });
    view.run_until_parked();
    assert!(cx.read(|cx| matches!(
        project.read(cx).waveform(WAV),
        Some(WaveformPreview::Missing | WaveformPreview::Unavailable)
    )));
    assert!(view.debug_bounds(OVERLAY).is_none());
    view.update(|_, cx| {
        project.update(cx, |p, cx| {
            p.grant_audio_folder(dir.path().canonicalize().unwrap(), cx)
        })
    });
    view.run_until_parked();
    assert!(view.debug_bounds(OVERLAY).is_some());
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}
