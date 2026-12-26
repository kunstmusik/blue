//! Private Machine channels of a running pass follow their authored Machine,
//! identified by placement or shared definition rather than name or order.
use blue_data::project::{
    AutomationEdit, BsbEdit, BsbGridStyle, BsbPosition, BsbPresetEdit, BsbProperty,
    EngineLiveState, EngineLiveUpdate, EnginePlan, HostReply, HostRequest, LiveControlError,
    LiveEdit, MachineChannelOwner, MachineEdit, MachineLanguage, MachineOutput, MachineScoreMode,
    MachineTextChange, MachineTextField, ObjectPropertiesKind, ProjectChange, ProjectDocument,
    ProjectOpcodeEdit, ProjectOperation, ScoreLinePoint, SelectionEdit, SelectionMove,
    SoundObjectEdit,
};

const SINE: &str = include_str!("../../../fixtures/sine.blue");

/// A Machine whose `level` control has the same parameter ID as every other.
struct Voice {
    output: &'static str,
    start: f64,
    automated: bool,
    notes: &'static str,
}

const VOICE: Voice = Voice {
    output: "AUDIO",
    start: 0.,
    automated: false,
    notes: "i&lt;MACHINE_ID&gt; 0 2",
};

fn machine(voice: Voice) -> String {
    let Voice {
        output,
        start,
        automated,
        notes,
    } = voice;
    format!(
        r#"<soundObject type="Machine"><outputMode>{output}</outputMode>
        <startTime>{start}</startTime><subjectiveDuration>2</subjectiveDuration>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name>
          <instrumentText>kGain = &lt;level&gt;</instrumentText>
          <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider" uniqueId="slider">
              <objectName>level</objectName><automationAllowed>true</automationAllowed><value>0.25</value>
            </bsbObject></bsbObject></graphicInterface>
          <parameterList><parameter uniqueId="level" name="level" min="0" max="1" value="0.25" automationEnabled="{automated}">
            <line min="0" max="1" version="2"><linePoint x="0" y="0"/><linePoint x="0.5" y="1"/><linePoint x="1" y="0"/></line>
          </parameter></parameterList>
        </instrument>
        <scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT"><code/><noteText>{notes}</noteText><commandLine/></scoreGeneration>
        <comment/></soundObject>"#
    )
}

fn layer(voices: &str) -> String {
    SINE.replace("</soundLayer>", &format!("{voices}</soundLayer>"))
}

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "machine.blue", "live");
    assert!(report.ok, "{:?}", report.diagnostics);
    doc
}

fn targets(doc: &ProjectDocument, kind: ObjectPropertiesKind) -> Vec<String> {
    doc.object_properties_targets()
        .into_iter()
        .filter(|target| target.kind == kind)
        .map(|target| target.id)
        .collect()
}

fn machines(doc: &ProjectDocument) -> Vec<String> {
    targets(doc, ObjectPropertiesKind::Machine)
}

fn plan(doc: &ProjectDocument) -> EnginePlan {
    let plan = doc.to_realtime_engine_plan().unwrap();
    // Ownership stays outside the generated text.
    assert_eq!(
        plan.playback.csd_text,
        doc.to_realtime_playback_csd().unwrap().csd_text
    );
    plan
}

fn submit(doc: &mut ProjectDocument, operation: ProjectOperation) -> ProjectChange {
    doc.submit(operation).unwrap().unwrap()
}

fn machine_edit(doc: &mut ProjectDocument, target: &str, edit: MachineEdit) -> ProjectChange {
    let patch = doc.sound_object_patch(target.into(), SoundObjectEdit::Machine { edit });
    submit(doc, ProjectOperation::SoundObject(patch))
}

fn turn(value: f64) -> MachineEdit {
    MachineEdit::SetParameterValue {
        parameter: "level".into(),
        value,
    }
}

fn curve(enabled: bool, points: &[(f64, f64)]) -> MachineEdit {
    MachineEdit::SetAutomation {
        parameter: "level".into(),
        enabled,
        curve: "LINEAR".into(),
        resolution: "-1".into(),
        points: points
            .iter()
            .map(|&(x, y)| ScoreLinePoint { x, y })
            .collect(),
    }
}

fn update(
    plan: &EnginePlan,
    before: &EngineLiveState,
    after: &ProjectDocument,
) -> EngineLiveUpdate {
    before
        .update_to(&plan.running_state(after).unwrap())
        .unwrap()
}

fn writes(update: &EngineLiveUpdate) -> Vec<(&str, f64)> {
    let mut writes: Vec<_> = (update.values.iter())
        .map(|value| (value.channel.as_str(), value.value))
        .collect();
    writes.sort_by(|a, b| a.partial_cmp(b).unwrap());
    writes
}

/// The channels owned by one placed object.
fn channels(plan: &EnginePlan, placement: &str) -> Vec<String> {
    plan.machine_channels()
        .into_iter()
        .filter(|owner| owner.placement == placement)
        .map(|owner| owner.channel)
        .collect()
}

#[test]
fn placements_own_their_channels_whatever_they_are_named() {
    let nested = format!(
        r#"<soundObject type="blue.soundObject.PolyObject"><startTime>4</startTime>
        <subjectiveDuration>2</subjectiveDuration><timeBehavior>2</timeBehavior>
        <soundLayer>{}</soundLayer></soundObject>"#,
        machine(VOICE)
    );
    let mut doc = load(&layer(
        &(machine(VOICE) + &machine(Voice { start: 1., ..VOICE }) + &nested),
    ));
    let keys = machines(&doc);
    assert_eq!(keys.len(), 3);
    let plan = plan(&doc);
    let owners = plan.machine_channels();
    assert_eq!(owners.len(), 3);
    for owner in &owners {
        assert_eq!(owner.source, owner.placement);
        assert_eq!(owner.parameter_id, "level");
    }
    let state = plan.running_state(&doc).unwrap();
    for key in &keys {
        let owned = channels(&plan, key);
        assert_eq!(owned.len(), 1, "{key}");
        let preview = state.preview_values(key, "level", 0.5).unwrap();
        assert_eq!(preview.len(), 1);
        assert_eq!(preview[0].channel, owned[0]);
        let change = machine_edit(&mut doc, key, turn(0.5));
        assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Manual));
        let after = plan.running_state(&doc).unwrap();
        let update = state.update_to(&after).unwrap();
        assert_eq!(writes(&update), [(owned[0].as_str(), 0.5)]);
        assert_eq!(update.deferred, None);
        doc.replay(&change.inverse).unwrap();
    }
    // A private channel is never reached by its own name.
    for control in &plan.controls {
        assert!(
            state
                .manual_preview(&control.owner, &control.parameter_id, 0.5)
                .is_err()
        );
        assert!(!control.manual_locked);
    }
}

