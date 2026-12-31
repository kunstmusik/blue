use blue_data::project::{
    EditError, HostReply, HostRequest, ProjectChange, ProjectDocument, ProjectOperation,
    SelectionEdit, SelectionTransform,
};

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

const SINE: &str = include_str!("../../../fixtures/sine.blue");

fn fixture() -> String {
    let (header, _) = SINE.split_once("<score>").unwrap();
    format!(
        r#"{header}
    <soundObjectLibrary>
      <soundObject type="GenericScore" objRefId="shared">
        <name>Shared source</name>
        <subjectiveDuration>3</subjectiveDuration>
        <score>i1 0 1 440 0.1</score>
      </soundObject>
    </soundObjectLibrary>
    <score><soundObject type="PolyObject"><soundLayer name="Mixed">
      <soundObject type="GenericScore">
        <name>Phrase</name>
        <startTime type="FRAME"><frameNumber>44100</frameNumber></startTime>
        <subjectiveDuration type="SECONDS"><totalSeconds>2</totalSeconds></subjectiveDuration>
        <timeBehavior>2</timeBehavior>
        <score>f1 0 1024 10 1&#10;/* excluded&#10;i1 90 1 440 0.1&#10;*/&#10;i1 0 1 440 0.1&#10;i1 2.5 -1.5&#10;660 0.1</score>
      </soundObject>
      <soundObject type="Comment">
        <name>Caption</name><startTime>3</startTime><subjectiveDuration>1</subjectiveDuration>
        <commentText>Retain text</commentText>
      </soundObject>
      <soundObject type="PolyObject">
        <name>Composite</name><startTime>5</startTime><subjectiveDuration>2</subjectiveDuration>
        <timeBehavior>2</timeBehavior>
        <soundLayer name="Solo" solo="true">
          <soundObject type="GenericScore"><name>First</name><score>i1 0 1 440 0.1</score>
            <timeBehavior>2</timeBehavior>
          </soundObject>
        </soundLayer>
        <soundLayer name="Unsoloed">
          <soundObject type="GenericScore"><name>Longest</name><startTime>4</startTime>
            <timeBehavior>2</timeBehavior><score>i1 0 1 440 0.1</score>
          </soundObject>
        </soundLayer>
        <soundLayer name="Muted" muted="true">
          <soundObject type="GenericScore"><name>Muted</name><startTime>12</startTime>
            <timeBehavior>2</timeBehavior><score>i1 0 1 440 0.1</score>
          </soundObject>
        </soundLayer>
      </soundObject>
      <soundObject type="Instance">
        <name>Placement</name><startTime>10</startTime>
        <subjectiveDuration type="FRAME"><frameCount>88200</frameCount></subjectiveDuration>
        <soundObjectReference soundObjectLibraryID="shared"/>
      </soundObject>
    </soundLayer></soundObject></score>
    <renderStartTime>40</renderStartTime>
    <renderEndTime>41</renderEndTime>
    </blueData>"#,
    )
}

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "objective-duration.blue", "mixed");
    assert!(report.ok, "{report:?}");
    document
}

fn xml(doc: &ProjectDocument) -> String {
    doc.project().unwrap().save_xml()
}

fn edit(doc: &mut ProjectDocument, op: SelectionEdit) -> Result<Option<ProjectChange>, EditError> {
    let patch = doc.selection_patch(op);
    doc.submit(ProjectOperation::Selection(patch))
}

fn targets(doc: &ProjectDocument) -> Vec<String> {
    doc.keyed_score_timeline()[0].layers[0]
        .objects
        .iter()
        .map(|object| {
            object
                .target
                .clone()
                .unwrap_or_else(|| object.key.to_opaque_id())
        })
        .collect()
}

