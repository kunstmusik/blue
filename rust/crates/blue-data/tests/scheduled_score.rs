use blue_data::project::{
    LiveEdit, MixerEdit, PianoRollEdit, ProjectChange, ProjectDocument, ProjectOperation,
    ScheduledScore,
};

const SCORE: &str = include_str!("../../../fixtures/scheduled-piano-roll.blue");
const PARAMETER_MIXER: &str = include_str!("../../../fixtures/scheduled-parameter-mixer.blue");

fn load(xml: &str, id: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let result = document.load_xml(xml, "scheduled.blue", id);
    assert!(result.ok, "{result:?}");
    document
}

fn onsets(score: &ScheduledScore) -> Vec<f64> {
    score.events.iter().map(|event| event.start_beat).collect()
}

fn move_note(document: &mut ProjectDocument, index: usize, start: f64) -> ProjectChange {
    let roll = document.piano_roll_targets()[0].id.clone();
    let note = document.piano_roll(&roll).unwrap().notes[index].clone();
    let patch = document.piano_roll_patch(
        roll,
        PianoRollEdit::MoveNote {
            index,
            start,
            octave: note.octave,
            scale_degree: note.scale_degree,
        },
    );
    document
        .submit(ProjectOperation::PianoRoll(patch))
        .unwrap()
        .unwrap()
}

#[test]
fn direct_notes_keep_occurrence_keys_and_simultaneous_order_through_history() {
    let xml = SCORE.replace(
        "</blueData>",
        "<renderStartTime>0.5</renderStartTime><renderEndTime>18</renderEndTime></blueData>",
    );
    let mut document = load(&xml, "same");
    let before = document.prepare_scheduled_score().unwrap();
    assert_eq!(
        (
            before.start_beat,
            before.end_beat,
            before.bounded,
            before.tail_seconds
        ),
        (0.5, 18., true, 0.)
    );
    assert_eq!(onsets(&before), [0., 9., 16., 16.]);
    assert_eq!(before.instrument_numbers, [1]);
    assert_eq!(
        before.events[0].pfields,
        [1., 0., 30., 261.6255653005986, 0.12]
    );
    assert_eq!(
        before.events[2].pfields,
        [1., 16., 0.5, 391.9954359817494, 0.12]
    );
    assert_eq!(
        before.events[3].pfields,
        [1., 16., 0.75, 293.6647679174076, 0.12]
    );
    assert_ne!(before.events[2].key, before.events[3].key);
    assert!(before.startup.csd_text.contains(";@blue-score-shared-v1"));
    let json = serde_json::to_value(&before).unwrap();
    assert_eq!(json["events"][1]["key"], before.events[1].key.to_string());
    let changed = move_note(&mut document, 1, 11.);
    assert_eq!(
        changed.inverse.live_edit(),
        Some(LiveEdit::ScheduledNoteMove)
    );
    let moved = document.prepare_scheduled_score().unwrap();
    let delta = moved.note_move_from(&before).unwrap();
    assert_eq!(
        (delta.key, delta.old_start_beat, delta.new_start_beat),
        (before.events[1].key, 9., 11.)
    );
    assert_eq!(onsets(&moved), [0., 11., 16., 16.]);
    assert_eq!(
        before.startup_dependency_signature,
        moved.startup_dependency_signature
    );
    assert_eq!(moved.events[0], before.events[0]);
    assert_eq!(moved.events[1].note, before.events[1].note);
    assert_eq!(moved.events[2..], before.events[2..]);

    let undo = document.replay(&changed.inverse).unwrap();
    assert_eq!(undo.inverse.live_edit(), Some(LiveEdit::ScheduledNoteMove));
    let restored = document.prepare_scheduled_score().unwrap();
    assert_eq!(restored.events, before.events);
    assert_eq!(restored.note_move_from(&moved).unwrap().new_start_beat, 9.);
    let redo = document.replay(&undo.inverse).unwrap();
    assert_eq!(redo.inverse.live_edit(), Some(LiveEdit::ScheduledNoteMove));
    let reapplied = document.prepare_scheduled_score().unwrap();
    assert_eq!(reapplied.events, moved.events);
    assert_eq!(
        reapplied.note_move_from(&restored).unwrap().new_start_beat,
        11.
    );

    let later = move_note(&mut document, 1, 16.);
    assert_eq!(later.inverse.live_edit(), Some(LiveEdit::ScheduledNoteMove));
    let tied_onset = document.prepare_scheduled_score().unwrap();
    assert_eq!(onsets(&tied_onset), [0., 16., 16., 16.]);
    assert_eq!(tied_onset.events[1].key, before.events[1].key);
    assert_eq!(tied_onset.events[2..], before.events[2..]);
    move_note(&mut document, 1, 17.);
    let after_chord = document.prepare_scheduled_score().unwrap();
    let delta = after_chord.note_move_from(&tied_onset).unwrap();
    assert_eq!(
        (delta.key, delta.old_start_beat, delta.new_start_beat),
        (before.events[1].key, 16., 17.)
    );
    assert_eq!(onsets(&after_chord), [0., 16., 16., 17.]);
    for event in &after_chord.events {
        let previous = before
            .events
            .iter()
            .find(|old| old.key == event.key)
            .unwrap();
        assert_eq!(
            (&event.placement, &event.note),
            (&previous.placement, &previous.note)
        );
    }
    assert_eq!(
        after_chord.events[1..3]
            .iter()
            .map(|note| note.key)
            .collect::<Vec<_>>(),
        [before.events[2].key, before.events[3].key]
    );
}

#[test]
fn explicit_tempo_and_dependency_changes_are_qualified_conservatively() {
    let global = SCORE.replace(
        "<arrangement>",
        "<globalOrcSco><globalSco>t 0 120</globalSco></globalOrcSco><arrangement>",
    );
    let mut document = load(&global, "tempo");
    let original = document.prepare_scheduled_score().unwrap();
    assert_eq!(original.tempo[0].bpm, 120.);
    assert!(!original.tempo[0].linear);
    let patch = document.piano_roll_patch(
        original.events[0].placement.to_opaque_id(),
        PianoRollEdit::ResizeNote {
            index: 1,
            start: 9.,
            duration: 0.25,
        },
    );
    let resize = document
        .submit(ProjectOperation::PianoRoll(patch))
        .unwrap()
        .unwrap();
    assert_eq!(resize.inverse.live_edit(), None);
    assert!(
        document
            .prepare_scheduled_score()
            .unwrap()
            .note_move_from(&original)
            .is_err()
    );

    let ramp = SCORE.replace(
        "<score>",
        "<score><timeContext><tempoMap><enabled>true</enabled><tempoPoint beat=\"0\" tempo=\"60\" curve=\"LINEAR\"/><tempoPoint beat=\"10\" tempo=\"120\"/></tempoMap></timeContext>",
    );
    for (id, range) in [
        ("clipped-ramp", "<renderStartTime>1</renderStartTime>"),
        (
            "legacy-open",
            "<renderStartTime>0</renderStartTime><renderEndTime>0</renderEndTime>",
        ),
    ] {
        let xml = ramp.replace("</blueData>", &format!("{range}</blueData>"));
        assert!(
            load(&xml, id)
                .prepare_scheduled_score()
                .unwrap_err()
                .message
                .contains("single fixed tempo")
        );
    }
}