#[test]
fn every_instance_of_a_shared_machine_follows_it_and_a_copy_does_not() {
    let shared = machine(Voice {
        output: "BOTH",
        ..VOICE
    });
    let definition = shared.replacen("type=\"Machine\"", "type=\"Machine\" objRefId=\"7\"", 1);
    let instance = |start: f64| {
        format!(
            r#"<soundObject type="blue.soundObject.Instance"><startTime>{start}</startTime>
            <subjectiveDuration>2</subjectiveDuration>
            <soundObjectReference soundObjectLibraryID="7"/></soundObject>"#
        )
    };
    let xml = layer(&(instance(0.) + &instance(1.) + &shared)).replace(
        "</blueData>",
        &format!("<soundObjectLibrary>{definition}</soundObjectLibrary></blueData>"),
    );
    let mut doc = load(&xml);
    let copy = machines(&doc).remove(0);
    let plan = plan(&doc);
    let owners = plan.machine_channels();
    let shared_owners: Vec<&MachineChannelOwner> = (owners.iter())
        .filter(|owner| owner.source.starts_with("shared:"))
        .collect();
    assert_eq!(shared_owners.len(), 2, "{owners:?}");
    assert!(
        shared_owners
            .iter()
            .all(|owner| owner.placement.starts_with("placement:") && owner.placement != copy)
    );
    assert_ne!(shared_owners[0].placement, shared_owners[1].placement);
    assert_eq!(channels(&plan, &copy).len(), 1);
    let before = plan.running_state(&doc).unwrap();

    let id = doc.project_sound_objects()[0].id.clone();
    let xml = doc.project_sound_object_xml(&id).unwrap();
    let edited = xml
        .replace("<value>0.25</value>", "<value>0.5</value>")
        .replace("value=\"0.25\"", "value=\"0.5\"");
    assert_ne!(xml, edited);
    let patch = doc.selection_patch(SelectionEdit::ReplaceShared { id, xml: edited });
    submit(&mut doc, ProjectOperation::Selection(patch));
    let update = before
        .update_to(&plan.running_state(&doc).unwrap())
        .unwrap();
    let mut expected: Vec<_> = (shared_owners.iter())
        .map(|owner| (owner.channel.as_str(), 0.5))
        .collect();
    expected.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(writes(&update), expected);

    let own = channels(&plan, &copy);
    let before = plan.running_state(&doc).unwrap();
    machine_edit(&mut doc, &copy, turn(0.5));
    let update = before
        .update_to(&plan.running_state(&doc).unwrap())
        .unwrap();
    assert_eq!(writes(&update), [(own[0].as_str(), 0.5)]);
}

#[test]
fn placements_the_pass_left_out_wait_for_the_next_play() {
    let ranged = layer(&(machine(VOICE) + &machine(Voice { start: 6., ..VOICE })))
        .replace("</blueData>", "<renderEndTime>3</renderEndTime></blueData>");
    let mut doc = load(&ranged);
    let keys = machines(&doc);
    let plan = plan(&doc);
    assert_eq!(plan.machine_channels().len(), 1);
    assert_eq!(channels(&plan, &keys[0]).len(), 1);

    let before = plan.running_state(&doc).unwrap();
    machine_edit(&mut doc, &keys[1], turn(0.5));
    let left_out = update(&plan, &before, &doc);
    assert!(left_out.values.is_empty());
    assert!(left_out.deferred.is_some());

    let state = plan.running_state(&doc).unwrap();
    assert!(state.preview_values(&keys[1], "level", 0.5).is_err());
    machine_edit(&mut doc, &keys[0], turn(0.6));
    let heard = state.update_to(&plan.running_state(&doc).unwrap()).unwrap();
    assert_eq!(heard.values.len(), 1);
    assert_eq!(heard.deferred, None);
}

#[test]
fn score_text_of_a_both_machine_is_deferred_only_when_the_control_is_in_it() {
    for (notes, deferred) in [
        ("i&lt;MACHINE_ID&gt; 0 2", false),
        ("i&lt;MACHINE_ID&gt; 0 2 &lt;level&gt;", true),
    ] {
        let mut doc = load(&layer(&machine(Voice {
            output: "BOTH",
            notes,
            ..VOICE
        })));
        let key = machines(&doc).remove(0);
        let plan = plan(&doc);
        let before = plan.running_state(&doc).unwrap();
        machine_edit(&mut doc, &key, turn(0.5));
        let update = before
            .update_to(&plan.running_state(&doc).unwrap())
            .unwrap();
        assert_eq!(update.values.len(), 1, "{notes}");
        assert_eq!(update.deferred.is_some(), deferred, "{notes}");
    }
    // A Score Machine has no channel at all.
    let mut doc = load(&layer(&machine(Voice {
        output: "SCORE",
        notes: "i1 0 2 440 0.1",
        ..VOICE
    })));
    let key = machines(&doc).remove(0);
    let plan = plan(&doc);
    let before = plan.running_state(&doc).unwrap();
    machine_edit(&mut doc, &key, turn(0.5));
    let update = before
        .update_to(&plan.running_state(&doc).unwrap())
        .unwrap();
    assert!(update.values.is_empty() && update.deferred.is_some());
}