#[test]
fn mixed_family_transforms_preserve_keys_units_and_descendants() {
    use SelectionTransform::*;

    let mut doc = load(&fixture());
    let targets = targets(&doc)[..3].to_vec();
    let original = doc.keyed_score_timeline();
    let original_row = &original[0].layers[0].objects;
    let before = xml(&doc);
    let state = doc.history_state();
    for (transform, expected) in [
        (AlignLeft, [1., 1., 1.]),
        (AlignCenter, [3., 3.5, 3.]),
        (AlignRight, [5., 6., 5.]),
        (FollowTheLeader, [1., 3., 4.]),
        (Reverse, [5., 3., 1.]),
        (Shift { beats: 1. }, [2., 4., 6.]),
    ] {
        let op = SelectionEdit::Transform {
            targets: targets.clone(),
            transform,
        };
        let stale = doc.selection_patch(op.clone());
        let change = edit(&mut doc, op).unwrap().unwrap();
        let after = doc.keyed_score_timeline();
        let row = &after[0].layers[0].objects;
        assert_eq!(
            [row[0].start_beat, row[1].start_beat, row[2].start_beat],
            expected
        );
        for (first, changed) in original_row.iter().zip(row) {
            assert_eq!(first.key, changed.key);
            assert_eq!(first.duration_beats, changed.duration_beats);
            assert_eq!(first.layers, changed.layers);
        }
        assert!(xml(&doc).contains(r#"<startTime type="FRAME">"#));
        assert!(doc.submit(ProjectOperation::Selection(stale)).is_err());
        let redo = doc.replay(&change.inverse).unwrap();
        assert_eq!(doc.history_state(), state);
        assert_eq!(xml(&doc), before);
        let undo = doc.replay(&redo.inverse).unwrap();
        assert_eq!(doc.keyed_score_timeline(), after);
        doc.replay(&undo.inverse).unwrap();
    }
}

#[test]
fn objective_duration_uses_raw_note_ends_generated_poly_and_direct_instance_definition() {
    let mut doc = load(&fixture());
    let targets = targets(&doc);
    let op = SelectionEdit::SetSubjectiveDurationToObjective {
        targets: targets.clone(),
    };
    let original = doc.keyed_score_timeline();
    let before = xml(&doc);
    let definition = doc.project_sound_object_xml("shared").unwrap();
    let stale = doc.selection_patch(op.clone());
    let change = edit(&mut doc, op.clone()).unwrap().unwrap();
    assert!(matches!(&change.kind,
        blue_data::project::ChangeKind::Selection(blue_data::project::SelectionChange::Moved { targets: selected }) if selected == &targets
    ));
    let timeline = doc.keyed_score_timeline();
    let row = &timeline[0].layers[0].objects;
    assert_eq!(
        row.iter()
            .map(|object| object.duration_beats)
            .collect::<Vec<_>>(),
        [4., 1., 5., 3.]
    );
    for (new, previous) in row.iter().zip(&original[0].layers[0].objects) {
        assert_eq!(new.key, previous.key);
        assert_eq!(new.start_beat, previous.start_beat);
        assert_eq!(new.layers, previous.layers);
    }
    let after = xml(&doc);
    assert!(after.contains("<totalSeconds>4</totalSeconds>"));
    assert!(after.contains("<frameCount>132300</frameCount>"));
    assert_eq!(doc.project_sound_object_xml("shared").unwrap(), definition);
    assert_eq!(xml(&load(&after)), after);
    assert!(doc.submit(ProjectOperation::Selection(stale)).is_err());

    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(xml(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&doc), after);
    let revision = doc.revision();
    assert!(edit(&mut doc, op).unwrap().is_none());
    assert_eq!(doc.revision(), revision);
}

#[test]
fn unavailable_poly_or_empty_phrase_leaves_other_selected_durations_untouched() {
    for (other, expected) in [
        (
            r#"<soundObject type="PolyObject">
               <name>Needs host</name><startTime>2</startTime>
               <soundLayer><soundObject type="JavaScriptObject">
               <javaScriptCode>score = "i1 0 3";</javaScriptCode>
               </soundObject></soundLayer>
               </soundObject>"#,
            EditError::ObjectiveDurationUnavailable,
        ),
        (
            r#"<soundObject type="GenericScore">
               <name>No notes</name><startTime>2</startTime><score>; comment only</score>
               </soundObject>"#,
            EditError::InvalidPlacementBounds,
        ),
    ] {
        let source = fixture().replacen(
            "<soundLayer name=\"Mixed\">",
            &format!(
                r#"<soundLayer name="Mixed"><soundObject type="GenericScore">
                <name>Valid first</name><subjectiveDuration>4</subjectiveDuration>
                <score>i1 0 2 440 0.1</score>
            </soundObject>{other}"#,
            ),
            1,
        );
        let mut doc = load(&source);
        let targets = targets(&doc)[..2].to_vec();
        let before = xml(&doc);
        let revision = doc.revision();
        assert_eq!(
            edit(
                &mut doc,
                SelectionEdit::SetSubjectiveDurationToObjective { targets }
            )
            .unwrap_err(),
            expected,
        );
        assert_eq!(xml(&doc), before);
        assert_eq!(doc.revision(), revision);
    }
}

#[test]
fn grouping_mixed_families_rekeys_children_but_preserves_shared_references() {
    let mut doc = load(&fixture());
    let original = doc.keyed_score_timeline();
    let before = xml(&doc);
    let op = SelectionEdit::ConvertToPolyObject {
        targets: targets(&doc),
        layer: original[0].layers[0].key.to_opaque_id(),
    };
    let change = edit(&mut doc, op).unwrap().unwrap();
    let current = doc.keyed_score_timeline();
    let [group] = current[0].layers[0].objects.as_slice() else {
        panic!("one grouped replacement");
    };
    let children = &group.layers[0].objects;
    let first = &original[0].layers[0].objects;
    assert_eq!(group.start_beat, 1.);
    assert_eq!(children.len(), first.len());
    for (child, source) in children.iter().zip(first) {
        assert_eq!(child.name, source.name);
        assert_ne!(child.key, source.key);
        assert_eq!(child.start_beat, source.start_beat - 1.);
        assert_eq!(child.duration_beats, source.duration_beats);
    }
    let after = xml(&doc);
    assert_eq!(doc.project_sound_objects()[0].linked_instance_count, 1);
    assert_eq!(xml(&load(&after)), after);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), original);
    assert_eq!(xml(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), current);
    assert_eq!(xml(&doc), after);
}