#[test]
fn ineligible_input_retains_ordinary_generation_and_original_project() {
    for (line, reason) in [
        ("kNow timek", "warm uptime"),
        ("schedule 1, 9, 1", "autonomous"),
        ("#include \"foo.orc\"", "directive"),
        ("seed 0", "positive random seed"),
        ("seed ++1", "positive random seed"),
        ("fout \"unsupported.wav\", 1, aTone", "orchestra statement"),
    ] {
        let xml = SCORE.replace("<instrumentText>", &format!("<instrumentText>{line}\n"));
        let document = load(&xml, "unqualified");
        let saved = document.project().unwrap().save_xml();
        let result = document.prepare_scheduled_score().unwrap_err();
        assert!(result.message.contains(reason), "{result}");
        assert_eq!(document.project().unwrap().save_xml(), saved);
        assert!(document.to_csd().is_ok());
    }
    let global_event = SCORE.replace(
        "<arrangement>",
        "<globalOrcSco><globalSco>i1 0 1 440 0.1</globalSco></globalOrcSco><arrangement>",
    );
    assert!(
        load(&global_event, "global")
            .prepare_scheduled_score()
            .unwrap_err()
            .message
            .contains("events")
    );
    let ambiguous = SCORE.replace(
        "&lt;FREQ&gt; 0.12</noteTemplate>",
        "&lt;FREQ&gt; 0.12&#10;i1 0 1 440 0.12</noteTemplate>",
    );
    assert!(
        load(&ambiguous, "double")
            .prepare_scheduled_score()
            .unwrap_err()
            .message
            .contains("one finite numeric event template")
    );
    for fixture in [
        include_str!("../../../fixtures/mixer-insert-study.blue"),
        include_str!("../../../fixtures/automation-gain.blue"),
    ] {
        let document = load(fixture, "ordinary");
        assert!(document.prepare_scheduled_score().is_err());
        assert!(document.to_realtime_engine_plan().is_ok());
    }
}

#[test]
fn the_rendered_p3_controls_the_event_duration_and_release() {
    let xml = SCORE.replacen(
        "<duration>0.5</duration>",
        "<duration>0.3333333333333333</duration>",
        1,
    );
    let document = load(&xml, "one-third");
    let plan = document.prepare_scheduled_score().unwrap();
    let event = &plan.events[1];
    let ordinary = document.to_runtime_score_csd(true).unwrap();
    let p3 = ordinary.events[1].split_ascii_whitespace().nth(2).unwrap();
    assert_eq!(p3, "0.3333333333");
    assert_eq!(event.pfields[2], p3.parse::<f64>().unwrap());
    assert_eq!(event.end_beat, event.start_beat + event.pfields[2]);

    let tiny = SCORE.replacen(
        "<duration>0.5</duration>",
        "<duration>0.00000000001</duration>",
        1,
    );
    let result = load(&tiny, "tiny").prepare_scheduled_score().unwrap_err();
    assert!(
        result.message.contains("positive finite rendered duration"),
        "{result}"
    );
}

#[test]
fn a_single_plus_sign_is_valid_for_a_fixed_seed() {
    let xml = SCORE.replace("<instrumentText>", "<instrumentText>seed +1\n");
    assert!(load(&xml, "fixed-seed").prepare_scheduled_score().is_ok());
}

#[test]
fn enforces_the_event_and_field_limits_before_returning_a_schedule() {
    let note = "<pianoNote><start>1</start><duration>1</duration><octave>8</octave><scaleDegree>2</scaleDegree></pianoNote>";
    let oversized = SCORE.replacen(
        "</soundObject>",
        &format!("{}</soundObject>", note.repeat(8193)),
        1,
    );
    assert!(
        load(&oversized, "event-limit")
            .prepare_scheduled_score()
            .unwrap_err()
            .message
            .contains("capacity")
    );
    let with_fields = |count: usize| {
        SCORE.replace(
            "&lt;FREQ&gt; 0.12</noteTemplate>",
            &format!("&lt;FREQ&gt; 0.12{}</noteTemplate>", " 0".repeat(count - 5)),
        )
    };
    let max = load(&with_fields(64), "64-fields")
        .prepare_scheduled_score()
        .unwrap();
    assert!(max.events.iter().all(|event| event.pfields.len() == 64));
    let error = load(&with_fields(65), "65-fields")
        .prepare_scheduled_score()
        .unwrap_err();
    assert!(error.message.contains("64 numeric p-fields"), "{error}");
}

#[test]
fn limits_starts_in_every_rolling_control_period() {
    let with_attacks = |groups: &[(f64, usize)]| {
        let notes = groups.iter().map(|&(beat, count)| {
            format!(
                "<pianoNote><start>{beat}</start><duration>1</duration><octave>8</octave><scaleDegree>2</scaleDegree></pianoNote>"
            ).repeat(count)
        }).collect::<String>();
        SCORE.replacen("</soundObject>", &format!("{notes}</soundObject>"), 1)
    };
    assert!(
        load(&with_attacks(&[(5., 64)]), "64-attacks")
            .prepare_scheduled_score()
            .is_ok()
    );
    assert!(
        load(&with_attacks(&[(0.49, 32), (0.51, 33)]), "separate-blocks")
            .prepare_scheduled_score()
            .is_ok()
    );
    for (id, groups) in [
        ("65-attacks", [(5., 32), (5., 33)]),
        // These otherwise separate bursts straddle frame 24,000, a nominal
        // block boundary at 48 kHz / ksmps 64. A shifted window contains both.
        ("straddled-block", [(0.4999, 32), (0.5001, 33)]),
    ] {
        let document = load(&with_attacks(&groups), id);
        let error = document.prepare_scheduled_score().unwrap_err();
        assert!(
            error.message.contains("64 starts per control period"),
            "{error}"
        );
        assert!(document.to_realtime_engine_plan().is_ok());
    }
}