/// The definition and seed that the running pass would be given for one
/// Machine's curve, after checking them against a fresh compile.
fn assert_lane(plan: &EnginePlan, old: &EngineLiveState, after: &ProjectDocument, key: &str) {
    let next = plan.running_state(after).unwrap();
    let lanes = old.automation_updates_to(&next).unwrap();
    assert_eq!(lanes.len(), 1);
    assert_eq!(lanes[0].channel, channels(plan, key)[0]);
    let fresh = after.to_realtime_engine_plan().unwrap();
    let channel = &lanes[0].channel;
    let compiled = (fresh.controls.iter())
        .find(|control| &control.channel == channel)
        .unwrap();
    assert_eq!(lanes[0].automation, compiled.automation);
    assert_eq!(lanes[0].owned, compiled.manual_locked);
    assert_eq!(lanes[0].value, compiled.value);
    let restaged = plan.restage_with_automation(&[], None, &lanes).unwrap();
    let restaged = (restaged.controls.iter())
        .find(|control| &control.channel == channel)
        .unwrap();
    assert_eq!(restaged, compiled);
}

#[test]
fn a_curve_is_placed_over_each_placement_as_compilation_places_it() {
    for output in ["AUDIO", "BOTH"] {
        let xml = layer(
            &(machine(Voice { output, ..VOICE })
                + &machine(Voice {
                    output,
                    start: 1.,
                    ..VOICE
                })),
        )
        .replace(
            "</blueData>",
            "<renderStartTime>0.5</renderStartTime></blueData>",
        );
        let mut doc = load(&xml);
        let key = machines(&doc).remove(1);
        let plan = plan(&doc);
        let mut previous = plan.running_state(&doc).unwrap();
        for edit in [
            curve(true, &[(0., 0.2), (1., 0.8)]),
            curve(true, &[(0., 0.9), (0.5, 0.1), (1., 0.4)]),
            // A knob turned at the playhead writes a point of the curve.
            MachineEdit::Bsb {
                edit: Box::new(BsbEdit::SetValue {
                    widget: "slider".into(),
                    value: 0.6,
                }),
                phase: Some(0.25),
            },
            curve(false, &[(0., 0.9), (0.5, 0.1), (1., 0.4)]),
        ] {
            let change = machine_edit(&mut doc, &key, edit.clone());
            // The pass diffs committed curves whatever the edit is called.
            let kind = match edit {
                MachineEdit::Bsb { .. } => LiveEdit::Manual,
                _ => LiveEdit::Automation,
            };
            assert_eq!(change.inverse.live_edit(), Some(kind));
            assert_lane(&plan, &previous, &doc, &key);
            // The knob under a curve is not reported as left for later.
            assert_eq!(update(&plan, &previous, &doc).deferred, None);
            previous = plan.running_state(&doc).unwrap();
        }
    }
}

#[test]
fn a_disabled_curve_frees_the_knob() {
    let xml = layer(&machine(Voice {
        automated: true,
        ..VOICE
    }));
    let mut doc = load(&xml);
    let key = machines(&doc).remove(0);
    let plan = plan(&doc);
    assert!(plan.controls[0].manual_locked);
    let before = plan.running_state(&doc).unwrap();
    machine_edit(
        &mut doc,
        &key,
        curve(false, &[(0., 0.), (0.5, 1.), (1., 0.)]),
    );
    let released = plan.running_state(&doc).unwrap();
    let lanes = before.automation_updates_to(&released).unwrap();
    assert!(!lanes[0].owned && lanes[0].automation.is_none());
    assert_eq!(lanes[0].manual_value().value, 0.25);
    machine_edit(&mut doc, &key, turn(0.5));
    let update = released
        .update_to(&plan.running_state(&doc).unwrap())
        .unwrap();
    assert_eq!(writes(&update), [("gk_blue_auto0", 0.5)]);
}

#[test]
fn moved_and_deleted_placements_keep_their_own_channel() {
    let mut doc = load(&layer(
        &(machine(VOICE) + &machine(Voice { start: 3., ..VOICE })),
    ));
    let keys = machines(&doc);
    let plan = plan(&doc);
    let owned = channels(&plan, &keys[1]);
    let layer = doc.keyed_score_timeline()[0].layers[0].key.to_opaque_id();
    let patch = doc.selection_patch(SelectionEdit::Move {
        moves: vec![SelectionMove {
            target: keys[1].clone(),
            layer,
        }],
        delta: -2.,
    });
    submit(&mut doc, ProjectOperation::Selection(patch));
    let patch = doc.selection_patch(SelectionEdit::Remove {
        targets: vec![keys[0].clone()],
    });
    submit(&mut doc, ProjectOperation::Selection(patch));
    let before = plan.running_state(&doc).unwrap();
    machine_edit(&mut doc, &keys[1], turn(0.5));
    let update = before
        .update_to(&plan.running_state(&doc).unwrap())
        .unwrap();
    assert_eq!(writes(&update), [(owned[0].as_str(), 0.5)]);
}

#[test]
fn a_preset_recall_is_heard_and_a_phase_write_is_a_control_edit() {
    let mut doc = load(&layer(&machine(VOICE)));
    let key = machines(&doc).remove(0);
    let bsb = |edit| MachineEdit::Bsb {
        edit: Box::new(edit),
        phase: None,
    };
    machine_edit(&mut doc, &key, turn(0.2));
    machine_edit(
        &mut doc,
        &key,
        bsb(BsbEdit::Presets {
            edit: BsbPresetEdit::AddPreset {
                parent: vec![],
                name: "quiet".into(),
                id: "quiet".into(),
            },
        }),
    );
    machine_edit(&mut doc, &key, turn(0.5));
    let plan = plan(&doc);
    let owned = channels(&plan, &key);
    let before = plan.running_state(&doc).unwrap();
    let change = machine_edit(
        &mut doc,
        &key,
        bsb(BsbEdit::Recall {
            preset: "quiet".into(),
        }),
    );
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Manual));
    let update = update(&plan, &before, &doc);
    assert_eq!(writes(&update), [(owned[0].as_str(), 0.2)]);
    assert_eq!(update.deferred, None);
    // The confirmed value seeds the next pass of a loop.
    let restaged = plan.restage(&update.values, None).unwrap();
    assert_eq!(restaged.controls[0].value, 0.2);

    let change = machine_edit(
        &mut doc,
        &key,
        MachineEdit::Bsb {
            edit: Box::new(BsbEdit::SetValue {
                widget: "slider".into(),
                value: 0.5,
            }),
            phase: Some(0.25),
        },
    );
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Manual));
}

