//! Control edits on a running engine, including automation that is removed
//! and restored while a note is held. Measured in the captured PCM.
use super::{blue_x7, capture, click_transport, drive, editable, finish_observing, open_input};
use crate::workbench::{Command, Playback, Workbench};
use blue_data::project::{
    ArrangementEdit, AutomationEdit, BlueX7Edit, BsbEdit, EffectEdit, MixerEdit, ProjectDocument,
    ProjectOperation,
};
use gpui_kit::{self as gpui, Entity, TestAppContext, VisualTestContext};
use std::{
    path::Path,
    time::{Duration, Instant},
};

type Step = fn(&ProjectDocument) -> Command<'static>;

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(xml, "controls.blue", "controls");
    assert!(loaded.ok, "{loaded:?}");
    doc
}

fn parameter(doc: &ProjectDocument, find: impl Fn(&str) -> bool) -> (String, String) {
    let snapshot = doc.automation_snapshot();
    let parameter = snapshot.parameters.iter().find(|p| find(&p.id)).unwrap();
    (parameter.owner.clone(), parameter.id.clone())
}

/// Save the project with one parameter driven by a constant curve.
fn automated(xml: &str, find: impl Fn(&str) -> bool, value: f64) -> String {
    let mut doc = load(xml);
    let (owner, id) = parameter(&doc, find);
    let mut lane = |edit: AutomationEdit| {
        let layer = doc.automation_snapshot().layers[0].id.clone();
        let patch = doc.automation_patch(layer, edit);
        doc.submit(ProjectOperation::Automation(patch)).unwrap();
    };
    lane(AutomationEdit::Assign {
        owner: owner.clone(),
        id: id.clone(),
        enable: true,
    });
    for (index, time) in [(0, 0.), (1, 8.)] {
        let (owner, id) = (owner.clone(), id.clone());
        lane(if index == 0 {
            AutomationEdit::MovePoint {
                owner,
                id,
                index,
                time,
                value,
            }
        } else {
            AutomationEdit::InsertPoint {
                owner,
                id,
                index,
                time,
                value,
            }
        });
    }
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn apply(shell: &Entity<Workbench>, cx: &mut VisualTestContext, step: Step) {
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!("expected editable project")
            };
            let project = project.clone();
            let command = step(project.read(cx).history().unwrap().document());
            assert!(shell.apply_project_command(command, window, cx));
        })
    });
    cx.run_until_parked();
}

/// Play once, applying each step when the pass reaches its time. Returns the
/// left RMS of each window and the console.
fn perform<const N: usize>(
    shell: &Entity<Workbench>,
    cx: &mut VisualTestContext,
    path: &Path,
    steps: &[(f64, Step)],
    windows: [std::ops::Range<f64>; N],
) -> ([f64; N], String) {
    let player = capture(shell, cx, path);
    click_transport(cx, "blue-play");
    for &(at, step) in steps {
        let deadline = Instant::now() + Duration::from_secs(15);
        while cx.update(|_, cx| player.read(cx).elapsed().unwrap_or_default()) < at {
            cx.update(|_, cx| {
                let player = player.read(cx);
                assert!(player.active(), "{} {}", player.status(), player.messages());
            });
            assert!(Instant::now() < deadline, "waiting for {at}");
            drive(cx);
        }
        apply(shell, cx, step);
    }
    let (status, log, _) = finish_observing(&player, cx, 9., |_| {});
    assert_eq!(status, "Finished", "{log}");
    (windows.map(|window| blue_x7::tone(path, window).0), log)
}

fn remove_lane(doc: &ProjectDocument) -> Command<'static> {
    let snapshot = doc.automation_snapshot();
    let parameter = snapshot.parameters.iter().find(|p| p.enabled).unwrap();
    let edit = AutomationEdit::Remove {
        owner: parameter.owner.clone(),
        id: parameter.id.clone(),
    };
    let patch = doc.automation_patch(snapshot.layers[0].id.clone(), edit);
    ProjectOperation::Automation(patch).into()
}

fn undo(_: &ProjectDocument) -> Command<'static> {
    Command::Undo
}

