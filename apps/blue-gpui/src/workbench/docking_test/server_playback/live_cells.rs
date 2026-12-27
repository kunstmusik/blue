//! Generated Live cells reaching the powered engine.
use super::{capture, drive, open_input};
use crate::project::ProjectEditor;
use gpui_kit::{self as gpui, TestAppContext};
use std::{
    fs,
    time::{Duration, Instant},
};

const PROJECT: &str = include_str!("../../../../../../rust/fixtures/scheduled-piano-roll.blue");

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn project_audio_plays_a_pattern_cell_and_a_granted_javascript_cell(cx: &mut TestAppContext) {
    let live = r#"<liveData><tempo>60</tempo><repeat>4</repeat><liveObjectBins columns="1" rows="2"><bin>
      <liveObject uniqueId="pattern"><enabled>true</enabled><soundObject type="blue.soundObject.PatternObject">
        <name>Pulse</name><startTime>0.0</startTime><subjectiveDuration>4</subjectiveDuration>
        <patterns><pattern><patternName>Pulse</patternName><patternScore>i1 0 0.5 440 0.15</patternScore>
          <values>1000000000000000</values></pattern></patterns></soundObject></liveObject>
      <liveObject uniqueId="script"><enabled>true</enabled><soundObject type="blue.soundObject.JavaScriptObject">
        <name>Script</name><timeBehavior>2</timeBehavior>
        <javaScriptCode>score = "i1 0 0.5 660 0.15";</javaScriptCode></soundObject></liveObject>
      </bin></liveObjectBins></liveData></blueData>"#;
    assert_powered_pair(cx, live, Trial::Script);
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn project_audio_plays_a_literal_machine_and_score_without_grants(cx: &mut TestAppContext) {
    let live = r#"<liveData><tempo>120</tempo><liveObjectBins columns="1" rows="2"><bin>
      <liveObject uniqueId="plain"><enabled>true</enabled><soundObject type="blue.soundObject.GenericScore">
        <name>Plain</name><score>i1 0 1 440 0.15</score></soundObject></liveObject>
      <liveObject uniqueId="machine"><enabled>true</enabled><soundObject type="blue.soundObject.Machine">
        <name>Machine</name><subjectiveDuration>12</subjectiveDuration><timeBehavior>1</timeBehavior>
        <outputMode>SCORE</outputMode>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>Unused</name></instrument>
        <scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON"><code>inactive</code>
          <noteText>i1 0 1 660 0.15</noteText><commandLine/></scoreGeneration><comment/></soundObject></liveObject>
      </bin></liveObjectBins></liveData></blueData>"#;
    assert_powered_pair(cx, live, Trial::Literal);
}

#[gpui::test]
#[ignore = "requires Blue Engine managed input and paced null PCM"]
fn rejected_live_audio_leaves_the_powered_pair_available(cx: &mut TestAppContext) {
    let live = r#"<liveData><tempo>120</tempo><liveObjectBins columns="1" rows="2"><bin>
      <liveObject uniqueId="plain"><enabled>true</enabled><soundObject type="blue.soundObject.GenericScore">
        <name>Plain</name><score>i1 0 1 440 0.15
i1 0 1 660 0.15</score></soundObject></liveObject>
      <liveObject uniqueId="take"><enabled>true</enabled><soundObject type="blue.soundObject.AudioFile">
        <name>Take</name><soundFileName>inaccessible.wav</soundFileName></soundObject></liveObject>
      </bin></liveObjectBins></liveData></blueData>"#;
    assert_powered_pair(cx, live, Trial::RejectAudio);
}

enum Trial {
    Script,
    Literal,
    RejectAudio,
}

fn assert_powered_pair(cx: &mut TestAppContext, live: &str, trial: Trial) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cells.blue");
    fs::write(&path, PROJECT.replace("</blueData>", live)).unwrap();
    let editor = ProjectEditor::with_runtime(path, true, None, None);
    let editor = if matches!(trial, Trial::Script) {
        editor.with_javascript()
    } else {
        editor
    };
    let (shell, cx) = open_input(cx, editor.into());
    let pcm = dir.path().join("cells.pcm");
    let player = capture(&shell, cx, &pcm);
    cx.update(|window, _| window.activate_window());
    cx.dispatch_action(crate::ShowBlueLive);
    cx.run_until_parked();
    if matches!(trial, Trial::RejectAudio) && cx.pending_prompt().is_some() {
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
    }
    super::click_transport(cx, "blue-audio");
    let deadline = Instant::now() + Duration::from_secs(12);
    while !cx.update(|_, cx| {
        let player = player.read(cx);
        assert!(player.active(), "{}", player.messages());
        player.clips_status().is_some_and(|s| s.input.ready())
    }) {
        assert!(
            Instant::now() < deadline,
            "Project Audio did not become ready"
        );
        drive(cx);
    }
    let wait = |cx: &mut gpui_kit::VisualTestContext, millis| {
        let stop = Instant::now() + Duration::from_millis(millis);
        while Instant::now() < stop {
            drive(cx);
        }
    };
    wait(cx, 200);
    super::click_transport(cx, "blue-live-trigger");
    if matches!(trial, Trial::RejectAudio) {
        wait(cx, 750);
        assert!(cx.debug_bounds("blue-live-status").is_some());
        assert!(cx.update(|_, cx| {
            player
                .read(cx)
                .clips_status()
                .is_some_and(|s| s.input.ready())
        }));
        super::click_transport(cx, "blue-live-cell-0-0");
        super::click_transport(cx, "blue-live-trigger-selected");
    }
    wait(cx, 900);
    super::click_transport(cx, "blue-audio");

    let data = fs::read(pcm).unwrap();
    let rate = f64::from(u32::from_le_bytes(data[8..12].try_into().unwrap()));
    let samples = data[16..]
        .as_chunks::<16>()
        .0
        .iter()
        .map(|frame| f64::from_le_bytes(frame[..8].try_into().unwrap()))
        .collect::<Vec<_>>();
    let first = samples.iter().position(|v| v.abs() > 0.02).expect("sound");
    // Both half-second notes start together.
    if matches!(trial, Trial::RejectAudio) {
        // Trigger must not leak the valid sibling. Only Trigger Selected
        // after the refusal can produce the pair.
        assert!(first as f64 / rate > 0.6);
    }
    if !matches!(trial, Trial::Script) {
        let last = samples.iter().rposition(|v| v.abs() > 0.02).unwrap();
        let duration = (last - first) as f64 / rate;
        assert!((0.48..0.52).contains(&duration), "duration {duration}");
    }
    let window = &samples[first + 2000..first + 2000 + (rate / 5.) as usize];
    let level = |hz: f64| {
        let (sine, cosine) = window.iter().enumerate().fold((0., 0.), |(s, c), (i, v)| {
            let phase = std::f64::consts::TAU * hz * i as f64 / rate;
            (s + v * phase.sin(), c + v * phase.cos())
        });
        2. * f64::hypot(sine, cosine) / window.len() as f64
    };
    let (pattern, script, other) = (level(440.), level(660.), level(550.));
    assert!(
        pattern > 0.1 && script > 0.1 && other < 0.01,
        "{pattern} {script} {other}"
    );
}