const REPEATED: &str = include_str!("../../../fixtures/repeated-machine.blue");

#[test]
fn repeated_both_machine_owns_each_cycle_and_restarts_the_ramp() {
    for (mode, cycles) in [(1, 3), (3, 4)] {
        let xml = REPEATED.replace("<timeBehavior>3", &format!("<timeBehavior>{mode}"));
        let mut doc = load(&xml);
        let saved = doc.project().unwrap().save_xml();
        let reloaded = load(&saved);
        let disk = doc.to_disk_csd().unwrap();
        assert_eq!(disk, reloaded.to_disk_csd().unwrap());
        assert_eq!(doc.to_csd().unwrap(), reloaded.to_csd().unwrap());
        assert_eq!(disk.matches("\t660\t0.1\n").count(), cycles);
        assert!(disk.contains("i2\t0.25\t1\n"));
        assert_eq!(disk.contains("i5\t3.25\t0.5\n"), mode == 3);
        let key = machines(&doc).remove(0);
        let preview = doc.test_score_object(&key).unwrap();
        assert!(preview.contains("i2\t1.25\t1"));
        assert_eq!(preview.contains("i4\t3.25\t0.5"), mode == 3);
        let plan = plan(&doc);
        let state = plan.running_state(&doc).unwrap();
        assert_eq!(channels(&plan, &key).len(), cycles * 2);
        assert_eq!(
            state.preview_values(&key, "gain", 0.4).unwrap().len(),
            cycles
        );
        let change = machine_edit(&mut doc, &key, curve(true, &[(0., 1.), (1., 0.)]));
        let next = plan.running_state(&doc).unwrap();
        let lanes = state.automation_updates_to(&next).unwrap();
        assert_eq!(lanes.len(), cycles);
        let fresh = doc.to_realtime_engine_plan().unwrap();
        for lane in lanes {
            let compiled = fresh
                .controls
                .iter()
                .find(|c| c.channel == lane.channel)
                .unwrap();
            assert!(lane.owned && lane.automation.is_some());
            assert_eq!(lane.automation, compiled.automation);
        }
        doc.replay(&change.inverse).unwrap();
        assert_eq!(doc.to_disk_csd().unwrap(), disk);
    }
}

fn repeated_parent(child: &str) -> String {
    format!(
        r#"<soundObject type="blue.soundObject.PolyObject">
        <startTime>0</startTime><subjectiveDuration>5</subjectiveDuration>
        <timeBehavior>3</timeBehavior><soundLayer>{child}</soundLayer></soundObject>"#
    )
}

#[test]
fn a_repeated_parent_clips_before_allocating_and_keeps_the_copy_independent() {
    let child = machine(Voice {
        output: "BOTH",
        ..VOICE
    })
    .replace("<outputMode>", "<timeBehavior>2</timeBehavior><outputMode>");
    let xml = layer(&(repeated_parent(&child) + &child.replace("<startTime>0", "<startTime>3")))
        .replace(
            "</blueData>",
            "<renderStartTime>2.25</renderStartTime></blueData>",
        );
    let mut doc = load(&xml);
    let keys = machines(&doc);
    let plan = plan(&doc);
    let state = plan.running_state(&doc).unwrap();
    assert_eq!(channels(&plan, &keys[0]).len(), 2);
    assert_eq!(channels(&plan, &keys[1]).len(), 1);
    machine_edit(&mut doc, &keys[0], turn(0.5));
    let updates = update(&plan, &state, &doc);
    assert_eq!(updates.values.len(), 2);
    for value in updates.values {
        assert!(channels(&plan, &keys[0]).contains(&value.channel));
    }
}

#[test]
fn repeated_both_rejects_stacked_repeats_and_excess_work() {
    let child = machine(Voice {
        output: "BOTH",
        ..VOICE
    })
    .replace("<outputMode>", "<timeBehavior>1</timeBehavior><outputMode>");
    let mixed = child.replace("<timeBehavior>1", "<timeBehavior>2");
    // The Audio sibling itself needs no envelope. Only the mixed
    // placement of the controlled Both child makes this unsupported.
    let audio = machine(VOICE);
    let first = audio.find("<graphicInterface>").unwrap();
    let last = audio.find("</instrument>").unwrap();
    let audio = format!("{}<graphicInterface/>{}", &audio[..first], &audio[last..]);
    for (body, expected) in [
        (
            repeated_parent(&(mixed.clone() + &audio)),
            "untransformed audio placement",
        ),
        (
            repeated_parent(&child),
            "isn't supported in a repeated placement",
        ),
        (
            child.replace("<subjectiveDuration>2", "<subjectiveDuration>20000"),
            "8192 candidate events",
        ),
    ] {
        let doc = load(&layer(&body));
        for error in [doc.to_csd().unwrap_err(), doc.to_disk_csd().unwrap_err()] {
            assert!(error.message.contains(expected), "{}", error.message);
        }
    }
}