fn scripted_fixture() -> String {
    fixture()
        .replace(
            r#"<soundLayer name="Unsoloed">"#,
            r#"<soundLayer name="Unsoloed">
                <soundObject type="JavaScriptObject" onLoadProcessable="true">
                    <startTime>3</startTime><subjectiveDuration>8</subjectiveDuration>
                    <timeBehavior>2</timeBehavior><javaScriptCode>selected</javaScriptCode>
                </soundObject>"#,
        )
        .replace(
            r#"<soundLayer name="Muted" muted="true">"#,
            r#"<soundLayer name="Muted" muted="true">
                <soundObject type="JavaScriptObject" onLoadProcessable="true">
                    <javaScriptCode>unreachable</javaScriptCode>
                </soundObject>"#,
        )
}

fn measured_reply(request: HostRequest) -> HostReply {
    let HostRequest::Script {
        language,
        phase,
        code,
        ..
    } = request
    else {
        panic!("unexpected host service")
    };
    assert_eq!(language, "javascript");
    assert_eq!(code, "selected");
    let text = match phase.as_str() {
        "onLoad" => "",
        "score" => "i1 1 -3",
        _ => panic!("unexpected phase"),
    };
    HostReply::Text { text: text.into() }
}

#[test]
fn authorized_measurement_replays_exact_coordinates_without_the_host() {
    let mut doc = load(&scripted_fixture());
    let keys = targets(&doc);
    let before = xml(&doc);
    let initial = doc.history_state();
    let mut calls = 0;
    let operation = doc
        .prepare_objective_durations_with_host(
            &keys,
            &mut |request| {
                calls += 1;
                Ok(measured_reply(request))
            },
            Arc::default(),
        )
        .unwrap()
        .unwrap();
    assert_eq!(calls, 2);
    assert_eq!(xml(&doc), before);
    assert_eq!(doc.history_state(), initial);

    let mut other = load(&scripted_fixture());
    assert_eq!(
        other.submit(operation.clone()).unwrap_err(),
        EditError::WrongDocument
    );
    let change = doc.submit(operation.clone()).unwrap().unwrap();
    let after = xml(&doc);
    assert_eq!(xml(&load(&after)), after);
    let timeline = doc.keyed_score_timeline();
    let row = &timeline[0].layers[0].objects;
    // Absolute end 5 + 3 + 1 + 3, minus the selected parent's start at beat 5.
    assert_eq!(row[2].duration_beats, 7.);
    assert_eq!(row[0].duration_beats, 4.);
    assert_eq!(row[3].duration_beats, 3.);
    assert_eq!(targets(&doc), keys);
    assert!(
        doc.prepare_objective_durations_with_host(
            &keys,
            &mut |request| Ok(measured_reply(request)),
            Arc::default()
        )
        .unwrap()
        .is_none()
    );
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), initial);
    assert_eq!(xml(&doc), before);
    assert!(doc.submit(operation).is_err());
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&doc), after);
    assert_eq!(targets(&doc), keys);
}