#[test]
fn qualified_builder_mixer_exports_frozen_controls_and_allows_note_replacement() {
    let mut document = load(PARAMETER_MIXER, "bound-mixer");
    let original = document.prepare_scheduled_score().unwrap();
    let startup = &original.startup;
    assert!(startup.csd_text.contains("aEnv * p5 * gk_blue_auto0, p4"));
    assert!(startup.csd_text.contains("ga_bluemix_0_0 +=  aTone"));
    assert!(startup.csd_text.contains("gk_blue_auto0 init 0.5"));
    assert!(startup.csd_text.contains("gk_blue_auto1 init -3"));
    assert!(startup.csd_text.contains("gk_blue_auto2 init 0.25"));
    assert!(startup.csd_text.contains("gk_blue_auto6 init -6"));
    assert!(startup.csd_text.contains("i\"BlueMixer\"\t0.0\t-1"));
    assert_eq!(startup.parameters.len(), 11);
    for (index, id, value) in [
        (0, "voice-gain", 0.5),
        (1, "source-level", -3.),
        (2, "source-pan", 0.25),
        (6, "master-level", -6.),
    ] {
        let control = &startup.parameters[index];
        assert_eq!(control.unique_id, id);
        assert_eq!(control.compilation_var_name, format!("gk_blue_auto{index}"));
        assert_eq!(control.value, value);
        assert!(!control.automation_enabled);
    }
    let gates = startup.mixer_gate_bindings.as_ref().unwrap();
    assert_eq!(gates.gates.len(), 2);
    assert!(gates.gates.iter().all(|gate| gate.initial == 1));
    let panner = startup.panner_bindings.as_ref().unwrap();
    assert_eq!(panner.channels[0].channel_identity, "source-level");
    assert_eq!(panner.channels[1].mode_channel, "gk_blue_pan_mode_1");

    let saved = document.project().unwrap().save_xml();
    let reopened = load(&saved, "reopened").prepare_scheduled_score().unwrap();
    assert_eq!(reopened.startup.csd_text, startup.csd_text);
    assert_eq!(
        reopened.startup_dependency_signature,
        original.startup_dependency_signature
    );
    assert!(document.to_runtime_score_csd(true).is_err());
    assert!(document.to_realtime_engine_plan().is_ok());

    move_note(&mut document, 1, 11.);
    let moved = document.prepare_scheduled_score().unwrap();
    assert_eq!(moved.note_move_from(&original).unwrap().new_start_beat, 11.);

    let target = document.mixer_snapshot().channels[0].id.clone();
    let pan = document.mixer_patch(MixerEdit::SetPanLaw { db: -6. });
    let pan_edit = document
        .submit(ProjectOperation::Mixer(pan))
        .unwrap()
        .unwrap();
    let changed_pan = document.prepare_scheduled_score().unwrap();
    assert_ne!(
        changed_pan.startup_dependency_signature,
        moved.startup_dependency_signature
    );
    assert!(changed_pan.note_move_from(&moved).is_err());
    document.replay(&pan_edit.inverse).unwrap();
    assert_eq!(
        document
            .prepare_scheduled_score()
            .unwrap()
            .startup_dependency_signature,
        moved.startup_dependency_signature
    );

    let gain = document.mixer_patch(MixerEdit::SetChannelLevel { target, level: -9. });
    let edit = document
        .submit(ProjectOperation::Mixer(gain))
        .unwrap()
        .unwrap();
    let changed = document.prepare_scheduled_score().unwrap();
    assert_eq!(changed.startup.parameters[1].value, -9.);
    assert_ne!(
        changed.startup_dependency_signature,
        moved.startup_dependency_signature
    );
    assert!(
        changed
            .note_move_from(&moved)
            .unwrap_err()
            .message
            .contains("dependencies")
    );
    document.replay(&edit.inverse).unwrap();
    assert_eq!(
        document
            .prepare_scheduled_score()
            .unwrap()
            .startup_dependency_signature,
        moved.startup_dependency_signature
    );
}

#[test]
fn tiny_nonzero_seed_cannot_silently_become_zero() {
    let xml = PARAMETER_MIXER
        .replace("0.5</value>", "0.00000000001</value>")
        .replace("value=\"0.5\"", "value=\"0.00000000001\"");
    let doc = load(&xml, "small-seed");
    assert_eq!(
        doc.to_realtime_playback_csd().unwrap().parameters[0].value,
        1e-11
    );
    assert!(
        doc.prepare_scheduled_score()
            .unwrap_err()
            .message
            .contains("exact initial value")
    );
}

#[test]
fn unsupported_bindings_defer_to_ordinary_playback() {
    for (field, change, reason) in [
        (
            "<extraRenderTime>0",
            "<extraRenderTime>1",
            "dry source strip",
        ),
        ("blueMixerOut aTone", "outs aTone", "requires blueMixerOut"),
        (
            "p5 * &lt;gain&gt;",
            "p5 * gk_blue_auto1",
            "bound oscillator",
        ),
        (
            "aEnv linseg 0",
            "aEnv linseg &lt;gain&gt;",
            "bound oscillator",
        ),
        (
            "uniqueId=\"source-level\"",
            "uniqueId=\"voice-gain\"",
            "unique owner",
        ),
        (
            "uniqueId=\"voice-gain\"",
            "uniqueId=\"voice-gain\" automationEnabled=\"true\"",
            "enabled automation",
        ),
    ] {
        let xml = PARAMETER_MIXER.replacen(field, change, 1);
        let document = load(&xml, reason);
        let result = document.prepare_scheduled_score().unwrap_err();
        assert!(result.message.contains(reason), "{result}");
        assert!(document.to_realtime_playback_csd().is_ok());
    }

    let muted = PARAMETER_MIXER.replacen("<name>1</name>", "<name>1</name><muted>true</muted>", 1);
    let score = load(&muted, "muted").prepare_scheduled_score().unwrap();
    let gates = score.startup.mixer_gate_bindings.unwrap();
    assert_eq!(gates.gates[0].initial, 0);
    assert!(
        score
            .startup
            .csd_text
            .contains("gk_blue_mixgate_0_0 init 0")
    );
}

#[test]
fn builder_expansion_cannot_hide_an_authored_startup_dependency() {
    let xml = PARAMETER_MIXER
        .replace(
            "<instrumentText>",
            "<globalOrc>; &lt;global&gt;</globalOrc><instrumentText>",
        )
        .replace(
            "</bsbObject>\n          </bsbObject>",
            "</bsbObject><bsbObject type=\"blue.orchestra.blueSynthBuilder.BSBTextField\"><objectName>global</objectName><value>comment&#10;giExample init 1</value></bsbObject></bsbObject>",
        );
    let document = load(&xml, "expanded-global");
    assert!(
        document
            .to_realtime_playback_csd()
            .unwrap()
            .csd_text
            .contains("giExample init 1")
    );
    assert!(
        document
            .prepare_scheduled_score()
            .unwrap_err()
            .message
            .contains("Global Orchestra statements")
    );
}