/// The source is authored once, but each active step owns a private envelope.
#[test]
fn pattern_machine_templates_with_parameters_compile_in_both_modes() {
    for output in ["AUDIO", "BOTH"] {
        let rows = format!(
            r#"<patternsLayerGroup name="Patterns"><patternBeatsLength>2</patternBeatsLength>
            <patternLayers><patternLayer name="Row">{}<patternData>1</patternData>
            </patternLayer></patternLayers></patternsLayerGroup>"#,
            machine(Voice { output, ..VOICE })
        );
        let mut xml = SINE.to_owned();
        xml.insert_str(SINE.rfind("</score>").unwrap(), &rows);
        let doc = load(&xml);
        let pass = plan(&doc);
        assert_eq!(pass.controls.len(), 1);
        assert!(pass.machine_channels().is_empty());
        assert!(pass.controls[0].manual_locked);
    }
}

const PATTERNS: &str = include_str!("../../../fixtures/pattern-machines.blue");

#[test]
fn pattern_audio_ignores_inactive_timing_for_every_controlled_occurrence() {
    let xml = PATTERNS.replace("BOTH", "AUDIO");
    let plain = load(&xml);
    let reference = plan(&plain);
    let disk = plain.to_disk_csd().unwrap();
    let realtime = plain.to_csd().unwrap();
    assert_eq!(reference.controls.len(), 12);
    for mode in ["-1", "NOT_SUPPORTED"] {
        let original = load(&xml.replace(
            "<timeBehavior>2</timeBehavior>",
            &format!("<timeBehavior>{mode}</timeBehavior><repeatPoint>1.25</repeatPoint>"),
        ));
        let saved = original.project().unwrap().checked_save_xml().unwrap();
        assert_eq!(saved.matches("<timeBehavior>-1</timeBehavior>").count(), 2);
        let reopened = load(&saved);
        assert_eq!(
            reopened.project().unwrap().checked_save_xml().unwrap(),
            saved
        );
        for doc in [&original, &reopened] {
            assert_eq!(doc.to_disk_csd().unwrap(), disk);
            assert_eq!(doc.to_csd().unwrap(), realtime);
            let pass = plan(doc);
            assert_eq!(pass.playback.csd_text, reference.playback.csd_text);
            assert_eq!(pass.controls.len(), reference.controls.len());
            for (control, prior) in pass.controls.iter().zip(&reference.controls) {
                assert_eq!(control.channel, prior.channel);
                assert_eq!(control.value, prior.value);
                assert!(control.manual_locked);
            }
        }
    }
}

#[test]
fn pattern_machine_rows_keep_controls_private_across_overlap_reorder_and_reload() {
    use blue_data::project::LayerEdit;
    for output in ["AUDIO", "BOTH"] {
        let xml = PATTERNS.replace("BOTH", output);
        let (prefix, rows) = xml.split_once("<patternLayers>").unwrap();
        let (rows, suffix) = rows.split_once("</patternLayers>").unwrap();
        let (a, b) = rows.split_once("</patternLayer>\n").unwrap();
        let swapped =
            format!("{prefix}<patternLayers>{b}{a}</patternLayer></patternLayers>{suffix}");
        for (source, gains) in [(&xml, [0.2, 0.1]), (&swapped, [0.1, 0.2])] {
            let mut doc = load(source);
            let saved = doc.project().unwrap().save_xml();
            let disk = doc.to_disk_csd().unwrap();
            assert!(disk.contains("i4\t1.0\t2\n") && disk.contains("i5\t4.0\t2\n"));
            let loaded = load(&saved);
            assert_eq!(disk, loaded.to_disk_csd().unwrap());
            assert_eq!(doc.to_csd().unwrap(), loaded.to_csd().unwrap());
            for project in [&doc, &loaded] {
                let pass = plan(project);
                let state = pass.running_state(project).unwrap();
                assert_eq!(pass.controls.len(), 12);
                assert!(pass.machine_channels().is_empty());
                assert!(machines(project).is_empty());
                let mut channels = std::collections::HashSet::new();
                for (index, control) in pass.controls.iter().enumerate() {
                    assert!(control.manual_locked && channels.insert(&control.channel));
                    assert!(
                        state
                            .preview_values(&control.owner, &control.parameter_id, 0.3)
                            .is_err()
                    );
                    if index % 2 == 0 {
                        assert_eq!(control.value, gains[index / 6]);
                    } else {
                        assert!(control.automation.is_some());
                    }
                }
            }
            let group = doc.keyed_score_timeline()[0].key.to_opaque_id();
            let patch = doc.layer_patch(group, LayerEdit::SetPatternBeatsLength { length: 2 });
            let change = submit(&mut doc, ProjectOperation::Layer(patch));
            let spaced = doc.to_disk_csd().unwrap();
            assert!(spaced.contains("i4\t2.0\t2\n") && spaced.contains("i5\t8.0\t2\n"));
            let edited = doc.project().unwrap().save_xml();
            assert_eq!(edited.matches("<csoundBeats>7</csoundBeats>").count(), 2);
            assert_eq!(load(&edited).to_disk_csd().unwrap(), spaced);
            doc.replay(&change.inverse).unwrap();
            assert_eq!(doc.to_disk_csd().unwrap(), disk);
            assert_eq!(doc.project().unwrap().save_xml(), saved);
        }
    }
}