#[test]
fn measured_durations_reject_a_divergent_clone_at_the_same_revision() {
    let mut first = load(&scripted_fixture());
    let mut second = first.clone();
    let keys = targets(&first);
    for (doc, beats) in [(&mut first, 1.), (&mut second, 2.)] {
        edit(
            doc,
            SelectionEdit::Transform {
                targets: vec![keys[2].clone()],
                transform: SelectionTransform::Shift { beats },
            },
        )
        .unwrap()
        .unwrap();
    }
    assert_eq!(first.revision(), second.revision());
    assert_ne!(first.history_state(), second.history_state());
    let prepared = first
        .prepare_objective_durations_with_host(
            &keys,
            &mut |request| Ok(measured_reply(request)),
            Arc::default(),
        )
        .unwrap()
        .unwrap();
    let before = xml(&second);
    assert_eq!(
        second.submit(prepared.clone()).unwrap_err(),
        EditError::HistoryStateMismatch
    );
    assert_eq!(xml(&second), before);
    assert!(first.submit(prepared).unwrap().is_some());
}

#[test]
fn refusal_and_cancellation_after_a_successful_request_leave_history_intact() {
    let source = scripted_fixture()
        .replace(
            r#"onLoadProcessable="true""#,
            r#"onLoadProcessable="false""#,
        )
        .replace(
            r#"<soundLayer name="Solo" solo="true">"#,
            r#"<soundLayer name="Solo" solo="true">
                <soundObject type="JavaScriptObject">
                    <javaScriptCode>first</javaScriptCode>
                </soundObject>"#,
        );
    let doc = load(&source);
    let keys = targets(&doc);
    let before = xml(&doc);
    let state = doc.history_state();
    for cancel in [false, true] {
        let cancelled = Arc::new(AtomicBool::new(false));
        let mut calls = 0;
        let result = doc.prepare_objective_durations_with_host(
            &keys,
            &mut |_| {
                calls += 1;
                if calls == 2 {
                    if !cancel {
                        return Err("grant denied".into());
                    }
                    cancelled.store(true, Ordering::Release);
                }
                Ok(HostReply::Text {
                    text: "i1 0 6".into(),
                })
            },
            cancelled.clone(),
        );
        assert_eq!(calls, 2);
        assert_eq!(result.unwrap_err(), EditError::ObjectiveDurationUnavailable);
        assert_eq!(xml(&doc), before);
        assert_eq!(doc.history_state(), state);
    }
    let mut duplicate = keys.clone();
    duplicate.push(keys[2].clone());
    assert_eq!(
        doc.prepare_objective_durations_with_host(&duplicate, &mut |_| panic!(), Arc::default())
            .unwrap_err(),
        EditError::DuplicateScoreTarget
    );
}