#[test]
fn live_orchestra_layout_is_detached_and_dependency_checked() {
    use blue_data::project::{InstrumentEdit, ProjectEdit};

    let mut document = load(SCORE, "live");
    let original = document.project().unwrap().save_xml();
    let voice = document.instrument_targets().remove(0);
    let plan = document.prepare_live_orchestra().unwrap();
    assert_eq!(plan.owner().to_opaque_id(), voice.id);
    assert!(
        plan.startup_csd()
            .contains(";@blue-live-orchestra-source 1 64 65 79")
    );
    assert!(!plan.source().contains("blueSharedVoice"));
    assert!(
        !plan
            .score()
            .startup
            .csd_text
            .contains(";@blue-live-orchestra-")
    );
    assert_eq!(document.project().unwrap().save_xml(), original);

    let edit = document
        .submit(ProjectOperation::Text(document.patch(
            None,
            ProjectEdit {
                instrument: Some(InstrumentEdit {
                    target: voice.id.clone(),
                    text: voice.text.as_ref().unwrap().replace("p4\n", "p4 + 12\n"),
                    global_orc: voice.global_orc.clone(),
                    global_sco: voice.global_sco.clone(),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )))
        .unwrap()
        .unwrap();
    assert_eq!(edit.inverse.live_edit(), Some(LiveEdit::Orchestra));
    let proposed = document.prepare_live_orchestra().unwrap();
    assert!(plan.matches_assignment(&document, &voice.id));
    plan.check_replacement(&proposed, plan.score()).unwrap();
    assert_ne!(proposed.source(), plan.source());
    // The title is written ahead of the program, which the engine skips.
    let renamed = document
        .submit(ProjectOperation::Text(document.patch(
            None,
            ProjectEdit {
                title: Some("Renamed".into()),
                ..Default::default()
            },
        )))
        .unwrap()
        .unwrap();
    let retitled = document.prepare_live_orchestra().unwrap();
    plan.check_replacement(&retitled, plan.score()).unwrap();
    document.replay(&renamed.inverse).unwrap();
    assert_eq!(
        plan.note_move_score(&document).unwrap().startup.csd_text,
        plan.score().startup.csd_text,
    );
    assert!(
        plan.check_replacement(
            &load(SCORE, "alien").prepare_live_orchestra().unwrap(),
            plan.score()
        )
        .is_err()
    );

    document.replay(&edit.inverse).unwrap();
    assert_eq!(document.project().unwrap().save_xml(), original);
    let invalid = document
        .submit(ProjectOperation::Text(document.patch(
            None,
            ProjectEdit {
                instrument: Some(InstrumentEdit {
                    target: voice.id,
                    text: voice.text.unwrap(),
                    global_orc: Some("giNew init 1".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        )))
        .unwrap()
        .unwrap();
    assert_ne!(invalid.inverse.live_edit(), Some(LiveEdit::Orchestra));
    assert!(document.prepare_live_orchestra().is_err());
}

#[test]
fn private_orchestra_names_leave_the_ordinary_score_available() {
    for name in ["aBlueTone", "aBLUEtone"] {
        let doc = load(&SCORE.replace("aTone", name), "reserved");
        doc.prepare_scheduled_score().unwrap();
        assert!(doc.prepare_live_orchestra().is_err());
    }
}

#[test]
fn inactive_or_metadata_only_edit_cannot_publish_another_voice() {
    use blue_data::project::{InstrumentEdit, ProjectEdit};
    let xml = SCORE.replace(
        "</arrangement>",
        r#"
        <instrumentAssignment arrangementId="2" isEnabled="false">
          <instrument type="blue.orchestra.GenericInstrument" enabled="true">
            <name>Disabled</name><instrumentText>outs 0, 0</instrumentText>
          </instrument>
        </instrumentAssignment></arrangement>"#,
    );
    for (index, title) in [(1, None), (0, Some("Combined".to_string())), (0, None)] {
        let mut doc = load(&xml, "owner");
        let voice = doc.instrument_targets().remove(index);
        let text = if index == 0 && title.is_none() {
            voice.text.unwrap()
        } else {
            "outs 1, 1".into()
        };
        let patch = doc.patch(
            None,
            ProjectEdit {
                title,
                instrument: Some(InstrumentEdit {
                    target: voice.id,
                    text,
                    comment: Some("Comment".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        let change = doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
        assert_eq!(change.inverse.live_edit(), None);
        let redo = doc.replay(&change.inverse).unwrap();
        assert_eq!(redo.inverse.live_edit(), None);
        assert_eq!(doc.replay(&redo.inverse).unwrap().inverse.live_edit(), None);
    }
}

fn direct_builder() -> String {
    PARAMETER_MIXER
        .replace("<enabled>true</enabled>", "<enabled>false</enabled>")
        .replace("blueMixerOut aTone, aTone", "outs aTone, aTone")
}

pub(super) fn edit_builder_body(
    document: &mut ProjectDocument,
    edit: impl FnOnce(&mut blue_data::project::InstrumentEdit),
) -> ProjectChange {
    use blue_data::project::{InstrumentEdit, ProjectEdit};
    let voice = document.instrument_targets().remove(0);
    let mut instrument = InstrumentEdit {
        target: voice.id,
        text: voice.text.unwrap(),
        always_on: voice.always_on,
        global_orc: voice.global_orc,
        global_sco: voice.global_sco,
        ..Default::default()
    };
    edit(&mut instrument);
    document
        .submit(ProjectOperation::Text(document.patch(
            None,
            ProjectEdit {
                instrument: Some(instrument),
                ..Default::default()
            },
        )))
        .unwrap()
        .unwrap()
}

#[test]
fn live_assignment_rejects_a_recreated_voice_even_at_the_same_key_and_revision() {
    use blue_data::project::ArrangementEdit;

    // Recreate the exact original voice, including the default display name.
    // Seed its ordinary Orchestra channel too. Replacing an instrument
    // otherwise repairs the absent channel and changes the saved XML.
    let xml = SCORE.replace("<name>Sine</name>", "<name>untitled</name>").replace(
        "</arrangement>",
        r#"</arrangement><mixer><enabled>false</enabled><channelList listName="Orchestra" list="channels"><channel association="1"><name>untitled</name></channel></channelList></mixer>"#,
    );
    let mut document = load(&xml, "same-key");
    let saved = document.project().unwrap().save_xml();
    let original = document.prepare_live_orchestra().unwrap();
    let target = original.owner().to_opaque_id();
    let mut fork = document.clone();
    let replace = |doc: &mut ProjectDocument| {
        let patch = doc.arrangement_patch(ArrangementEdit::ReplaceWithGeneric {
            target: target.clone(),
        });
        let replacement = doc
            .submit(ProjectOperation::Arrangement(patch))
            .unwrap()
            .unwrap();
        assert!(!original.matches_assignment(doc, &target));
        let text = edit_builder_body(doc, |edit| edit.text = original.authored_body().to_owned());
        (replacement, text)
    };
    let (replacement, text) = replace(&mut document);
    let current = document.prepare_live_orchestra().unwrap();
    assert_eq!(current.owner(), original.owner());
    assert_eq!(current.startup_csd(), original.startup_csd());
    assert_eq!(document.project().unwrap().save_xml(), saved);
    assert!(!original.matches_assignment(&document, &target));
    assert!(original.note_move_score(&document).is_err());
    assert!(
        original
            .check_replacement(&current, original.score())
            .is_err()
    );

    replace(&mut fork);
    assert_eq!(document.revision(), fork.revision());
    assert!(!current.matches_assignment(&fork, &target));
    let moved = current.note_move_score(&document).unwrap();
    assert!(current.matches_note_move_body(&moved));
    let other = fork.prepare_live_orchestra().unwrap();
    assert!(!other.matches_note_move_body(&moved));
    assert!(current.check_replacement(&other, &moved).is_err());

    let redo_text = document.replay(&text.inverse).unwrap();
    let redo_replacement = document.replay(&replacement.inverse).unwrap();
    assert!(original.matches_assignment(&document, &target));
    assert!(!current.matches_assignment(&document, &target));
    document.replay(&redo_replacement.inverse).unwrap();
    document.replay(&redo_text.inverse).unwrap();
    assert!(current.matches_assignment(&document, &target));
    assert!(!original.matches_assignment(&document, &target));
}

#[test]
fn live_assignment_requires_the_selected_enabled_numeric_target_and_restores_conversions() {
    use blue_data::project::ArrangementEdit;

    let mut document = load(SCORE, "assignment");
    let plan = document.prepare_live_orchestra().unwrap();
    let target = plan.owner().to_opaque_id();
    assert!(plan.matches_assignment(&document, &target));
    assert!(!plan.matches_assignment(&document, "1"));
    assert!(!plan.matches_assignment(&load(SCORE, "assignment"), &target));
    let apply = |doc: &mut ProjectDocument, edit| {
        let patch = doc.arrangement_patch(edit);
        doc.submit(ProjectOperation::Arrangement(patch))
            .unwrap()
            .unwrap()
    };
    for edit in [
        ArrangementEdit::Renumber {
            target: target.clone(),
            id: "2".into(),
        },
        ArrangementEdit::SetEnabled {
            target: target.clone(),
            enabled: false,
        },
    ] {
        let change = apply(&mut document, edit);
        assert!(!plan.matches_assignment(&document, &target));
        document.replay(&change.inverse).unwrap();
        assert!(plan.matches_assignment(&document, &target));
    }
    let conversion = apply(
        &mut document,
        ArrangementEdit::ConvertGenericToBsb {
            target: target.clone(),
        },
    );
    let converted = document.prepare_live_orchestra().unwrap();
    assert!(!plan.matches_assignment(&document, &target));
    let removed = apply(
        &mut document,
        ArrangementEdit::Remove {
            target: target.clone(),
        },
    );
    assert!(!converted.matches_assignment(&document, &target));
    document.replay(&removed.inverse).unwrap();
    assert!(converted.matches_assignment(&document, &target));
    let redo = document.replay(&conversion.inverse).unwrap();
    assert!(plan.matches_assignment(&document, &target));
    document.replay(&redo.inverse).unwrap();
    assert!(converted.matches_assignment(&document, &target));
}

#[test]
fn live_builder_body_commit_and_history_keep_frozen_parameter_bindings() {
    use blue_data::project::{ArrangementEdit, BsbEdit, BsbProperty};
    let mut document = load(&direct_builder(), "live-builder");
    let saved = document.project().unwrap().save_xml();
    let startup = document.prepare_live_orchestra().unwrap();
    assert!(startup.startup_csd().contains("gk_blue_auto0 init 0.5"));
    assert!(startup.source().contains("aEnv * p5 * gk_blue_auto0, p4"));
    assert_eq!(document.project().unwrap().save_xml(), saved);

    let edit = edit_builder_body(&mut document, |instrument| {
        assert_eq!(instrument.always_on.as_deref(), Some(""));
        instrument.text = instrument.text.replace("p4\n", "p4 + 13\n");
    });
    assert_eq!(edit.inverse.live_edit(), Some(LiveEdit::Orchestra));
    let candidate = document.prepare_live_orchestra().unwrap();
    assert_eq!(startup.owner(), candidate.owner());
    assert_ne!(startup.source(), candidate.source());
    startup
        .check_replacement(&candidate, startup.score())
        .unwrap();
    assert_eq!(
        startup.note_move_score(&document).unwrap().startup.csd_text,
        startup.score().startup.csd_text
    );

    let mut with_changed_gain = document.clone();
    let assignment = with_changed_gain.instrument_targets().remove(0).id;
    let widget = with_changed_gain
        .bsb_interface(&assignment)
        .unwrap()
        .widgets
        .remove(0)
        .id;
    let value = with_changed_gain.arrangement_patch(ArrangementEdit::Bsb {
        target: assignment,
        edit: BsbEdit::SetValue {
            widget,
            value: 0.25,
        },
    });
    with_changed_gain
        .submit(ProjectOperation::Arrangement(value))
        .unwrap()
        .unwrap();
    let changed_gain = with_changed_gain.prepare_live_orchestra().unwrap();
    assert!(startup.matches_assignment(&with_changed_gain, &startup.owner().to_opaque_id()));
    assert_eq!(candidate.source(), changed_gain.source());
    assert!(
        changed_gain
            .startup_csd()
            .contains("gk_blue_auto0 init 0.25")
    );
    assert!(
        startup
            .check_replacement(&changed_gain, startup.score())
            .is_err()
    );

    let mut with_changed_bounds = document.clone();
    let assignment = with_changed_bounds.instrument_targets().remove(0).id;
    let widget = with_changed_bounds
        .bsb_interface(&assignment)
        .unwrap()
        .widgets
        .remove(0)
        .id;
    let bounds = with_changed_bounds.arrangement_patch(ArrangementEdit::Bsb {
        target: assignment,
        edit: BsbEdit::SetProperty {
            widget,
            property: BsbProperty::Range {
                minimum: -1.,
                maximum: 2.,
            },
        },
    });
    with_changed_bounds
        .submit(ProjectOperation::Arrangement(bounds))
        .unwrap()
        .unwrap();
    let changed_bounds = with_changed_bounds.prepare_live_orchestra().unwrap();
    assert_eq!(candidate.source(), changed_bounds.source());
    assert_eq!(candidate.startup_csd(), changed_bounds.startup_csd());
    assert!(
        startup
            .check_replacement(&changed_bounds, startup.score())
            .is_err()
    );

    let undo = document.replay(&edit.inverse).unwrap();
    assert_eq!(undo.inverse.live_edit(), Some(LiveEdit::Orchestra));
    assert_eq!(document.project().unwrap().save_xml(), saved);
    let undone = document.prepare_live_orchestra().unwrap();
    startup.check_replacement(&undone, startup.score()).unwrap();
    let redo = document.replay(&undo.inverse).unwrap();
    assert_eq!(redo.inverse.live_edit(), Some(LiveEdit::Orchestra));
    let redone = document.prepare_live_orchestra().unwrap();
    assert_eq!(redone.source(), candidate.source());
    startup.check_replacement(&redone, startup.score()).unwrap();

    let change = edit_builder_body(&mut document, |instrument| {
        instrument.text = instrument.text.replace("p4 + 13", "p4 + 27");
        instrument.always_on = Some("kKeepAlive init 1".into());
    });
    assert_ne!(change.inverse.live_edit(), Some(LiveEdit::Orchestra));
    assert!(document.prepare_live_orchestra().is_err());
}

#[test]
fn live_builder_rejects_a_literal_widget_change_and_a_same_owner_kind_change() {
    use blue_data::project::{ArrangementEdit, BsbEdit};
    let xml = direct_builder()
        .replace("<automationAllowed>true</automationAllowed>", "<automationAllowed>false</automationAllowed>")
        .replace(
            r#"<parameterList><parameter name="gain" uniqueId="voice-gain" min="0" max="1" value="0.5" bdresolution="-1"/></parameterList>"#,
            "",
        );
    let mut document = load(&xml, "literal-builder");
    let startup = document.prepare_live_orchestra().unwrap();
    assert!(startup.score().startup.parameters.is_empty());
    assert!(startup.source().contains("aEnv * p5 * 0.5, p4"));
    assert!(startup.matches_assignment_dependencies(&document));
    assert_eq!(startup.history_state(), document.history_state());
    let assignment = document.instrument_targets().remove(0).id;
    let widget = document
        .bsb_interface(&assignment)
        .unwrap()
        .widgets
        .remove(0)
        .id;
    let value = document.arrangement_patch(ArrangementEdit::Bsb {
        target: assignment,
        edit: BsbEdit::SetValue {
            widget,
            value: 0.25,
        },
    });
    document
        .submit(ProjectOperation::Arrangement(value))
        .unwrap()
        .unwrap();
    let changed = document.prepare_live_orchestra().unwrap();
    assert!(changed.source().contains("aEnv * p5 * 0.25, p4"));
    assert!(!startup.matches_assignment_dependencies(&document));
    assert_ne!(startup.history_state(), document.history_state());
    assert!(changed.score().startup.parameters.is_empty());
    assert!(
        startup
            .check_replacement(&changed, startup.score())
            .is_err()
    );

    let mut document = load(SCORE, "same-owner-kind");
    let generic = document.prepare_live_orchestra().unwrap();
    let conversion = document.arrangement_patch(ArrangementEdit::ConvertGenericToBsb {
        target: generic.owner().to_opaque_id(),
    });
    document
        .submit(ProjectOperation::Arrangement(conversion))
        .unwrap()
        .unwrap();
    let builder = document.prepare_live_orchestra().unwrap();
    assert_eq!(builder.owner(), generic.owner());
    assert_eq!(builder.source(), generic.source());
    assert!(
        generic
            .check_replacement(&builder, generic.score())
            .is_err()
    );
}

#[test]
fn note_moves_keep_the_running_startup_across_live_owned_values_only() {
    let mut document = load(PARAMETER_MIXER, "live-values");
    let applied = document.prepare_scheduled_score().unwrap();
    let state = document.mixer_snapshot();
    let source = state.channels[0].id.clone();
    let master = state.channels.last().unwrap().id.clone();
    let mixer = |document: &mut ProjectDocument, edit| {
        let patch = document.mixer_patch(edit);
        document
            .submit(ProjectOperation::Mixer(patch))
            .unwrap()
            .unwrap();
    };
    mixer(
        &mut document,
        MixerEdit::SetChannelLevel {
            target: source.clone(),
            level: -9.,
        },
    );
    mixer(
        &mut document,
        MixerEdit::SetPanValue {
            target: source,
            control: blue_data::project::MixerPanControl::Position,
            value: 0.75,
        },
    );
    mixer(
        &mut document,
        MixerEdit::SetChannelGates {
            target: master,
            muted: Some(true),
            solo: None,
        },
    );
    let xml = document.project().unwrap().save_xml();
    assert!(xml.contains("<value>0.5</value>"));
    move_note(&mut document, 1, 11.);
    let candidate = document.prepare_scheduled_score().unwrap();
    assert!(candidate.note_move_from(&applied).is_err());
    let accepted = candidate.clone().retaining_startup(&applied).unwrap();
    assert_eq!(
        accepted.note_move_from(&applied).unwrap().new_start_beat,
        11.
    );
    assert_eq!(accepted.startup.csd_text, applied.startup.csd_text);
    assert_eq!(
        accepted.startup_dependency_signature,
        applied.startup_dependency_signature
    );
    assert_eq!(accepted.startup.parameters[1].value, -3.);
    assert_eq!(accepted.revision, candidate.revision);

    // A knob drag rarely lands on a value that text reproduces exactly.
    let third = (1. / 3.).to_string();
    let dragged = PARAMETER_MIXER
        .replace("<value>0.5</value>", &format!("<value>{third}</value>"))
        .replace(
            r#"max="1" value="0.5""#,
            &format!(r#"max="1" value="{third}""#),
        );
    let dragged = load(&dragged, "live-values");
    assert!(dragged.prepare_scheduled_score().is_err());
    let retained = dragged
        .prepare_scheduled_note_move(&applied, false)
        .unwrap();
    assert_eq!(retained.startup.csd_text, applied.startup.csd_text);

    // A disabled curve is authored material that the startup never reads.
    let curve = PARAMETER_MIXER.replacen(
        r#"uniqueId="voice-gain" min="0" max="1" value="0.5" bdresolution="-1"/>"#,
        r#"uniqueId="voice-gain" min="0" max="1" value="0.5" bdresolution="-1" automationEnabled="false"><line version="2" min="0" max="1" bdresolution="-1" rightBound="false"><linePoint x="0" y="0.5"/><linePoint x="4" y="1"/></line></parameter>"#,
        1,
    );
    assert_ne!(curve, PARAMETER_MIXER);
    let drawn = load(&curve, "live-values");
    assert!(drawn.prepare_scheduled_note_move(&applied, false).is_ok());
    let enabled = curve.replace(
        r#"automationEnabled="false""#,
        r#"automationEnabled="true""#,
    );
    let enabled = load(&enabled, "live-values");
    assert!(
        enabled
            .prepare_scheduled_note_move(&applied, false)
            .is_err()
    );

    // The instrument knob is live owned too.
    let knob = load(
        &PARAMETER_MIXER
            .replace("<value>0.5</value>", "<value>0.25</value>")
            .replace(r#"max="1" value="0.5""#, r#"max="1" value="0.25""#),
        "live-values",
    )
    .prepare_scheduled_score()
    .unwrap();
    assert_eq!(knob.startup.parameters[0].value, 0.25);
    assert!(knob.clone().retaining_startup(&applied).is_ok());

    for (from, to) in [
        // Binding identity, range and resolution.
        (r#"uniqueId="source-level""#, r#"uniqueId="other-level""#),
        (
            r#"uniqueId="voice-gain" min="0" max="1""#,
            r#"uniqueId="voice-gain" min="0" max="0.75""#,
        ),
        (
            r#"value="-3" bdresolution="-1""#,
            r#"value="-3" bdresolution="0.5""#,
        ),
        // Pan law, boost and mode.
        (r#"panLawDb="-3""#, r#"panLawDb="-6""#),
        (
            r#"panOffCenterBoost="false""#,
            r#"panOffCenterBoost="true""#,
        ),
        (
            "<pan>0.25</pan>",
            "<pan>0.25</pan><stereoPanMode>stereoPan</stereoPanMode>",
        ),
        // Instrument body, routing and output.
        ("aEnv * p5 * &lt;gain&gt;", "aEnv * p4 * 0 + &lt;gain&gt;"),
        ("<ksmps>64</ksmps>", "<ksmps>32</ksmps>"),
    ] {
        let xml = PARAMETER_MIXER.replacen(from, to, 1);
        assert_ne!(xml, PARAMETER_MIXER, "{from}");
        let Ok(changed) = load(&xml, "live-values").prepare_scheduled_score() else {
            panic!("{to} must stay schedulable to prove the refusal");
        };
        assert!(changed.retaining_startup(&applied).is_err(), "{to}");
    }
}

#[test]
fn writable_builder_preserves_the_running_seed_through_drag_apply_and_note_move() {
    use blue_data::project::{ArrangementEdit, BsbEdit};
    let mut doc = load(&direct_builder(), "knob");
    let engine = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_writable_live_orchestra(&engine, true).unwrap();
    let frozen = doc.prepare_live_orchestra_with(true).unwrap();
    assert!(startup.has_live_writer());
    assert!(startup.matches_live_writer(&engine.clone()));
    assert!(!frozen.has_live_writer());
    assert_eq!(startup.startup_csd(), frozen.startup_csd());
    assert!(startup.check_replacement(&frozen, startup.score()).is_err());
    assert!(frozen.check_replacement(&startup, frozen.score()).is_err());
    assert!(startup.prepare_replacement(&doc, false).is_err());
    assert!(!startup.matches_live_writer(&doc.to_realtime_engine_plan().unwrap()));

    let target = startup.owner().to_opaque_id();
    let patch = doc.arrangement_patch(ArrangementEdit::Bsb {
        target,
        edit: BsbEdit::SetValue {
            widget: "voice-knob".into(),
            value: 1. / 3.,
        },
    });
    let knob = doc
        .submit(ProjectOperation::Arrangement(patch))
        .unwrap()
        .unwrap();
    assert!(doc.prepare_live_orchestra_with(true).is_err());
    assert!(startup.matches_assignment_dependencies(&doc));
    let changed_gain = startup.prepare_replacement(&doc, true).unwrap();
    assert_eq!(changed_gain.source(), startup.source());
    assert_eq!(changed_gain.startup_csd(), startup.startup_csd());
    assert!(!changed_gain.matches_live_writer(&engine));
    assert_eq!(
        changed_gain.score().startup_dependency_signature,
        startup.score().startup_dependency_signature
    );
    let body = edit_builder_body(&mut doc, |voice| {
        voice.text = voice.text.replace("p4\n", "p4 + 55\n");
    });
    let moved = move_note(&mut doc, 1, 11.);
    let saved = doc.project().unwrap().save_xml();
    let next = startup.prepare_replacement(&doc, true).unwrap();
    let notes = startup.note_move_score(&doc).unwrap();
    assert_eq!(
        notes
            .note_move_from(startup.score())
            .unwrap()
            .new_start_beat,
        11.
    );
    assert_eq!(notes.startup.csd_text, startup.score().startup.csd_text);
    assert_eq!(
        notes.startup_dependency_signature,
        startup.score().startup_dependency_signature
    );
    assert!(next.matches_note_move_body(&notes));
    assert!(next.source().contains("gk_blue_auto0, p4 + 55"));
    assert!(startup.check_replacement(&next, startup.score()).is_err());
    startup.check_replacement(&next, &notes).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    assert_eq!(next.history_state(), doc.history_state());

    doc.replay(&moved.inverse).unwrap();
    doc.replay(&body.inverse).unwrap();
    let redo = doc.replay(&knob.inverse).unwrap();
    assert_eq!(
        doc.prepare_live_orchestra_with(true).unwrap().startup_csd(),
        startup.startup_csd()
    );
    doc.replay(&redo.inverse).unwrap();
    assert!(doc.prepare_live_orchestra_with(true).is_err());
    assert_eq!(
        startup.prepare_replacement(&doc, true).unwrap().source(),
        startup.source()
    );
}

#[test]
fn writable_builder_refuses_foreign_or_changed_control_authority() {
    use blue_data::project::{ArrangementEdit, BsbEdit, BsbProperty};
    let mut doc = load(&direct_builder(), "bound");
    let engine = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_writable_live_orchestra(&engine, false).unwrap();
    let parked = doc.prepare_live_input_plan().unwrap().1;
    assert!(doc.prepare_writable_live_orchestra(&parked, false).is_err());
    for tamper in 0..6 {
        let mut other = engine.clone();
        let control = &mut other.controls[0];
        match tamper {
            0 => control.channel.push('1'),
            1 => control.owner.push('1'),
            2 => control.parameter_id.push('1'),
            3 => control.value = 0.25,
            4 => control.resolution = "0.1".into(),
            _ => control.manual_locked = true,
        }
        assert!(!startup.matches_live_writer(&other));
        assert!(doc.prepare_writable_live_orchestra(&other, false).is_err());
    }
    for xml in [
        SCORE.to_string(),
        PARAMETER_MIXER.to_string(),
        direct_builder().replace("p5 * &lt;gain&gt;", "p5 * 0.5"),
        direct_builder().replace("p5 * &lt;gain&gt;", "p5 * gk_blue_auto0"),
    ] {
        let unsupported = load(&xml, "other");
        let plan = unsupported.to_realtime_engine_plan().unwrap();
        assert!(
            unsupported
                .prepare_writable_live_orchestra(&plan, false)
                .is_err()
        );
    }
    let patch = doc.arrangement_patch(ArrangementEdit::Bsb {
        target: startup.owner().to_opaque_id(),
        edit: BsbEdit::SetProperty {
            widget: "voice-knob".into(),
            property: BsbProperty::Range {
                minimum: -1.,
                maximum: 2.,
            },
        },
    });
    doc.submit(ProjectOperation::Arrangement(patch))
        .unwrap()
        .unwrap();
    assert!(!startup.matches_assignment_dependencies(&doc));
    assert!(startup.prepare_replacement(&doc, false).is_err());
    assert!(startup.note_move_score(&doc).is_err());
}

#[test]
fn replacing_an_assignment_cannot_reuse_its_sounding_knob_until_undo() {
    use blue_data::project::{ArrangementEdit, BsbEdit, BsbWidgetType};
    let mut doc = load(SCORE, "reused-knob");
    let target = doc.instrument_targets()[0].id.clone();
    let apply = |doc: &mut ProjectDocument, edit| {
        let patch = doc.arrangement_patch(edit);
        doc.submit(ProjectOperation::Arrangement(patch))
            .unwrap()
            .unwrap()
    };
    let add_knob = |doc: &mut ProjectDocument| {
        let knob = apply(
            doc,
            ArrangementEdit::Bsb {
                target: target.clone(),
                edit: BsbEdit::AddWidget {
                    parent: None,
                    widget: "voice-knob".into(),
                    kind: BsbWidgetType::Knob,
                    x: 0,
                    y: 0,
                },
            },
        );
        let text = edit_builder_body(doc, |voice| {
            voice.text = "aTone poscil p5 * <bsbObj1>, p4\nouts aTone, aTone".into();
        });
        [text, knob]
    };
    let install = |doc: &mut ProjectDocument| {
        let converted = apply(
            doc,
            ArrangementEdit::ConvertGenericToBsb {
                target: target.clone(),
            },
        );
        let [text, knob] = add_knob(doc);
        [text, knob, converted]
    };
    install(&mut doc);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_writable_live_orchestra(&plan, false).unwrap();
    let knob = &plan.controls[0];
    let check = |doc: &ProjectDocument, reaches: bool| {
        assert_eq!(startup.matches_assignment_dependencies(doc), reaches);
        assert_eq!(
            plan.manual_preview(doc, &target, &knob.parameter_id, 0.25)
                .is_ok(),
            reaches
        );
        assert_eq!(
            plan.running_state(doc)
                .unwrap()
                .manual_preview(&target, &knob.parameter_id, 0.25)
                .is_ok(),
            reaches
        );
    };
    check(&doc, true);

    // Replace just the knob on the same assignment. Removing the code reference
    // first lets the designer recreate identical XML, even the generated IDs.
    let mut branch = doc.clone();
    let saved = branch.project().unwrap().save_xml();
    let detached = edit_builder_body(&mut branch, |voice| {
        voice.text = "aTone poscil p5, p4\nouts aTone, aTone".into();
    });
    let removed = apply(
        &mut branch,
        ArrangementEdit::Bsb {
            target: target.clone(),
            edit: BsbEdit::RemoveWidgets {
                widgets: vec!["voice-knob".into()],
            },
        },
    );
    let [restored, added] = add_knob(&mut branch);
    assert_eq!(branch.project().unwrap().save_xml(), saved);
    let fresh = branch.to_realtime_engine_plan().unwrap();
    assert_eq!(fresh.controls, plan.controls);
    assert!(
        branch
            .prepare_writable_live_orchestra(&fresh, false)
            .is_ok()
    );
    check(&branch, false);
    assert!(startup.prepare_replacement(&branch, false).is_err());
    assert!(startup.note_move_score(&branch).is_err());
    let redo: Vec<_> = [restored, added, removed, detached]
        .into_iter()
        .map(|edit| branch.replay(&edit.inverse).unwrap())
        .collect();
    check(&branch, true);
    for change in redo.into_iter().rev() {
        branch.replay(&change.inverse).unwrap();
    }
    check(&branch, false);
    check(&doc, true);
    let replaced = apply(
        &mut doc,
        ArrangementEdit::ReplaceWithGeneric {
            target: target.clone(),
        },
    );
    let edits = install(&mut doc);
    assert_eq!(
        plan.controls,
        doc.to_realtime_engine_plan().unwrap().controls
    );
    check(&doc, false);
    let redo: Vec<_> = edits
        .into_iter()
        .chain([replaced])
        .map(|edit| doc.replay(&edit.inverse).unwrap())
        .collect();
    check(&doc, true);
    for change in redo.into_iter().rev() {
        doc.replay(&change.inverse).unwrap();
    }
    check(&doc, false);
}

#[test]
fn writable_builder_preserves_the_knob_in_the_source_of_later_note_moves() {
    use blue_data::project::{ArrangementEdit, BsbEdit};
    let mut doc = load(&direct_builder(), "later-moves");
    let engine = doc.to_realtime_engine_plan().unwrap();
    let startup = doc.prepare_writable_live_orchestra(&engine, false).unwrap();
    let gain = doc.arrangement_patch(ArrangementEdit::Bsb {
        target: startup.owner().to_opaque_id(),
        edit: BsbEdit::SetValue {
            widget: "voice-knob".into(),
            value: 0.25,
        },
    });
    doc.submit(ProjectOperation::Arrangement(gain))
        .unwrap()
        .unwrap();
    move_note(&mut doc, 1, 11.);
    let first = startup.note_move_score(&doc).unwrap();
    assert_eq!(
        first
            .note_move_from(startup.score())
            .unwrap()
            .new_start_beat,
        11.
    );
    edit_builder_body(&mut doc, |voice| {
        voice.always_on = Some("kLater init 1".into())
    });
    move_note(&mut doc, 1, 13.);
    assert!(startup.note_move_score(&doc).is_err());
    let projected = first.with_note_moves(&doc).unwrap();
    let second = startup.note_move_score(&projected).unwrap();
    assert_eq!(second.note_move_from(&first).unwrap().new_start_beat, 13.);
    assert_eq!(
        second.startup_dependency_signature,
        startup.score().startup_dependency_signature
    );
}

#[path = "scheduled_score/mixer_voice.rs"]
mod mixer_voice;