#[test]
fn pattern_machine_gates_clipping_and_expansion_limits() {
    for output in ["AUDIO", "BOTH"] {
        let xml = PATTERNS.replace("BOTH", output);
        for (attribute, gain) in [("muted", 0.1), ("solo", 0.2)] {
            let row = xml.replacen(
                "<patternLayer name=",
                &format!("<patternLayer {attribute}=\"true\" name="),
                1,
            );
            let pass = plan(&load(&row));
            assert_eq!(pass.controls.len(), 6);
            assert_eq!(pass.controls[0].value, gain);
        }
        let empty = load(&xml.replace("11001", ""));
        assert!(plan(&empty).controls.is_empty());
        let clipped = load(&xml.replace(
            "</blueData>",
            "<renderStartTime>1.25</renderStartTime><renderEndTime>2.5</renderEndTime></blueData>",
        ));
        let pass = plan(&clipped);
        assert_eq!(pass.controls.len(), 8);
        assert_eq!(pass.controls[1].value, 0.625);
        assert_eq!(pass.controls[3].value, 0.125);
        let disk = clipped.to_disk_csd().unwrap();
        assert!(disk.contains("i2\t0.0\t0.75\n") && disk.contains("i4\t0.0\t1.25\n"));
        let repeat = load(&xml.replace("<timeBehavior>2", "<timeBehavior>3"));
        assert!(repeat.to_realtime_engine_plan().is_err());
        let short_window =
            xml.replace("</blueData>", "<renderEndTime>1</renderEndTime></blueData>");
        for dense in [
            short_window.replace("11001", &"1".repeat(4097)),
            short_window.replacen("11001", &"1".repeat(8193), 1),
        ] {
            assert!(
                load(&dense)
                    .to_disk_csd()
                    .unwrap_err()
                    .message
                    .contains("8192")
            );
        }
        let oversized = load(&xml.replace("11001", &"1".repeat(4097)));
        assert!(
            oversized
                .to_disk_csd()
                .unwrap_err()
                .message
                .contains("8192")
        );
    }
}

#[test]
fn pattern_both_public_notes_keep_ordinary_processors_offsets_and_host_count() {
    let ordinary = PATTERNS.replace("i&lt;MACHINE_ID&gt; 0 2", "i1 0 2 440 0.1");
    let processor = r#"<noteProcessorChain><noteProcessor type="blue.noteProcessor.AddProcessor">
        <pfield>4</pfield><value>1</value></noteProcessor></noteProcessorChain>"#;
    for end in ["</soundObject>", "</patternsLayerGroup>", "</score>"] {
        let xml = ordinary.replace(end, &format!("{processor}{end}"));
        let doc = load(&xml);
        assert!(plan(&doc).controls.is_empty());
        assert_eq!(doc.to_csd().unwrap().matches("\t441\t0.1\n").count(), 6);
    }
    let repeated = load(&ordinary.replace("<timeBehavior>2", "<timeBehavior>3"));
    assert!(plan(&repeated).controls.is_empty());
    assert_eq!(
        repeated.to_csd().unwrap().matches("\t440\t0.1\n").count(),
        6
    );

    let script = PATTERNS
        .replace("CSOUND_SCORE", "SCRIPT")
        .replace("<code/>", "<code>notes</code>");
    let mut calls = 0;
    let generated = load(&script)
        .compile_with_host_options(false, true, &mut |request| {
            assert!(matches!(request, HostRequest::Script { .. }));
            calls += 1;
            Ok(HostReply::Text {
                text: "i1 0 2 440 0.1".into(),
            })
        })
        .unwrap();
    assert_eq!(calls, 2);
    assert_eq!(generated.matches("\t440\t0.1\n").count(), 6);

    for ending in ["", "\ni&lt;MACHINE_ID&gt; 0 2"] {
        let xml=ordinary.replace("440 0.1", &format!("440 0.1{ending}")).replace("</blueData>","<renderStartTime>1.25</renderStartTime><renderEndTime>2.5</renderEndTime></blueData>");
        let csd = load(&xml).to_disk_csd().unwrap();
        for beat in [1, 4] {
            assert_eq!(
                csd.matches(&format!("i1\t{beat}.0\t2\t440\t0.1\n")).count(),
                2
            );
        }
        assert_eq!(csd.matches("\t440\t0.1\n").count(), 4);
    }
}

#[test]
fn pattern_machine_window_cuts_notes_not_trigger_positions() {
    let range = |source: &str, start: f64, end: f64| {
        load(&source.replace("</blueData>",&format!("<renderStartTime>{start}</renderStartTime><renderEndTime>{end}</renderEndTime></blueData>")))
    };
    let clipped = range(PATTERNS, 3., 5.25);
    let pass = plan(&clipped);
    assert_eq!(pass.controls.len(), 4);
    assert!(
        pass.playback
            .csd_text
            .contains("i2\t1.0\t1.25\ni3\t1.0\t1.25\n")
    );
    let early = PATTERNS
        .replace("11001", "01")
        .replace("i&lt;MACHINE_ID&gt; 0 2", "i&lt;MACHINE_ID&gt; -0.25 1");
    let doc = range(&early, 0., 1.);
    assert!(
        doc.to_disk_csd()
            .unwrap()
            .contains("i2\t0.75\t0.25\ni3\t0.75\t0.25\n")
    );
    // Electron and Rust extrapolate the ramp to -0.125. Never admit
    // out-of-range control points into interactive playback.
    assert!(
        doc.to_realtime_engine_plan()
            .unwrap_err()
            .message
            .contains("invalid bounds")
    );
    let bounded = early.replace("x=\"0\" y=\"0\"", "x=\"0\" y=\"0.5\"");
    assert_eq!(plan(&range(&bounded, 0., 1.)).controls.len(), 4);
}

fn shaped(enabled: bool, shape: &str, resolution: &str, points: &[(f64, f64)]) -> MachineEdit {
    let mut edit = curve(enabled, points);
    if let MachineEdit::SetAutomation {
        curve,
        resolution: grid,
        ..
    } = &mut edit
    {
        (*curve, *grid) = (shape.into(), resolution.into());
    }
    edit
}