/// Remove the curve, turn the control, undo the turn, then undo the removal.
/// The held note plays curve, fixed value, turned value, fixed value, curve.
fn hand_back_and_forth(
    cx: &mut TestAppContext,
    xml: &str,
    turn: Step,
    expected: [f64; 5],
    tolerance: f64,
    what: &str,
) {
    let (dir, _, input) = editable(xml);
    let (shell, cx) = open_input(cx, input);
    let steps: [(f64, Step); 4] = [(0.8, remove_lane), (1.8, turn), (2.9, undo), (3.8, undo)];
    let windows = [0.3..0.7, 1.2..1.7, 2.1..2.5, 3.2..3.7, 4.2..4.7];
    let (rms, log) = perform(&shell, cx, &dir.path().join("held.pcm"), &steps, windows);
    eprintln!("{what} RMS curve, fixed, turned, undone, restored: {rms:?}");
    for (measured, ratio) in rms.iter().zip(expected) {
        let level = rms[1] * ratio;
        assert!(
            (measured / level - 1.).abs() < tolerance,
            "expected {level}, got {measured} in {rms:?} {log}"
        );
    }
}

fn decibels(db: f64) -> f64 {
    10f64.powf(db / 20.)
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn removed_gain_automation_hands_the_held_note_to_the_fader(cx: &mut TestAppContext) {
    let xml = include_str!("../../../../../../rust/fixtures/automation-gain.blue")
        .replace(
            "<csoundBeats>6</csoundBeats>",
            "<csoundBeats>8</csoundBeats>",
        )
        .replace("i1 0 6", "i1 0 8");
    let xml = automated_line(&xml, -18.);
    hand_back_and_forth(
        cx,
        &xml,
        |doc| {
            let target = doc
                .automation_snapshot()
                .parameters
                .iter()
                .find(|p| p.id == "study-gain")
                .unwrap()
                .owner
                .clone();
            let patch = doc.mixer_patch(MixerEdit::SetChannelLevel {
                target,
                level: -12.,
            });
            ProjectOperation::Mixer(patch).into()
        },
        [decibels(-12.), 1., decibels(-6.), 1., decibels(-12.)],
        0.03,
        "Master gain",
    );
}

/// The gain fixture already holds a line, so enable it flat at `value`.
fn automated_line(xml: &str, value: f64) -> String {
    let start = xml.find("<linePoint").unwrap();
    let end = xml.find("</line>").unwrap();
    let points = format!(r#"<linePoint x="0" y="{value}"/><linePoint x="8" y="{value}"/>"#);
    let xml = format!("{}{points}{}", &xml[..start], &xml[end..]);
    xml.replace(r#"automationEnabled="false""#, r#"automationEnabled="true""#)
        .replace(
            r#"<soundLayer name="Layer 1">"#,
            r#"<soundLayer name="Layer 1" automationSelectedIndex="0"><parameterId>study-gain</parameterId>"#,
        )
}

/// The control fixture with one long note.
fn controls() -> String {
    include_str!("../../../../../../rust/fixtures/bsb-controls.blue")
        .replace(
            "<csoundBeats>1</csoundBeats>",
            "<csoundBeats>6</csoundBeats>",
        )
        .replace("i1 0 0.5", "i1 0 6")
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn removed_bsb_automation_hands_the_held_note_to_the_knob(cx: &mut TestAppContext) {
    hand_back_and_forth(
        cx,
        &automated(&controls(), |id| id == "gain-id", 0.75),
        |doc| {
            let target = doc.instrument_targets()[0].id.clone();
            let edit = BsbEdit::SetValue {
                widget: "gain-control".into(),
                value: 0.5,
            };
            let patch = doc.arrangement_patch(ArrangementEdit::Bsb { target, edit });
            ProjectOperation::Arrangement(patch).into()
        },
        [3., 1., 2., 1., 3.],
        0.03,
        "BSB knob",
    );
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn removed_blue_x7_automation_hands_playback_to_the_voice(cx: &mut TestAppContext) {
    let xml = blue_x7::project().replace(
        "i2 0 2.6 220 100\ni2 2.8 2 220 100\ni2 5 1 220 100",
        "i2 0 6 220 100",
    );
    assert_ne!(xml, blue_x7::project());
    let doc = load(&xml);
    let target = doc.instrument_targets()[0].id.clone();
    let controls = doc.blue_x7(&target).unwrap().controls;
    let level = controls
        .into_iter()
        .find(|c| c.key == "operator.1.outputLevel")
        .unwrap()
        .parameter_id;
    let xml = automated(&xml, |id| id == level, 78.);
    // Level 90 over level 78, as measured by the BlueX7 voice test.
    let quiet = 0.354;
    hand_back_and_forth(
        cx,
        &xml,
        |doc| {
            let target = doc.instrument_targets()[0].id.clone();
            let edit = BlueX7Edit::SetControl {
                key: "operator.1.outputLevel".into(),
                value: 78,
            };
            let patch = doc.arrangement_patch(ArrangementEdit::BlueX7 { target, edit });
            ProjectOperation::Arrangement(patch).into()
        },
        [quiet, 1., quiet, 1., quiet],
        0.05,
        "BlueX7 level",
    );
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn compiled_text_and_drawn_line_edits_are_heard_on_the_next_play(cx: &mut TestAppContext) {
    let original = "aTone poscil 0.16 * &lt;gain&gt;, 440\nouts aTone, aTone";
    let xml = controls()
        .replace(
            original,
            "iEnv[] fillarray &lt;envelope_curve&gt;\n\
             aTone poscil 0.16 * &lt;gain&gt; * &lt;desc&gt; * iEnv[1], 440\n\
             outs aTone, aTone",
        )
        .replace("<value>Example</value>", "<value>1</value>")
        .replace(
            "<locked>false</locked>",
            "<locked>false</locked><separatorType>Comma</separatorType>",
        )
        .replace("0,0 0.25,1 1,0", "0,1 1,1");
    assert!(xml.contains("iEnv"));
    assert_ne!(xml, controls());
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let steps: [(f64, Step); 2] = [
        (1., |doc| {
            let target = doc.instrument_targets()[0].id.clone();
            let edit = BsbEdit::SetText {
                widget: "note".into(),
                value: "0.5".into(),
            };
            let patch = doc.arrangement_patch(ArrangementEdit::Bsb { target, edit });
            ProjectOperation::Arrangement(patch).into()
        }),
        (1.5, |doc| {
            let target = doc.instrument_targets()[0].id.clone();
            let edit = BsbEdit::SetLine {
                widget: "envelope".into(),
                index: 0,
                points: vec![(0., 0.5), (1., 0.5)],
            };
            let patch = doc.arrangement_patch(ArrangementEdit::Bsb { target, edit });
            ProjectOperation::Arrangement(patch).into()
        }),
    ];
    let windows = [0.3..0.8, 2.5..3.5];
    let (held, log) = perform(
        &shell,
        cx,
        &dir.path().join("held.pcm"),
        &steps,
        windows.clone(),
    );
    assert!(log.contains("next Play"), "{log}");
    let (next, _) = perform(&shell, cx, &dir.path().join("next.pcm"), &[], windows);
    eprintln!("Compiled edits RMS held {held:?}, next Play {next:?}");
    assert!(
        held[0] > 0.01 && (held[1] / held[0] - 1.).abs() < 0.02,
        "{held:?}"
    );
    assert!((next[1] / held[1] - 0.25).abs() < 0.01, "{held:?} {next:?}");
}

fn knob(doc: &ProjectDocument, value: f64) -> Command<'static> {
    let target = doc.instrument_targets()[0].id.clone();
    let edit = BsbEdit::SetValue {
        widget: "gain-control".into(),
        value,
    };
    let patch = doc.arrangement_patch(ArrangementEdit::Bsb { target, edit });
    ProjectOperation::Arrangement(patch).into()
}

/// The control fixture with other instrument code.
fn instrument(code: &str) -> String {
    let xml = controls().replace(
        "aTone poscil 0.16 * &lt;gain&gt;, 440\nouts aTone, aTone",
        &format!("{code}\nouts aTone, aTone"),
    );
    assert_ne!(xml, controls());
    xml
}

/// Turn a control under a held note, then undo it. Returns the left RMS
/// before, turned and undone.
fn turn_and_undo(cx: &mut TestAppContext, xml: &str, turn: Step, what: &str) -> [f64; 3] {
    let (dir, _, input) = editable(xml);
    let (shell, cx) = open_input(cx, input);
    let (rms, log) = perform(
        &shell,
        cx,
        &dir.path().join("turned.pcm"),
        &[(1., turn), (2.5, undo)],
        [0.3..0.8, 1.4..2.2, 2.9..3.7],
    );
    eprintln!("{what} RMS held, turned, undone: {rms:?}");
    assert!(!log.contains("next Play"), "{log}");
    rms
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn a_knob_read_through_filter_variables_is_live(cx: &mut TestAppContext) {
    let xml = instrument(
        "kBase = 60 + 4000 * &lt;gain&gt;\n\
         kCutoff limit kBase, 20, 12000\n\
         aSource poscil 0.1, 1000\n\
         aTone butterlp aSource, kCutoff",
    );
    let [held, turned, undone] = turn_and_undo(cx, &xml, |doc| knob(doc, 0.), "Filter cutoff");
    assert!(held > 0.01 && turned < held / 10., "{held} {turned}");
    assert!((undone / held - 1.).abs() < 0.03, "{held} {undone}");
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn a_knob_nothing_reads_changes_nothing(cx: &mut TestAppContext) {
    let xml = instrument("aTone poscil 0.04, 440");
    let [held, turned, undone] = turn_and_undo(cx, &xml, |doc| knob(doc, 1.), "Unread knob");
    assert!(held > 0.01, "{held}");
    for measured in [turned, undone] {
        assert!((measured / held - 1.).abs() < 0.01, "{held} {measured}");
    }
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn an_effect_knob_in_arbitrary_code_is_live(cx: &mut TestAppContext) {
    let xml = include_str!("../../../../../../rust/fixtures/mixer-insert-study.blue")
        .replace(
            "<csoundBeats>1</csoundBeats>",
            "<csoundBeats>6</csoundBeats>",
        )
        .replace("i1 0 0.5", "i1 0 6");
    let original = "aout1 = ain1 * &lt;gain&gt;\naout2 = ain2 * &lt;gain&gt;";
    let changed = xml.replacen(
        original,
        "kDrive = &lt;gain&gt; * 2\n\
         kLevel limit kDrive, 0, 2\n\
         aout1 = ain1 * kLevel\n\
         aout2 = ain2 * kLevel",
        1,
    );
    assert_ne!(changed, xml);
    let [held, turned, undone] = turn_and_undo(
        cx,
        &changed,
        |doc| {
            let target = doc
                .automation_snapshot()
                .parameters
                .iter()
                .find(|p| p.id == "master-pre-gain")
                .unwrap()
                .owner
                .clone();
            let patch = doc.mixer_patch(MixerEdit::EditEffect {
                target,
                edits: vec![EffectEdit::Widget {
                    edit: BsbEdit::SetValue {
                        widget: "pre-knob".into(),
                        value: 0.75,
                    },
                }],
            });
            ProjectOperation::Mixer(patch).into()
        },
        "Effect knob",
    );
    assert!((turned / held - 3.).abs() < 0.05, "{held} {turned}");
    assert!((undone / held - 1.).abs() < 0.03, "{held} {undone}");
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn an_init_rate_knob_is_heard_on_the_next_note(cx: &mut TestAppContext) {
    let xml = instrument("iGain = i(&lt;gain&gt;)\naTone poscil 0.16 * iGain, 440")
        .replace("i1 0 6", "i1 0 2\ni1 2 4");
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let (rms, log) = perform(
        &shell,
        cx,
        &dir.path().join("notes.pcm"),
        &[(0.8, |doc| knob(doc, 0.5))],
        [0.3..0.7, 1.2..1.7, 2.4..3.4],
    );
    let [first, held, next] = rms;
    eprintln!("Init-rate knob RMS before, held, next note: {rms:?}");
    assert!(!log.contains("next Play"), "{log}");
    assert!(first > 0.01 && (held / first - 1.).abs() < 0.02, "{rms:?}");
    assert!((next / first - 2.).abs() < 0.05, "{rms:?}");
}

fn voice(doc: &ProjectDocument, key: &str, value: i64) -> Command<'static> {
    let target = doc.instrument_targets()[0].id.clone();
    let edit = BlueX7Edit::SetControl {
        key: key.into(),
        value,
    };
    let patch = doc.arrangement_patch(ArrangementEdit::BlueX7 { target, edit });
    ProjectOperation::Arrangement(patch).into()
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7; paced null audio only"]
fn blue_x7_level_edits_and_operator_disable_reach_a_held_note(cx: &mut TestAppContext) {
    // Operator 1 is the only one enabled, at output level 90.
    let xml = blue_x7::project().replace(
        "i2 0 2.6 220 100\ni2 2.8 2 220 100\ni2 5 1 220 100",
        "i2 0 6 220 100",
    );
    assert_ne!(xml, blue_x7::project());
    let (dir, _, input) = editable(&xml);
    let (shell, cx) = open_input(cx, input);
    let steps: [(f64, Step); 3] = [
        (1., |doc| voice(doc, "operator.1.outputLevel", 78)),
        (2.2, |doc| voice(doc, "operator.1.outputLevel", 84)),
        (3.4, |doc| voice(doc, "operator.1.enabled", 0)),
    ];
    let (rms, log) = perform(
        &shell,
        cx,
        &dir.path().join("levels.pcm"),
        &steps,
        [0.3..0.8, 1.4..2.0, 2.6..3.2, 3.8..5.6],
    );
    eprintln!("BlueX7 held note RMS 90, 78, 84, disabled: {rms:?}");
    assert!(!log.contains("next Play"), "{log}");
    let [full, lower, middle, disabled] = rms;
    // Each output level step is 0.75 dB.
    for (measured, db) in [(lower, -9.), (middle, -4.5)] {
        assert!(
            (measured / full / decibels(db) - 1.).abs() < 0.03,
            "{rms:?}"
        );
    }
    assert!(full > 0.01 && disabled < full / 1000., "{rms:?}");
}