#[test]
fn empty_generated_group_and_external_commands_fail_closed() {
    for (object, expected) in [
        (
            r#"<soundObject type="JavaScriptObject"><javaScriptCode>silent</javaScriptCode></soundObject>"#,
            EditError::InvalidPlacementBounds,
        ),
        (
            r#"<soundObject type="External"><text>source</text><commandLine>tool</commandLine></soundObject>"#,
            EditError::ObjectiveDurationUnavailable,
        ),
    ] {
        let source = fixture().replace(
            r#"<soundLayer name="Mixed">"#,
            &format!(
                r#"<soundLayer name="Mixed">
                    <soundObject type="PolyObject"><soundLayer>{object}</soundLayer></soundObject>"#
            ),
        );
        let doc = load(&source);
        let keys = targets(&doc);
        let result = doc.prepare_objective_durations_with_host(
            &[keys[1].clone(), keys[0].clone()],
            &mut |request| {
                assert!(matches!(request, HostRequest::Script { code, .. } if code == "silent"));
                Ok(HostReply::Text {
                    text: String::new(),
                })
            },
            Arc::default(),
        );
        assert_eq!(result.unwrap_err(), expected);
        assert_eq!(doc.revision(), 0);
    }
}

// Electron's score-object-test.test.ts measures the six-beat result of one
// nested processor at beat ten. Also exercise the Track command, where an
// unrelated clip must not be opened to measure a selected SoundObject.
#[test]
fn measured_child_processor_uses_local_bounds_on_score_and_track() {
    let group = r#"<soundObject type="blue.soundObject.PolyObject">
        <name>Measured</name><startTime>10</startTime>
        <subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior>
        <soundLayer><soundObject type="blue.soundObject.GenericScore">
          <timeBehavior>2</timeBehavior><score>i1 0 2 440</score>
          <noteProcessorChain>
            <noteProcessor type="blue.noteProcessor.PythonProcessor"><code>extend</code></noteProcessor>
          </noteProcessorChain>
        </soundObject></soundLayer></soundObject>"#;
    let track = include_str!("../../../fixtures/mixer-track-audio-interleaved.blue");
    for source in [
        fixture().replace(
            r#"<soundLayer name="Mixed">"#,
            &format!(r#"<soundLayer name="Mixed">{group}"#),
        ),
        track.replacen("</track>", &format!("{group}</track>"), 1),
    ] {
        let mut doc = load(&source);
        let before = doc.keyed_score_timeline();
        let object = before[0].layers[0]
            .objects
            .iter()
            .find(|o| o.name == "Measured")
            .unwrap();
        let key = object.key.to_opaque_id();
        let mut calls = 0;
        let op = doc
            .prepare_objective_durations_with_host(
                &[key],
                &mut |request| {
                    let HostRequest::PythonProcessor { code, mut notes } = request else {
                        panic!("unrelated host work")
                    };
                    calls += 1;
                    assert_eq!(code, "extend");
                    assert_eq!(notes.len(), 1);
                    assert_eq!(notes[0].subjective_duration, 2.);
                    notes[0].subjective_duration = 6.;
                    notes[0].pfields[2] = "6".into();
                    Ok(HostReply::Notes { notes })
                },
                Arc::default(),
            )
            .unwrap()
            .unwrap();
        assert_eq!(calls, 1);
        let change = doc.submit(op).unwrap().unwrap();
        let after = doc.keyed_score_timeline();
        let placed = after[0].layers[0]
            .objects
            .iter()
            .find(|o| o.key == object.key)
            .unwrap();
        assert_eq!((placed.start_beat, placed.duration_beats), (10., 6.));
        doc.replay(&change.inverse).unwrap();
        assert_eq!(doc.keyed_score_timeline(), before);
    }
}

#[test]
fn measure_frozen_child_validates_media_without_an_output_bus() {
    for stored in [1, 2] {
        let frozen = format!(
            r#"<soundObject type="PolyObject">
            <startTime>3</startTime><subjectiveDuration>1</subjectiveDuration><timeBehavior>2</timeBehavior>
            <soundLayer><soundObject type="FrozenSoundObject">
              <startTime>1</startTime><subjectiveDuration>3</subjectiveDuration>
              <numChannels>{stored}</numChannels><frozenWaveFileName>mix.wav</frozenWaveFileName>
              <soundObject type="JavaScriptObject"><javaScriptCode>never</javaScriptCode></soundObject>
            </soundObject></soundLayer></soundObject>"#
        );
        let mut doc = load(&fixture().replace(
            r#"<soundLayer name="Mixed">"#,
            &format!(r#"<soundLayer name="Mixed">{frozen}"#),
        ));
        let keys = [targets(&doc)[0].clone()];
        let original = doc.keyed_score_timeline();
        for channels in [3 - stored, stored] {
            let mut calls = 0;
            let measured = doc.prepare_objective_durations_with_host(
                &keys,
                &mut |request| {
                    let HostRequest::Audio { path } = request else {
                        panic!("the retained original must stay inert");
                    };
                    calls += 1;
                    assert_eq!(path, "mix.wav");
                    Ok(HostReply::Audio {
                        path,
                        channels,
                        sample_rate: 44100,
                        frames: 3 * 44100,
                    })
                },
                Arc::default(),
            );
            assert_eq!(calls, 1);
            if channels != stored {
                assert_eq!(
                    measured.unwrap_err(),
                    EditError::ObjectiveDurationUnavailable
                );
                assert_eq!(doc.keyed_score_timeline(), original);
            } else {
                let accepted = doc.submit(measured.unwrap().unwrap()).unwrap().unwrap();
                assert_eq!(
                    doc.keyed_score_timeline()[0].layers[0].objects[0].duration_beats,
                    4.
                );
                doc.replay(&accepted.inverse).unwrap();
                assert_eq!(doc.keyed_score_timeline(), original);
            }
        }
    }
}

#[test]
fn measurement_preserves_machine_arguments_without_enabling_external_execution() {
    for runtime in ["JAVASCRIPT", "PYTHON", "CLOJURE", "EXTERNAL"] {
        let machine = format!(
            r#"<soundObject type="PolyObject">
          <subjectiveDuration>2</subjectiveDuration><timeBehavior>2</timeBehavior>
          <soundLayer><soundObject type="Machine"><outputMode>SCORE</outputMode>
            <timeBehavior>2</timeBehavior>
            <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name><instrumentText/></instrument>
            <scoreGeneration mode="SCRIPT" languageType="{runtime}">
              <code>selected</code><noteText/><commandLine>parameter</commandLine>
            </scoreGeneration><comment/>
          </soundObject></soundLayer></soundObject>"#
        );
        let mut doc = load(&fixture().replace(
            r#"<soundLayer name="Mixed">"#,
            &format!(r#"<soundLayer name="Mixed">{machine}"#),
        ));
        let mut calls = 0;
        let measured = doc.prepare_objective_durations_with_host(
            &[targets(&doc)[0].clone()],
            &mut |request| {
                let HostRequest::Script {
                    language,
                    code,
                    command,
                    ..
                } = request
                else {
                    panic!("unexpected service")
                };
                assert_ne!(runtime, "EXTERNAL");
                calls += 1;
                assert_eq!(language, runtime.to_ascii_lowercase());
                assert_eq!(code, "selected");
                assert_eq!(command.as_deref(), Some("parameter"));
                Ok(HostReply::Text {
                    text: "i1 0 4".into(),
                })
            },
            Arc::default(),
        );
        if runtime == "EXTERNAL" {
            assert_eq!(calls, 0);
            assert_eq!(
                measured.unwrap_err(),
                EditError::ObjectiveDurationUnavailable
            );
        } else {
            assert_eq!(calls, 1);
            doc.submit(measured.unwrap().unwrap()).unwrap().unwrap();
            assert_eq!(
                doc.keyed_score_timeline()[0].layers[0].objects[0].duration_beats,
                4.
            );
        }
    }
}