#[test]
fn a_curve_shape_or_resolution_alone_reaches_the_pass_and_undoes() {
    let ramp = [(0., 0.), (0.5, 1.), (1., 0.)];
    // Flat on every grid: only the definition's resolution tells them apart.
    let flat = [(0., 0.5), (1., 0.5)];
    for (first, second) in [
        (
            shaped(true, "LINEAR", "-1", &ramp),
            shaped(true, "STEP", "-1", &ramp),
        ),
        (
            shaped(true, "LINEAR", "0.5", &flat),
            shaped(true, "LINEAR", "0.25", &flat),
        ),
    ] {
        let mut doc = load(&layer(&machine(VOICE)));
        let key = machines(&doc).remove(0);
        let plan = plan(&doc);
        machine_edit(&mut doc, &key, first);
        let first = plan.running_state(&doc).unwrap();
        let change = machine_edit(&mut doc, &key, second);
        let second = plan.running_state(&doc).unwrap();
        assert_eq!(first.changed_automation_ids(&second).unwrap().len(), 1);
        assert_lane(&plan, &first, &doc, &key);
        assert_eq!(update(&plan, &first, &doc).deferred, None);
        doc.replay(&change.inverse).unwrap();
        assert_eq!(
            second
                .changed_automation_ids(&plan.running_state(&doc).unwrap())
                .unwrap()
                .len(),
            1
        );
        assert_lane(&plan, &second, &doc, &key);
    }
}

#[test]
fn a_reshaped_curve_can_still_be_removed() {
    let ramp = [(0., 0.), (0.5, 1.), (1., 0.)];
    let start = layer(&machine(Voice {
        automated: true,
        ..VOICE
    }));
    for edits in [
        // Reshaped and then switched off, or both in one Apply.
        vec![
            shaped(true, "STEP", "0.5", &ramp),
            shaped(false, "STEP", "0.5", &ramp),
        ],
        vec![shaped(false, "STEP", "0.5", &ramp)],
    ] {
        let mut doc = load(&start);
        let key = machines(&doc).remove(0);
        let plan = plan(&doc);
        let mut previous = plan.running_state(&doc).unwrap();
        let mut changes = vec![];
        for edit in edits {
            changes.push(machine_edit(&mut doc, &key, edit));
            assert_lane(&plan, &previous, &doc, &key);
            previous = plan.running_state(&doc).unwrap();
        }
        machine_edit(&mut doc, &key, turn(0.5));
        let turned = update(&plan, &previous, &doc);
        assert_eq!(writes(&turned), [("gk_blue_auto0", 0.5)]);
        assert_eq!(turned.deferred, None);
    }
}

#[test]
fn removing_a_curve_frees_the_knob_whatever_else_changed() {
    let mut doc = load(&layer(&machine(Voice {
        automated: true,
        ..VOICE
    })));
    let key = machines(&doc).remove(0);
    let plan = plan(&doc);
    let before = plan.running_state(&doc).unwrap();
    // One revision can carry a wider knob together with the removal.
    let widened = BsbEdit::SetProperty {
        widget: "slider".into(),
        property: BsbProperty::Range {
            minimum: 0.,
            maximum: 2.,
        },
    };
    machine_edit(&mut doc, &key, curve(false, &[]));
    machine_edit(
        &mut doc,
        &key,
        MachineEdit::Bsb {
            edit: Box::new(widened),
            phase: None,
        },
    );
    let after = plan.running_state(&doc).unwrap();
    let lanes = before.automation_updates_to(&after).unwrap();
    assert!(!lanes[0].owned && lanes[0].automation.is_none());
}

#[test]
fn a_disabled_instrument_named_like_a_private_channel_takes_nothing() {
    let line = r#"<line min="0" max="1" version="2"><linePoint x="0" y="0"/><linePoint x="1" y="1"/></line>"#;
    let silent = format!(
        r#"<instrumentAssignment arrangementId="2" isEnabled="false">
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>Off</name><instrumentText/>
          <graphicInterface/><parameterList>
          <parameter uniqueId="private:0" name="level" min="0" max="1" value="0.25"
            automationEnabled="true">{line}</parameter></parameterList>
        </instrument></instrumentAssignment></arrangement>"#
    );
    let xml = layer(&(machine(VOICE) + "<parameterId>private:0</parameterId>"))
        .replace("</arrangement>", &silent);
    let mut doc = load(&xml);
    let plan = plan(&doc);
    assert_eq!(plan.controls[0].parameter_id, "private:0");
    let layer = doc.automation_snapshot().layers[0].id.clone();
    let before = plan.running_state(&doc).unwrap();
    // Clearing the layer switches that curve off.
    let patch = doc.automation_patch(layer, AutomationEdit::Clear);
    submit(&mut doc, ProjectOperation::Automation(patch));
    let after = plan.running_state(&doc).unwrap();
    assert!(before.automation_updates_to(&after).unwrap().is_empty());
}

#[test]
fn machine_edits_keep_the_pass_and_say_when_they_wait() {
    let configure = |output, edit_enabled| MachineEdit::SetConfiguration {
        output,
        score_mode: MachineScoreMode::CsoundScore,
        language: MachineLanguage::JavaScript,
        edit_enabled,
    };
    let text = |field, value: &str| MachineEdit::SetText {
        field,
        value: value.into(),
    };
    let mut cases = vec![
        (
            MachineEdit::SetInterfaceEditEnabled { enabled: false },
            LiveEdit::Stored,
        ),
        (text(MachineTextField::Comment, "later"), LiveEdit::Stored),
        (configure(MachineOutput::Audio, false), LiveEdit::Stored),
        (configure(MachineOutput::Score, false), LiveEdit::Compiled),
        (
            MachineEdit::Opcode {
                edit: ProjectOpcodeEdit::Add {
                    style: Default::default(),
                    after: None,
                },
            },
            LiveEdit::Compiled,
        ),
        (
            MachineEdit::SetTexts {
                changes: vec![MachineTextChange {
                    field: MachineTextField::InstrumentText,
                    value: "kGain = 2 * <level>".into(),
                }],
            },
            LiveEdit::Compiled,
        ),
        (
            MachineEdit::Bsb {
                edit: Box::new(BsbEdit::SetGrid {
                    style: BsbGridStyle::Dot,
                    width: 20,
                    height: 20,
                    snap: false,
                }),
                phase: None,
            },
            LiveEdit::Compiled,
        ),
        (
            MachineEdit::Bsb {
                edit: Box::new(BsbEdit::MoveWidgets {
                    positions: vec![BsbPosition {
                        widget: "slider".into(),
                        x: 40,
                        y: 40,
                    }],
                }),
                phase: None,
            },
            LiveEdit::Compiled,
        ),
    ];
    for field in [
        MachineTextField::Code,
        MachineTextField::NoteText,
        MachineTextField::CommandLine,
        MachineTextField::InstrumentText,
        MachineTextField::AlwaysOn,
        MachineTextField::GlobalOrc,
        MachineTextField::GlobalSco,
    ] {
        // Half-typed code is as acceptable as any other.
        cases.push((text(field, "if ("), LiveEdit::Compiled));
    }
    for (edit, kind) in cases {
        let mut doc = load(&layer(&machine(VOICE)));
        let key = machines(&doc).remove(0);
        let plan = plan(&doc);
        let before = plan.running_state(&doc).unwrap();
        let change = machine_edit(&mut doc, &key, edit.clone());
        assert_eq!(change.inverse.live_edit(), Some(kind), "{edit:?}");
        let update = update(&plan, &before, &doc);
        assert!(
            update.values.is_empty() && update.gates.is_none(),
            "{edit:?}"
        );
        let after = plan.running_state(&doc).unwrap();
        assert!(before.automation_updates_to(&after).unwrap().is_empty());
        // A loop repeats the code it was given.
        let repeat = plan.restage(&[], None).unwrap();
        assert_eq!(repeat.playback.csd_text, plan.playback.csd_text);
    }
}

#[test]
fn a_knob_turned_beneath_a_curve_the_pass_refused_is_written_on_release() {
    let mut doc = load(&layer(&machine(VOICE)));
    let key = machines(&doc).remove(0);
    let plan = plan(&doc);
    let channel = channels(&plan, &key).remove(0);
    let line = [(0., 0.), (0.5, 0.5), (1., 1.)];
    let start = plan.running_state(&doc).unwrap();
    machine_edit(&mut doc, &key, curve(true, &line));
    let enabled = plan.running_state(&doc).unwrap();
    let held = start.advance_to(&enabled).unwrap().1;

    // At a point the curve already has, only the knob's own value moves.
    machine_edit(
        &mut doc,
        &key,
        MachineEdit::Bsb {
            edit: Box::new(BsbEdit::SetValue {
                widget: "slider".into(),
                value: 0.5,
            }),
            phase: Some(0.5),
        },
    );
    let turned = plan.running_state(&doc).unwrap();
    assert!(enabled.changed_automation_ids(&turned).unwrap().is_empty());
    assert_eq!(
        enabled.update_to(&turned).unwrap().curved,
        std::slice::from_ref(&channel)
    );
    let (silent, held) = held.advance_to(&turned).unwrap();
    assert!(silent.values.is_empty() && silent.deferred.is_none());

    machine_edit(&mut doc, &key, curve(false, &line));
    let released = plan.running_state(&doc).unwrap();
    let (release, _) = held.advance_to(&released).unwrap();
    assert_eq!(writes(&release), [(channel.as_str(), 0.5)]);
}

#[test]
fn a_curve_that_would_not_compile_is_not_promised_to_the_next_play() {
    let xml = layer(&machine(Voice {
        output: "BOTH",
        ..VOICE
    }))
    // Curves can't be placed beneath a layer's note processor.
    .replace(
        "</soundLayer>",
        r#"<noteProcessorChain><noteProcessor type="blue.noteProcessor.AddProcessor">
        <pfield>2</pfield><value>0</value></noteProcessor></noteProcessorChain></soundLayer>"#,
    );
    let mut doc = load(&xml);
    let key = machines(&doc).remove(0);
    let plan = plan(&doc);
    let before = plan.running_state(&doc).unwrap();
    machine_edit(&mut doc, &key, curve(true, &[(0., 0.), (1., 1.)]));
    assert!(doc.to_realtime_engine_plan().is_err());
    let error = before
        .automation_updates_to(&plan.running_state(&doc).unwrap())
        .unwrap_err();
    assert!(
        matches!(error, LiveControlError::UnplayableCurve(_)),
        "{error:?}"
    );
}

/// A host sees only the text of notes. Their Machine still cuts them to the
/// render range and keeps them from the Track's instrument.
#[test]
fn a_python_processor_keeps_the_marks_of_machine_notes() {
    let processor = r#"<noteProcessorChain><noteProcessor type="blue.noteProcessor.PythonProcessor">
        <code>pass</code></noteProcessor></noteProcessorChain>"#;
    let track = |chain: &str| {
        let voice = machine(Voice {
            output: "BOTH",
            ..VOICE
        });
        let group = format!(
            r#"<trackLayerGroup uniqueId="tracks"><tracks><track uniqueId="target">
            <instrument type="blue.orchestra.GenericInstrument"><name>Track Voice</name>
            <instrumentText>prints "track voice"</instrumentText></instrument>
            <soundObject type="PolyObject"><subjectiveDuration>2</subjectiveDuration>
            <timeBehavior>2</timeBehavior><soundLayer>{chain}{voice}</soundLayer></soundObject>
            </track></tracks></trackLayerGroup></score>"#
        );
        let mut xml = SINE.to_owned();
        let end = SINE.rfind("</score>").unwrap();
        xml.replace_range(end..end + "</score>".len(), &group);
        xml.replace(
            "</blueData>",
            "<renderStartTime>0.5</renderStartTime><renderEndTime>1.5</renderEndTime></blueData>",
        )
    };
    let mut calls = 0;
    let mut same = |request| {
        let HostRequest::PythonProcessor { notes, .. } = request else {
            panic!("unexpected host request");
        };
        calls += 1;
        Ok(HostReply::Notes { notes })
    };
    let mut compile = |xml: String| {
        load(&xml)
            .compile_with_host_options(false, true, &mut same)
            .unwrap()
    };
    let processed = compile(track(processor));
    assert_eq!(processed, compile(track("")));
    assert!(processed.contains("kGain = "), "{processed}");
    assert_eq!(calls, 1);
}
