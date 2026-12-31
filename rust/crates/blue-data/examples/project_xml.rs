//! Batch test host. Identical load/edit/reload operations run against the JS bindings.
mod arrangement_exercise;
mod mixer_exercise;
mod project_opcode_exercise;
mod structure_authoring;
use arrangement_exercise::{ArrangementStep, exercise_arrangement};
use mixer_exercise::{MixerStep, exercise_mixer};
use project_opcode_exercise::{ProjectOpcodeStep, exercise_project_opcodes};
use structure_authoring::{AuthoringStep, exercise_authoring};

use blue_data::project::{
    AutomationEdit, AutomationRangeLine, AutomationRangeRow, AutomationRangeTransform,
    AutomationScaleEdge, ChangeKind, ClipsEdit, ClipsPlacementRequest, CsdOptions, EditError,
    InstrumentEdit, LayerEdit, MarkerEdit, MarkerPatch, MarkerState, ObjectPropertiesKind,
    ObjectPropertyEdit, PatternGridEdit, PianoRollEdit, PianoRollTarget, PlacementEdit,
    ProjectDocument, ProjectEdit, ProjectOperation, ScheduledScore, ScoreTimingEdit,
    SelectionChange, SelectionEdit, SelectionMove, SelectionTransform, StructureEdit,
    StructurePatch,
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Compile {
    Both,
    InvalidEdit,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum GridStep {
    Edit(ClipsEdit),
    Place { place: ClipsPlacementRequest },
}

#[derive(Deserialize)]
struct Case {
    name: String,
    xml: String,
    prefix: String,
    edit: ProjectEdit,
    #[serde(rename = "instrumentText")]
    instrument_text: Option<String>,
    #[serde(default)]
    nested: bool,
    #[serde(default)]
    timeline: bool,
    compile: Option<Compile>,
    #[serde(default)]
    playback: bool,
    #[serde(default)]
    runtime: bool,
    #[serde(rename = "scheduledScoreMoves")]
    scheduled_score_moves: Option<Vec<f64>>,
    #[serde(default, rename = "scheduledScoreFallback")]
    scheduled_score_fallback: bool,
    #[serde(default, rename = "launcher")]
    launcher: bool,
    #[serde(default, rename = "launcherScore")]
    launcher_score: bool,
    /// The launcher runs a JavaScript object here, which this reader answers
    /// the way the object's code does.
    #[serde(default, rename = "launcherScript")]
    launcher_script: bool,
    #[serde(rename = "preparedTrackMedia")]
    prepared_track_media: Option<blue_data::project::HostReply>,
    #[serde(default, rename = "requiresHost")]
    requires_host: bool,
    #[serde(rename = "markerEdits")]
    marker_edits: Option<Vec<MarkerEdit>>,
    #[serde(rename = "placementEdits")]
    placement_edits: Option<Vec<PlacementEdit>>,
    #[serde(rename = "structureStart")]
    structure_start: Option<f64>,
    #[serde(rename = "authoringSteps")]
    authoring_steps: Option<Vec<AuthoringStep>>,
    #[serde(rename = "layerSteps")]
    layer_steps: Option<Vec<LayerStep>>,
    #[serde(rename = "selectionCase")]
    selection_case: Option<SelectionCase>,
    #[serde(rename = "objectPropertySteps")]
    object_property_steps: Option<Vec<ObjectPropertyStep>>,
    #[serde(rename = "patternGridSteps")]
    pattern_grid_steps: Option<Vec<PatternGridStep>>,
    #[serde(rename = "patternSourceRow")]
    pattern_source_row: Option<usize>,
    #[serde(rename = "clipRollMove")]
    clip_roll_move: Option<PianoRollEdit>,
    #[serde(rename = "pianoRollSteps")]
    piano_roll_steps: Option<Vec<PianoRollStep>>,
    #[serde(rename = "arrangementSteps")]
    arrangement_steps: Option<Vec<ArrangementStep>>,
    #[serde(rename = "mixerSteps")]
    mixer_steps: Option<Vec<MixerStep>>,
    #[serde(rename = "projectProperties")]
    project_properties: Option<blue_data::project::ProjectPropertiesEdit>,
    #[serde(rename = "scratchPadEdits")]
    scratch_pad_edits: Option<Vec<blue_data::project::ScratchPadEdit>>,
    #[serde(rename = "blueLiveCase")]
    blue_live_case: Option<BlueLiveCase>,
    #[serde(rename = "midiInputSteps")]
    midi_input_steps: Option<Vec<blue_data::project::MidiInputEdit>>,
    #[serde(rename = "clipsSteps")]
    clips_steps: Option<Vec<GridStep>>,
    #[serde(rename = "scoreTimingSteps")]
    score_timing_steps: Option<Vec<ScoreTimingEdit>>,
    #[serde(rename = "projectCode")]
    project_code: Option<Vec<(blue_data::project::ProjectCodeField, String)>>,
    #[serde(rename = "projectOpcodeSteps")]
    project_opcode_steps: Option<Vec<ProjectOpcodeStep>>,
    #[serde(default)]
    meters: bool,
    #[serde(default)]
    automation: bool,
    #[serde(default, rename = "automationPointSteps")]
    automation_point_steps: Vec<Value>,
    #[serde(default, rename = "automationJoint")]
    automation_joint: bool,
    #[serde(rename = "automationPlayback")]
    automation_playback: Option<AutomationPlaybackCase>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct BlueLiveCase {
    selected_id: String,
    edits: Vec<blue_data::project::BlueLiveEdit>,
    roll_move: Option<LiveRollMove>,
    pattern_edit: Option<LivePatternEdit>,
    audio_repair: Option<blue_data::project::AudioRepairReplacement>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LivePatternEdit {
    slot: blue_data::project::BlueLiveSlot,
    op: blue_data::project::PatternGridEdit,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LiveRollMove {
    slot: blue_data::project::BlueLiveSlot,
    op: PianoRollEdit,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AutomationPlaybackCase {
    sample_times: Vec<f64>,
}

#[derive(Deserialize)]
struct LayerStep {
    path: Vec<usize>,
    op: Option<Value>,
    /// An edit of the Track instrument's code and comment.
    code: Option<[String; 2]>,
    rejected: bool,
}

#[derive(Deserialize)]
struct ObjectPropertyStep {
    index: usize,
    op: ObjectPropertyEdit,
    rejected: bool,
}

#[derive(Deserialize)]
struct PatternGridStep {
    op: PatternGridEdit,
    invalid: Option<InvalidPatternGridEdit>,
    changes: Option<PatternGridChanges>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum PatternGridChanges {
    Xml,
    Csd,
    Position,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum InvalidPatternGridEdit {
    Dimension,
    Row,
    Step,
    Text,
}

#[derive(Deserialize)]
struct PianoRollStep {
    op: PianoRollEdit,
    invalid: Option<InvalidPianoRollEdit>,
    copy: Option<PianoRollCopy>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PianoRollCopy {
    indices: Vec<usize>,
    start: f64,
    octave: i64,
    scale_degree: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum InvalidPianoRollEdit {
    Empty,
    Duplicate,
    Index,
    Pitch,
    Time,
    Start,
    Duration,
    FieldDefault,
    FieldCount,
    DefinitionIndex,
    DefinitionName,
    DefinitionDuplicate,
    DefinitionContents,
    DefinitionReferenced,
    FieldValue,
    Template,
    PropertyText,
    TemplateCollision,
    ScaleCount,
    ScaleCents,
    ScaleRatio,
    ScaleInterval,
    BaseFrequency,
    PitchMethod,
    Transposition,
    SnapValue,
    TimeDisplay,
}

#[derive(Deserialize)]
struct SelectionCase {
    group: usize,
    row: usize,
    delta: Option<f64>,
    transform: Option<SelectionTransform>,
    replacement: Option<String>,
}

fn assert_blocked(doc: &ProjectDocument) {
    assert!(doc.to_csd().is_err());
    assert!(doc.to_disk_csd().is_err());
    assert!(doc.to_blue_live_csd().is_err());
    assert!(doc.to_realtime_playback_csd().is_err());
    assert!(doc.to_runtime_score_csd(false).is_err());
    assert!(doc.to_runtime_score_csd(true).is_err());
}

fn compile_pair(doc: &ProjectDocument, reject: bool, playback: bool, runtime: bool) -> Value {
    let xml = doc.project().unwrap().save_xml();
    let compile = || {
        let realtime = doc.to_csd();
        assert_eq!(doc.project().unwrap().save_xml(), xml);
        let disk = doc.to_disk_csd();
        assert_eq!(doc.project().unwrap().save_xml(), xml);
        if reject {
            assert!(realtime.is_err() && disk.is_err(), "accepted invalid note");
            json!({})
        } else {
            let mut out = json!({"toCSD":realtime.unwrap(),"toDiskCSD":disk.unwrap()});
            if playback {
                out["realtimePlayback"] = json!(doc.to_realtime_playback_csd().unwrap());
                out["blueLive"] = json!(doc.to_blue_live_csd().unwrap());
            }
            if runtime {
                out["scheduled"] = json!(doc.to_runtime_score_csd(false).unwrap());
                out["shared"] = json!(doc.to_runtime_score_csd(true).unwrap());
            }
            assert_eq!(doc.project().unwrap().save_xml(), xml);
            out
        }
    };
    let outputs = compile();
    assert_eq!(compile(), outputs, "unstable CSD");
    outputs
}

fn exercise_meters(doc: &mut ProjectDocument, name: &str, diagnostics: &Value) -> Value {
    let saved = doc.project().unwrap().save_xml();
    let render = |doc: &ProjectDocument, emit_metering| {
        let options = CsdOptions { emit_metering };
        let realtime = doc.to_csd_with_options(options).unwrap();
        let mut realtime_json = json!({"csdText": realtime.csd_text});
        if let Some(map) = realtime.meter_binding_map {
            realtime_json["meterBindingMap"] = json!(map);
        }
        let disk = doc.to_disk_csd_with_options(options).unwrap();
        assert_eq!(disk.csd_text, doc.to_disk_csd().unwrap(), "{name}");
        assert!(disk.meter_binding_map.is_none(), "{name}");
        let playback = doc.to_realtime_playback_csd_with_options(options).unwrap();
        let live = doc.to_blue_live_csd_with_options(options).unwrap();
        assert_eq!(doc.project().unwrap().save_xml(), saved, "{name}");
        json!({
            "realtime": realtime_json,
            "disk": {"csdText": disk.csd_text},
            "realtimePlayback": playback,
            "blueLive": live,
        })
    };
    let ordinary = render(doc, false);
    assert_eq!(
        ordinary,
        json!({
            "realtime": {"csdText": doc.to_csd().unwrap()},
            "disk": {"csdText": doc.to_disk_csd().unwrap()},
            "realtimePlayback": doc.to_realtime_playback_csd().unwrap(),
            "blueLive": doc.to_blue_live_csd().unwrap(),
        }),
        "{name}: explicit false changed default generation",
    );
    let metered = render(doc, true);
    assert_eq!(&reload(doc, &saved, name), diagnostics, "{name}");
    assert_eq!(render(doc, true), metered, "{name}: metered reload");
    assert_eq!(render(doc, false), ordinary, "{name}: ordinary reload");
    json!({"ordinary": ordinary, "metered": metered})
}

fn reload(doc: &mut ProjectDocument, xml: &str, name: &str) -> Value {
    let reload = doc.load_xml(xml, "saved.blue", "reload");
    assert!(reload.ok, "{}: {reload:?}", name);
    let project = doc.project().unwrap();
    assert_eq!(xml, project.save_xml(), "unstable save for {}", name);
    json!(reload.diagnostics)
}

fn marker_contents(state: &MarkerState) -> Value {
    let mut value = json!(state);
    let fields = value.as_object_mut().unwrap();
    fields.remove("document");
    fields.remove("revision");
    value
}

fn timeline(doc: &ProjectDocument) -> Value {
    json!({"groups": doc.score_timeline(), "targets": doc.score_targets()})
}

fn exercise_markers(
    doc: &mut ProjectDocument,
    edits: Vec<MarkerEdit>,
    prior_csd: &Value,
    diagnostics: &Value,
    name: &str,
) -> Value {
    let mut state = doc.marker_state().unwrap();
    let before = marker_contents(&state);
    let mut steps = Vec::new();
    for op in edits {
        let patch = MarkerPatch {
            document: state.document.clone(),
            revision: state.revision,
            op,
        };
        let changed = doc
            .submit(ProjectOperation::Marker(patch))
            .unwrap()
            .is_some();
        let next = doc.marker_state().unwrap();
        assert_eq!(next.document, state.document);
        assert_eq!(next.revision, state.revision + u32::from(changed));
        state = next;
        steps.push(json!({
            "changed": changed,
            "state": marker_contents(&state),
            "xml": doc.project().unwrap().save_xml(),
        }));
    }
    let csd = compile_pair(doc, false, false, false);
    assert_eq!(csd["toCSD"], prior_csd["toCSD"]);
    assert_eq!(csd["toDiskCSD"], prior_csd["toDiskCSD"]);
    let xml = doc.project().unwrap().save_xml();
    assert_eq!(&reload(doc, &xml, name), diagnostics);
    let reopened = marker_contents(&doc.marker_state().unwrap());
    assert_eq!(reopened, marker_contents(&state));
    assert_eq!(compile_pair(doc, false, false, false), csd);
    json!({ "before": before, "steps": steps, "csd": csd, "reopened": reopened })
}

fn exercise_placements(
    doc: &mut ProjectDocument,
    edits: Vec<PlacementEdit>,
    diagnostics: &Value,
    name: &str,
) -> Value {
    let targets = doc.score_targets();
    let target = &targets[1].id;
    let steps: Vec<_> = edits
        .into_iter()
        .map(|op| {
            let revision = doc.revision();
            let patch = doc.placement_patch(target.clone(), op);
            let changed = doc
                .submit(ProjectOperation::Placement(patch))
                .unwrap()
                .is_some();
            assert_eq!(doc.revision(), revision + u32::from(changed));
            assert_eq!(doc.score_targets(), targets);
            json!({
                "changed": changed,
                "xml": doc.project().unwrap().save_xml(),
                "csd": compile_pair(doc, false, false, false),
                "timeline": timeline(doc),
            })
        })
        .collect();
    let saved = doc.project().unwrap().save_xml();
    assert_eq!(&reload(doc, &saved, name), diagnostics);
    let reopened = json!({
        "csd": compile_pair(doc, false, false, false),
        "timeline": timeline(doc),
    });
    json!({ "steps": steps, "reopened": reopened })
}

/// Scripted instruments compile only with a language host.
fn scripted(xml: &str) -> bool {
    xml.contains("blue.orchestra.PythonInstrument")
        || xml.contains("blue.orchestra.JavaScriptInstrument")
}

fn layer_snapshot(doc: &ProjectDocument) -> Value {
    let xml = doc.project().unwrap().save_xml();
    let patterns: Vec<_> = doc
        .keyed_score_timeline()
        .into_iter()
        .filter_map(|group| {
            let length = group.pattern_beats_length?;
            let rows: Vec<_> = group
                .layers
                .into_iter()
                .map(|row| (row.active_steps, row.pattern_end_beat))
                .collect();
            Some((length, rows))
        })
        .collect();
    let csd = if scripted(&xml) {
        json!({})
    } else {
        compile_pair(doc, false, false, false)
    };
    json!({
        "layers": doc.score_layer_targets(),
        "patterns": patterns,
        "xml": xml,
        "csd": csd,
        "timeline": timeline(doc),
    })
}

fn exercise_layers(
    doc: &mut ProjectDocument,
    edits: Vec<LayerStep>,
    diagnostics: &Value,
    name: &str,
) -> Value {
    let before = layer_snapshot(doc);
    let layers = doc.score_layer_targets();
    let targets = doc.score_targets();
    let mut steps = Vec::new();
    for step in edits {
        let LayerStep {
            path,
            op,
            code,
            rejected,
        } = step;
        let row_id = |path: &[usize]| {
            layers
                .iter()
                .find(|layer| layer.path == path)
                .unwrap()
                .id
                .clone()
        };
        let id = match path.as_slice() {
            [group] => doc.keyed_score_timeline()[*group].key.to_opaque_id(),
            _ => row_id(&path),
        };
        let previous_state = doc.history_state();
        let mut check_replay = steps.is_empty();
        let operation = match (op, code) {
            (Some(mut op), None) => {
                let resolve = |path: &mut Value| {
                    let slots = serde_json::from_value::<Vec<usize>>(path.take()).unwrap();
                    *path = json!(row_id(&slots));
                };
                let field = if op["type"] == "setPatternCells" {
                    "layer"
                } else {
                    "target"
                };
                if let Some(updates) = op.get_mut("updates") {
                    for update in updates.as_array_mut().unwrap() {
                        resolve(&mut update[field]);
                    }
                }
                if let Some(rows) = op.get_mut("layers") {
                    for row in rows.as_array_mut().unwrap() {
                        resolve(row);
                    }
                }
                let edit: LayerEdit = serde_json::from_value(op).unwrap();
                check_replay |= matches!(
                    edit,
                    LayerEdit::SetHeights { .. }
                        | LayerEdit::ResetHeights { .. }
                        | LayerEdit::SetDefaultHeight { .. }
                        | LayerEdit::SetPatternCells { .. }
                        | LayerEdit::SetPatternBeatsLength { .. }
                );
                ProjectOperation::Layer(doc.layer_patch(id, edit))
            }
            (None, Some([text, comment])) => ProjectOperation::Text(doc.patch(
                None,
                ProjectEdit {
                    instrument: Some(InstrumentEdit {
                        target: id,
                        text,
                        comment: Some(comment),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            )),
            _ => panic!("a layer step is one edit"),
        };
        let revision = doc.revision();
        let previous = doc.project().unwrap().save_xml();
        let outcome = doc.submit(operation.clone());
        let changed = if rejected {
            assert!(outcome.is_err());
            false
        } else if let Some(change) = outcome.unwrap() {
            assert!(doc.submit(operation).is_err());
            assert_eq!(doc.revision(), revision + 1);
            if check_replay {
                let committed = layer_snapshot(doc);
                let redo = doc.replay(&change.inverse).unwrap();
                assert_eq!(doc.history_state(), previous_state);
                assert_eq!(doc.project().unwrap().save_xml(), previous);
                if steps.is_empty() {
                    assert_eq!(layer_snapshot(doc), before);
                }
                doc.replay(&redo.inverse).unwrap();
                assert_eq!(layer_snapshot(doc), committed);
                assert_eq!(doc.revision(), revision + 3);
            }
            true
        } else {
            false
        };
        if !changed {
            assert_eq!(doc.revision(), revision);
        }
        let mut snapshot = layer_snapshot(doc);
        assert_eq!(doc.history_state() != previous_state, changed);
        assert_eq!(snapshot["xml"] != previous, changed);
        assert_eq!(doc.score_targets(), targets);
        assert!(
            doc.score_layer_targets()
                .iter()
                .map(|layer| &layer.id)
                .eq(layers.iter().map(|layer| &layer.id))
        );
        snapshot["changed"] = json!(changed);
        steps.push(snapshot);
    }
    let saved = doc.project().unwrap().save_xml();
    assert_eq!(&reload(doc, &saved, name), diagnostics);
    json!({ "before": before, "steps": steps, "reopened": layer_snapshot(doc) })
}

fn selection_snapshot(doc: &ProjectDocument) -> Value {
    json!({
        "xml": doc.project().unwrap().save_xml(),
        "timeline": timeline(doc),
        "csd": compile_pair(doc, false, false, false),
    })
}

fn pattern_grid_snapshot(doc: &ProjectDocument, row: Option<&str>, target: &str) -> Value {
    let grid = match row {
        Some(row) => doc.pattern_source_grid(row, target),
        None => doc.pattern_grid(target),
    }
    .unwrap();
    assert_eq!(grid.id, target);
    let mut grid = json!(grid);
    grid.as_object_mut().unwrap().remove("id");
    json!({
        "grid": grid,
        "xml": doc.project().unwrap().save_xml(),
        "csd": compile_pair(doc, false, false, false),
    })
}

fn exercise_pattern_grid(
    doc: &mut ProjectDocument,
    edits: Vec<PatternGridStep>,
    source_row: Option<usize>,
    name: &str,
) -> Value {
    let address = |doc: &ProjectDocument| {
        let targets = doc.pattern_grid_targets();
        if let Some(index) = source_row {
            assert!(targets.is_empty());
            let groups = doc.keyed_score_timeline();
            let row = &groups[1].layers[index];
            let id = row.objects[0].key.to_opaque_id();
            assert!(doc.pattern_grid(&id).is_err());
            assert!(doc.object_properties(&id).is_err());
            (Some(row.key.to_opaque_id()), id)
        } else {
            let [target] = targets.as_slice() else {
                panic!("Expected one editable PatternObject");
            };
            assert_eq!(target.name, "Pattern C");
            assert!(matches!(
                doc.object_properties(&target.id).unwrap().kind,
                ObjectPropertiesKind::PatternObject
            ));
            (None, target.id.clone())
        }
    };
    let original = address(doc);
    let (row, id) = (&original.0, &original.1);
    let before = pattern_grid_snapshot(doc, row.as_deref(), id);
    let mut previous = before.clone();
    let mut last_patch = None;
    let mut steps = Vec::new();
    for PatternGridStep {
        op,
        invalid,
        changes,
    } in edits
    {
        let patch = match row {
            Some(row) => ProjectOperation::PatternSourceGrid(doc.pattern_source_grid_patch(
                row.clone(),
                id.clone(),
                op.clone(),
            )),
            None => ProjectOperation::PatternGrid(doc.pattern_grid_patch(id.clone(), op.clone())),
        };
        let revision = doc.revision();
        let history = doc.history_state();
        let result = doc.submit(patch.clone());
        let change = match invalid {
            Some(invalid) => {
                let expected = match invalid {
                    InvalidPatternGridEdit::Dimension => EditError::PatternGridDimension,
                    InvalidPatternGridEdit::Row => EditError::PatternGridRow,
                    InvalidPatternGridEdit::Step => EditError::PatternGridStep,
                    InvalidPatternGridEdit::Text => EditError::InvalidProjectText,
                };
                assert_eq!(result.unwrap_err(), expected);
                None
            }
            None => result.unwrap(),
        };
        let changed = change.is_some();
        let mut snapshot = pattern_grid_snapshot(doc, row.as_deref(), id);
        assert_eq!(changed, changes.is_some());
        assert_eq!(doc.revision(), revision + u32::from(changed));
        if matches!(changes, Some(PatternGridChanges::Position)) {
            assert!(matches!(op, PatternGridEdit::MoveRow { row, to } if row != to));
            assert_eq!(snapshot, previous);
        } else {
            assert_eq!(snapshot["xml"] != previous["xml"], changed);
        }
        if let Some(change) = change {
            if matches!(
                op,
                PatternGridEdit::AddRow {}
                    | PatternGridEdit::RemoveRow { .. }
                    | PatternGridEdit::MoveRow { .. }
            ) {
                assert!(
                    matches!(change.kind, ChangeKind::PatternRows { ref target, .. } if target == id)
                );
            } else {
                assert!(matches!(change.kind, ChangeKind::PatternGrid));
            }
            assert!(matches!(
                doc.submit(patch.clone()),
                Err(EditError::StaleRevision)
            ));
            let committed = doc.history_state();
            let redo = doc.replay(&change.inverse).unwrap();
            assert_eq!(doc.history_state(), history);
            assert_eq!(pattern_grid_snapshot(doc, row.as_deref(), id), previous);
            doc.replay(&redo.inverse).unwrap();
            assert_eq!(doc.history_state(), committed);
            assert_eq!(doc.revision(), revision + 3);
            assert_eq!(pattern_grid_snapshot(doc, row.as_deref(), id), snapshot);
        } else {
            assert_eq!(doc.history_state(), history);
            assert_eq!(snapshot, previous);
        }
        assert_eq!(address(doc), original);
        previous = snapshot.clone();
        snapshot["changed"] = json!(changed);
        steps.push(snapshot);
        last_patch = Some(patch);
    }

    let diagnostics = reload(doc, previous["xml"].as_str().unwrap(), name);
    let (reopened_row, reopened_id) = address(doc);
    assert_ne!(&reopened_id, id);
    assert!(doc.pattern_grid(id).is_err());
    if let Some(row) = row {
        assert!(doc.pattern_source_grid(row, id).is_err());
    }
    assert!(matches!(
        doc.submit(last_patch.unwrap()),
        Err(EditError::WrongDocument)
    ));
    let reopened = pattern_grid_snapshot(doc, reopened_row.as_deref(), &reopened_id);
    assert_eq!(reopened, previous);
    json!({ "before": before, "steps": steps, "reopened": reopened, "diagnostics": diagnostics })
}

fn piano_roll_snapshot(
    doc: &ProjectDocument,
    targets: &[PianoRollTarget],
    row: Option<&str>,
) -> Value {
    assert_eq!(targets.len(), if row.is_some() { 1 } else { 3 });
    let rolls = targets
        .iter()
        .zip([5.0, 0.0, 2.0])
        .map(|(target, start)| {
            let roll = if let Some(row) = row {
                doc.pattern_source_piano_roll(row, &target.id).unwrap()
            } else {
                let properties = doc.object_properties(&target.id).unwrap();
                assert!(matches!(properties.kind, ObjectPropertiesKind::PianoRoll));
                assert_eq!(target.name, "PianoRoll");
                assert_eq!(properties.start.beats, start);
                doc.piano_roll(&target.id).unwrap()
            };
            assert_eq!(roll.id, target.id);
            let mut projection = json!(roll);
            projection.as_object_mut().unwrap().remove("id");
            projection
        })
        .collect::<Vec<_>>();
    json!({
        "rolls": rolls,
        "xml": doc.project().unwrap().save_xml(),
        "csd": compile_pair(doc, false, false, false),
    })
}

fn exercise_clip_roll(doc: &mut ProjectDocument, op: PianoRollEdit, name: &str) -> Value {
    use blue_data::project::ClipsSlot;

    let first = ClipsSlot {
        scene_id: "first".into(),
        group_id: "group".into(),
        track_id: "music".into(),
    };
    let second = ClipsSlot {
        scene_id: "second".into(),
        ..first.clone()
    };
    let capture = |doc: &ProjectDocument| {
        let rolls = [(&first, "one"), (&second, "two")].map(|(slot, id)| {
            let roll = doc.clips_piano_roll(slot, id).unwrap();
            assert_eq!(roll.id, id);
            json!({"notes": roll.notes, "noteDetails": roll.note_details})
        });
        json!({
            "rolls": rolls,
            "xml": doc.project().unwrap().save_xml(),
            "launcher": doc.prepare_clip_score().unwrap().clips,
        })
    };
    let before = capture(doc);
    let history = doc.history_state();
    let revision = doc.revision();
    assert!(doc.clips_piano_roll(&first, "two").is_err());
    let wrong = doc.clips_piano_roll_patch(first.clone(), "two".into(), op.clone());
    assert!(doc.submit(ProjectOperation::ClipsPianoRoll(wrong)).is_err());
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), history);
    assert_eq!(capture(doc), before);

    let patch = ProjectOperation::ClipsPianoRoll(doc.clips_piano_roll_patch(
        second.clone(),
        "two".into(),
        op,
    ));
    let change = doc.submit(patch.clone()).unwrap().unwrap();
    assert!(matches!(change.kind, ChangeKind::Clips));
    assert_eq!(doc.revision(), revision + 1);
    let after = capture(doc);
    let committed = doc.history_state();
    assert_eq!(
        doc.submit(patch.clone()).unwrap_err(),
        EditError::StaleRevision
    );
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), history);
    assert_eq!(capture(doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.history_state(), committed);
    assert_eq!(capture(doc), after);

    let diagnostics = reload(doc, after["xml"].as_str().unwrap(), name);
    assert_eq!(doc.submit(patch).unwrap_err(), EditError::WrongDocument);
    let mut step = after;
    step["changed"] = json!(true);
    json!({"before": before, "steps": [step], "reopened": capture(doc), "diagnostics": diagnostics})
}

fn exercise_piano_roll(
    doc: &mut ProjectDocument,
    edits: Vec<PianoRollStep>,
    source_row: Option<usize>,
    name: &str,
) -> Value {
    let address = |doc: &ProjectDocument| {
        let Some(index) = source_row else {
            return (None, doc.piano_roll_targets());
        };
        let groups = doc.keyed_score_timeline();
        let row = &groups[1].layers[index];
        let id = row.objects[0].key.to_opaque_id();
        assert!(doc.piano_roll(&id).is_err());
        let sibling = groups[1].layers[0].key.to_opaque_id();
        assert!(doc.pattern_source_piano_roll(&sibling, &id).is_err());
        let targets = vec![PianoRollTarget {
            id,
            name: row.objects[0].name.clone(),
        }];
        (Some(row.key.to_opaque_id()), targets)
    };
    let (row, targets) = address(doc);
    let capture = |doc: &ProjectDocument| piano_roll_snapshot(doc, &targets, row.as_deref());
    let id = &targets[0].id;
    let saved_history = doc.history_state();
    let before = capture(doc);
    if row.is_some() {
        let sibling = doc.keyed_score_timeline()[1].layers[0].key.to_opaque_id();
        let wrong = doc.pattern_source_piano_roll_patch(sibling, id.clone(), edits[0].op.clone());
        assert_eq!(
            doc.submit(ProjectOperation::PatternSourcePianoRoll(wrong))
                .unwrap_err(),
            EditError::UnsupportedPatternGridTarget
        );
        assert_eq!(doc.revision(), 0);
        assert_eq!(doc.history_state(), saved_history);
        assert_eq!(capture(doc), before);
    }
    let mut previous = before.clone();
    let mut last_patch = None;
    let mut steps = Vec::new();
    for PianoRollStep { op, invalid, copy } in edits {
        if let Some(copy) = copy {
            let (clipboard, roll) = match &row {
                Some(row) => (
                    doc.copy_pattern_source_piano_notes(row, id, &copy.indices)
                        .unwrap(),
                    doc.pattern_source_piano_roll(row, id).unwrap(),
                ),
                None => (
                    doc.copy_piano_notes(id, &copy.indices).unwrap(),
                    doc.piano_roll(id).unwrap(),
                ),
            };
            let copied_edit = clipboard
                .paste_at(&roll, copy.start, copy.octave, copy.scale_degree)
                .unwrap();
            assert_eq!(copied_edit, op, "native copy/paste differs from {name}");
        }
        let patch = match &row {
            Some(row) => ProjectOperation::PatternSourcePianoRoll(
                doc.pattern_source_piano_roll_patch(row.clone(), id.clone(), op),
            ),
            None => ProjectOperation::PianoRoll(doc.piano_roll_patch(id.clone(), op)),
        };
        let revision = doc.revision();
        let history = doc.history_state();
        let result = doc.submit(patch.clone());
        let change = match invalid {
            Some(invalid) => {
                let expected = match invalid {
                    InvalidPianoRollEdit::Empty => EditError::EmptyPianoNoteSelection,
                    InvalidPianoRollEdit::Duplicate => EditError::DuplicatePianoNoteIndex,
                    InvalidPianoRollEdit::Index => EditError::PianoNoteIndex,
                    InvalidPianoRollEdit::Pitch => EditError::InvalidPianoNotePitch,
                    InvalidPianoRollEdit::Time => EditError::InvalidPianoNoteTime,
                    InvalidPianoRollEdit::Start => EditError::InvalidPianoNoteStart,
                    InvalidPianoRollEdit::FieldDefault => EditError::InvalidPianoNoteFieldDefault,
                    InvalidPianoRollEdit::FieldCount => EditError::PianoNoteFieldCount,
                    InvalidPianoRollEdit::DefinitionIndex => EditError::PianoFieldIndex,
                    InvalidPianoRollEdit::DefinitionName => EditError::InvalidPianoFieldName,
                    InvalidPianoRollEdit::DefinitionDuplicate => EditError::DuplicatePianoFieldName,
                    InvalidPianoRollEdit::DefinitionContents => {
                        EditError::InvalidPianoFieldDefinition
                    }
                    InvalidPianoRollEdit::DefinitionReferenced => {
                        EditError::PianoFieldTemplateReference
                    }
                    InvalidPianoRollEdit::FieldValue => EditError::InvalidPianoNoteFieldValue,
                    InvalidPianoRollEdit::Template => EditError::InvalidPianoNoteTemplate,
                    InvalidPianoRollEdit::Duration => EditError::InvalidPianoNoteDuration,
                    InvalidPianoRollEdit::PropertyText => EditError::InvalidProjectText,
                    InvalidPianoRollEdit::TemplateCollision => {
                        EditError::PianoNoteTemplateCollision
                    }
                    InvalidPianoRollEdit::ScaleCount => EditError::InvalidScalaIntervalCount,
                    InvalidPianoRollEdit::ScaleCents => EditError::InvalidScalaCents,
                    InvalidPianoRollEdit::ScaleRatio => EditError::InvalidScalaRatio,
                    InvalidPianoRollEdit::ScaleInterval => EditError::InvalidScalaInterval,
                    InvalidPianoRollEdit::BaseFrequency => EditError::InvalidPianoRollBaseFrequency,
                    InvalidPianoRollEdit::PitchMethod => EditError::InvalidPianoRollPitchMethod,
                    InvalidPianoRollEdit::Transposition => EditError::InvalidPianoRollTransposition,
                    InvalidPianoRollEdit::SnapValue => EditError::UnknownPianoRollSnapValue,
                    InvalidPianoRollEdit::TimeDisplay => EditError::UnknownPianoRollTimeDisplay,
                };
                assert_eq!(result.unwrap_err(), expected);
                None
            }
            None => result.unwrap(),
        };
        let changed = change.is_some();
        let mut snapshot = capture(doc);
        assert_eq!(doc.revision(), revision + u32::from(changed));
        assert_eq!(snapshot["xml"] != previous["xml"], changed);
        if let Some(change) = change {
            assert!(matches!(change.kind, ChangeKind::PianoRoll));
            assert_ne!(doc.history_state(), saved_history);
            assert_eq!(
                doc.submit(patch.clone()).unwrap_err(),
                EditError::StaleRevision
            );
            let committed = doc.history_state();
            let redo = doc.replay(&change.inverse).unwrap();
            assert_eq!(doc.history_state(), history);
            assert_eq!(capture(doc), previous);
            doc.replay(&redo.inverse).unwrap();
            assert_eq!(doc.history_state(), committed);
            assert_eq!(doc.revision(), revision + 3);
            assert_eq!(capture(doc), snapshot);
        } else {
            assert_eq!(doc.history_state(), history);
            assert_eq!(snapshot, previous);
        }
        let (current_row, current_targets) = address(doc);
        assert_eq!(current_row, row);
        assert_eq!(current_targets, targets);
        previous = snapshot.clone();
        snapshot["changed"] = json!(changed);
        steps.push(snapshot);
        last_patch = Some(patch);
    }

    let diagnostics = reload(doc, previous["xml"].as_str().unwrap(), name);
    assert_ne!(doc.history_state(), saved_history);
    assert_eq!(doc.revision(), 0);
    let (reopened_row, reopened_targets) = address(doc);
    if let Some(row) = row {
        assert!(doc.pattern_source_piano_roll(&row, id).is_err());
    }
    for target in targets {
        assert!(
            reopened_targets
                .iter()
                .all(|reopened| reopened.id != target.id)
        );
        assert!(doc.piano_roll(&target.id).is_err());
    }
    assert_eq!(
        doc.submit(last_patch.unwrap()).unwrap_err(),
        EditError::WrongDocument
    );
    let reopened = piano_roll_snapshot(doc, &reopened_targets, reopened_row.as_deref());
    assert_eq!(reopened, previous);
    json!({ "before": before, "steps": steps, "reopened": reopened, "diagnostics": diagnostics })
}

fn object_properties_snapshot(doc: &ProjectDocument) -> Value {
    let mut objects = json!(doc.object_properties_targets());
    for object in objects.as_array_mut().unwrap() {
        object.as_object_mut().unwrap().remove("id");
    }
    json!({
        "objects": objects,
        "xml": doc.project().unwrap().save_xml(),
        "timeline": timeline(doc),
        "csd": compile_pair(doc, false, false, false),
    })
}

fn exercise_object_properties(
    doc: &mut ProjectDocument,
    edits: Vec<ObjectPropertyStep>,
    diagnostics: &Value,
    name: &str,
) -> Value {
    let before = object_properties_snapshot(doc);
    let objects = doc.object_properties_targets();
    let ids: Vec<_> = objects.iter().map(|object| object.id.as_str()).collect();
    assert!(doc.object_properties("missing").is_err());
    let mut previous = before.clone();
    let mut steps = Vec::new();
    let mut last_patch = None;
    for ObjectPropertyStep {
        index,
        op,
        rejected,
    } in edits
    {
        let patch = doc.object_properties_patch(ids[index].to_owned(), op);
        let revision = doc.revision();
        let state = doc.history_state();
        let outcome = doc.submit(ProjectOperation::ObjectProperties(patch.clone()));
        let change = if rejected {
            assert!(outcome.is_err());
            None
        } else {
            outcome.unwrap()
        };
        let changed = change.is_some();
        let mut snapshot = object_properties_snapshot(doc);
        assert_eq!(snapshot["xml"] != previous["xml"], changed);
        assert_eq!(doc.revision(), revision + u32::from(changed));
        if let Some(change) = change {
            assert!(matches!(
                doc.submit(ProjectOperation::ObjectProperties(patch.clone())),
                Err(EditError::StaleRevision)
            ));
            let committed_state = doc.history_state();
            let redo = doc.replay(&change.inverse).unwrap();
            assert_eq!(doc.history_state(), state);
            assert_eq!(object_properties_snapshot(doc), previous);
            doc.replay(&redo.inverse).unwrap();
            assert_eq!(doc.history_state(), committed_state);
            assert_eq!(doc.revision(), revision + 3);
            assert_eq!(object_properties_snapshot(doc), snapshot);
        } else {
            assert_eq!(doc.history_state(), state);
            assert_eq!(snapshot, previous);
        }
        let updated = doc.object_properties_targets();
        assert!(
            updated
                .iter()
                .map(|object| object.id.as_str())
                .eq(ids.iter().copied())
        );
        assert_eq!(
            json!(doc.object_properties(ids[index]).unwrap()),
            json!(updated[index])
        );
        previous = snapshot.clone();
        snapshot["changed"] = json!(changed);
        steps.push(snapshot);
        last_patch = Some(patch);
    }
    let saved = doc.project().unwrap().save_xml();
    assert_eq!(&reload(doc, &saved, name), diagnostics);
    assert!(matches!(
        doc.submit(ProjectOperation::ObjectProperties(last_patch.unwrap())),
        Err(EditError::WrongDocument)
    ));
    for id in ids {
        assert!(doc.object_properties(id).is_err());
    }
    let reopened = object_properties_snapshot(doc);
    // Timeline text targets are document-local. The differential check
    // compares them against the TypeScript timeline by position after reload.
    for field in ["objects", "xml", "csd"] {
        assert_eq!(reopened[field], previous[field], "reloaded {field}");
    }
    json!({ "before": before, "steps": steps, "reopened": reopened })
}

fn commit_selection(doc: &mut ProjectDocument, op: SelectionEdit) -> SelectionChange {
    let previous = selection_snapshot(doc);
    let revision = doc.revision();
    let patch = doc.selection_patch(op);
    let change = doc
        .submit(ProjectOperation::Selection(patch.clone()))
        .unwrap()
        .unwrap();
    let ChangeKind::Selection(selection) = change.kind else {
        panic!("expected a selection change");
    };
    assert_eq!(doc.revision(), revision + 1);
    let committed = selection_snapshot(doc);
    assert_ne!(committed["xml"], previous["xml"]);
    assert!(matches!(
        doc.submit(ProjectOperation::Selection(patch)),
        Err(EditError::StaleRevision)
    ));
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(selection_snapshot(doc), previous);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(selection_snapshot(doc), committed);
    assert_eq!(doc.revision(), revision + 3);
    selection
}

fn exercise_selection(
    doc: &mut ProjectDocument,
    SelectionCase {
        group,
        row,
        delta,
        transform,
        replacement,
    }: SelectionCase,
    diagnostics: &Value,
    name: &str,
) -> Value {
    let before = selection_snapshot(doc);
    if transform.is_some() || replacement.is_some() {
        let initial = doc.keyed_score_timeline();
        let track = &initial[group].layers[row];
        let object = track.objects[0].target.clone().unwrap();
        let clip = track.clips[0].key.to_opaque_id();
        let other = initial[0].layers[0].objects[0].target.clone().unwrap();
        let selection = |targets| match &replacement {
            Some(xml) => SelectionEdit::ReplaceTrackAudio {
                targets,
                xml: xml.clone(),
            },
            None => SelectionEdit::Transform {
                targets,
                transform: transform.unwrap(),
            },
        };
        let revision = doc.revision();
        for targets in [
            vec![clip.clone(), clip.clone()],
            vec![object.clone(), clip.clone(), other],
        ] {
            let patch = doc.selection_patch(selection(targets));
            assert!(doc.submit(ProjectOperation::Selection(patch)).is_err());
        }
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.keyed_score_timeline(), initial);
        assert_eq!(selection_snapshot(doc), before);
        let targets = if replacement.is_some() {
            vec![clip.clone()]
        } else {
            vec![clip.clone(), object.clone()]
        };
        let change = commit_selection(doc, selection(targets));
        let updated = doc.keyed_score_timeline();
        let moved = &updated[group].layers[row];
        assert_eq!(moved.objects[0].target.as_ref(), Some(&object));
        let key = moved.clips[0].key.to_opaque_id();
        if replacement.is_some() {
            assert_ne!(key, clip);
            assert_eq!(change, SelectionChange::Added { targets: vec![key] });
            assert_eq!(moved.clips[1].key, track.clips[1].key);
        } else {
            assert_eq!(key, clip);
        }
        assert_eq!(moved.clips[0].slot, track.clips[0].slot);
        let snapshot = |doc: &ProjectDocument| {
            let rows = doc.keyed_score_timeline();
            let item = &rows[group].layers[row].clips[0];
            let mut result = selection_snapshot(doc);
            result["clip"] = json!({
                "startBeat": item.start_beat,
                "durationBeats": item.duration_beats,
            });
            result
        };
        let arranged = snapshot(doc);
        let saved = doc.project().unwrap().save_xml();
        assert_eq!(&reload(doc, &saved, name), diagnostics);
        return json!({ "before": before, "arranged": arranged, "reopened": snapshot(doc) });
    }
    let layers = doc.editable_score_layers();
    let layer = |row| {
        layers
            .iter()
            .find(|layer| layer.path == [group, row])
            .unwrap()
            .id
            .clone()
    };
    let initial = doc.score_timeline();
    let target = |row: usize| {
        initial[group].layers[row].objects[0]
            .target
            .clone()
            .unwrap()
    };
    let targets = vec![target(row), target(row + 1)];
    let moves = |offset| {
        targets
            .iter()
            .enumerate()
            .map(|(index, target)| SelectionMove {
                target: target.clone(),
                layer: layer(row + index + offset),
            })
            .collect()
    };

    let revision = doc.revision();
    let state = doc.history_state();
    let invalid = doc.selection_patch(SelectionEdit::Remove {
        targets: vec![targets[0].clone(), "missing".into()],
    });
    assert!(doc.submit(ProjectOperation::Selection(invalid)).is_err());
    let no_op = doc.selection_patch(SelectionEdit::Move {
        moves: moves(0),
        delta: 0.0,
    });
    assert!(
        doc.submit(ProjectOperation::Selection(no_op))
            .unwrap()
            .is_none()
    );
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), state);
    assert_eq!(selection_snapshot(doc), before);

    assert_eq!(
        commit_selection(
            doc,
            SelectionEdit::Move {
                moves: moves(1),
                delta: delta.unwrap_or(2.0)
            }
        ),
        SelectionChange::Moved {
            targets: targets.clone()
        },
    );
    let moved = selection_snapshot(doc);
    for (index, target) in targets.iter().enumerate() {
        let timeline = doc.score_timeline();
        let destination = &timeline[group].layers[row + 1 + index];
        assert_eq!(
            destination.objects.last().unwrap().target.as_ref(),
            Some(target)
        );
    }

    let revision = doc.revision();
    let state = doc.history_state();
    let clipboard = doc.copy_score_selection(&targets).unwrap();
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), state);
    assert_eq!(selection_snapshot(doc), moved);
    assert_eq!(
        commit_selection(
            doc,
            SelectionEdit::Remove {
                targets: targets.clone()
            }
        ),
        SelectionChange::Removed {
            targets: targets.clone()
        },
    );
    let cut = selection_snapshot(doc);
    assert!(!doc.score_targets().iter().any(|t| targets.contains(&t.id)));

    let revision = doc.revision();
    let invalid = doc.selection_patch(SelectionEdit::Paste {
        clipboard: clipboard.clone(),
        layer: layer(row + 2),
        start: 8.0,
    });
    assert!(doc.submit(ProjectOperation::Selection(invalid)).is_err());
    assert_eq!(doc.revision(), revision);
    assert_eq!(selection_snapshot(doc), cut);

    let SelectionChange::Added {
        targets: pasted_ids,
    } = commit_selection(
        doc,
        SelectionEdit::Paste {
            clipboard,
            layer: layer(row),
            start: 8.0,
        },
    )
    else {
        panic!("paste did not add phrases");
    };
    assert_eq!(pasted_ids.len(), targets.len());
    assert!(pasted_ids.iter().all(|id| !targets.contains(id)));
    let timeline = doc.score_timeline();
    for (index, id) in pasted_ids.iter().enumerate() {
        assert_eq!(
            timeline[group].layers[row + index]
                .objects
                .last()
                .unwrap()
                .target
                .as_ref(),
            Some(id)
        );
    }
    let pasted = selection_snapshot(doc);
    let saved = doc.project().unwrap().save_xml();
    assert_eq!(&reload(doc, &saved, name), diagnostics);
    json!({ "before": before, "moved": moved, "cut": cut, "pasted": pasted, "reopened": selection_snapshot(doc) })
}

fn submit_structure(doc: &mut ProjectDocument, op: StructureEdit) {
    let base = doc.patch(None, ProjectEdit::default());
    let patch = StructurePatch {
        document: base.document,
        revision: base.revision,
        op,
    };
    assert!(
        doc.submit(ProjectOperation::Structure(patch))
            .unwrap()
            .is_some()
    );
    assert_eq!(doc.revision(), base.revision + 1);
}

fn structure_snapshot(doc: &ProjectDocument) -> Value {
    json!({
        "layers": doc.editable_score_layers(),
        "xml": doc.project().unwrap().save_xml(),
        "csd": compile_pair(doc, false, false, false),
        "timeline": timeline(doc),
    })
}

fn exercise_structure(
    doc: &mut ProjectDocument,
    start: f64,
    diagnostics: &Value,
    name: &str,
) -> Value {
    let layers = doc.editable_score_layers();
    let layer = layers.iter().find(|layer| layer.path == [0, 1]).unwrap();
    let original = doc.score_targets();
    submit_structure(
        doc,
        StructureEdit::Create {
            layer: layer.id.clone(),
            start,
        },
    );
    let with_source = doc.score_targets();
    assert_eq!(&with_source[..1], original.as_slice());
    let source = &with_source[1].id;
    let created = structure_snapshot(doc);

    submit_structure(
        doc,
        StructureEdit::Duplicate {
            target: source.clone(),
        },
    );
    let with_copy = doc.score_targets();
    assert_eq!(&with_copy[..2], with_source.as_slice());
    let copy = &with_copy[2].id;
    assert_ne!(source, copy);
    let duplicated = structure_snapshot(doc);

    let patch = doc.patch(
        Some(copy.clone()),
        ProjectEdit {
            score_text: Some("i1 0 2 550 0.2".into()),
            ..ProjectEdit::default()
        },
    );
    doc.apply_patch(patch).unwrap();
    assert_eq!(&doc.score_targets()[..2], with_source.as_slice());
    let edited = structure_snapshot(doc);

    submit_structure(
        doc,
        StructureEdit::Delete {
            target: source.clone(),
        },
    );
    let remaining = doc.score_targets();
    assert_eq!(&remaining[..1], original.as_slice());
    assert_eq!(&remaining[1].id, copy);
    let deleted = structure_snapshot(doc);
    let saved = doc.project().unwrap().save_xml();
    assert_eq!(&reload(doc, &saved, name), diagnostics);
    let reopened = structure_snapshot(doc);
    json!({
        "created": created, "duplicated": duplicated, "edited": edited,
        "deleted": deleted, "reopened": reopened,
    })
}

fn automation_playback_state(doc: &ProjectDocument, times: &[f64]) -> Value {
    let plan = doc.to_realtime_engine_plan();
    let snapshot = doc.automation_snapshot();
    let authored = snapshot
        .parameters
        .iter()
        .find(|p| p.id == "study-gain")
        .unwrap();
    let profile = |playback: &blue_data::project::RenderCsdResult| {
        json!({
            "csd": playback.csd_text,
            "profile": playback.parameters.iter().find(|p| p.unique_id == "study-gain").unwrap(),
            "resolution": authored.resolution,
        })
    };
    match plan {
        Ok(plan) => {
            let mut state = profile(&plan.playback);
            let control = plan
                .controls
                .iter()
                .find(|c| c.parameter_id == "study-gain")
                .unwrap();
            // Reopening creates a new owner namespace. Check the binding in each pass.
            state["ownerMatches"] = json!(control.owner == authored.owner);
            let mut portable_control = json!(control);
            portable_control.as_object_mut().unwrap().remove("owner");
            state["control"] = portable_control;
            state["beats"] = json!(
                times
                    .iter()
                    .map(|&time| plan.playhead(time))
                    .collect::<Vec<_>>()
            );
            let transport = doc.transport().unwrap();
            state["transportBeats"] = json!(
                times
                    .iter()
                    .map(|&time| transport.playhead(time))
                    .collect::<Vec<_>>()
            );
            state
        }
        Err(error) => {
            let mut state = profile(&doc.to_realtime_playback_csd().unwrap());
            state["error"] = json!(error.to_string());
            state
        }
    }
}

fn scheduled_score_summary(plan: &ScheduledScore) -> Value {
    let split = plan
        .startup_dependency_signature
        .rsplit_once("\n<ScheduledBindings>\n");
    let (signature, bindings) = match split {
        Some((signature, bindings)) => {
            let bindings = bindings.strip_suffix("\n</ScheduledBindings>").unwrap();
            let mut bindings: Value = serde_json::from_str(bindings).unwrap();
            let seed = bindings.as_array_mut().unwrap().pop().unwrap();
            assert!(plan.startup.csd_text.contains(seed.as_str().unwrap()));
            assert_eq!(
                bindings,
                json!([
                    plan.startup.parameters,
                    plan.startup.mixer_gate_bindings,
                    plan.startup.panner_bindings,
                ])
            );
            (signature, Some(bindings))
        }
        None => (plan.startup_dependency_signature.as_str(), None),
    };
    let mut summary = json!({
        "startup": plan.startup.csd_text,
        "startupDependencySignature": signature,
        "instrumentNumbers": plan.instrument_numbers,
        "startBeat": plan.start_beat,
        "endBeat": plan.end_beat,
        "bounded": plan.bounded,
        "tailSeconds": plan.tail_seconds,
        "tempo": plan.tempo,
        "events": plan.events.iter().map(|event| json!({
            "sourceOrder": event.source_order,
            "startBeat": event.start_beat,
            "endBeat": event.end_beat,
            "pfields": event.pfields,
        })).collect::<Vec<_>>(),
    });
    if let Some(bindings) = bindings {
        summary["bindings"] = bindings;
    }
    summary
}

fn exercise_scheduled_score(doc: &mut ProjectDocument, moves: Vec<f64>) -> Vec<Value> {
    let mut previous = doc.prepare_scheduled_score().unwrap();
    let mut states = vec![scheduled_score_summary(&previous)];
    let target = doc.piano_roll_targets().remove(0).id;
    let note = doc.piano_roll(&target).unwrap().notes[1].clone();
    for start in moves {
        let patch = doc.piano_roll_patch(
            target.clone(),
            PianoRollEdit::MoveNote {
                index: 1,
                start,
                octave: note.octave,
                scale_degree: note.scale_degree,
            },
        );
        let change = doc
            .submit(ProjectOperation::PianoRoll(patch))
            .unwrap()
            .unwrap();
        assert_eq!(
            change.inverse.live_edit(),
            Some(blue_data::project::LiveEdit::ScheduledNoteMove)
        );
        let current = doc.prepare_scheduled_score().unwrap();
        assert_eq!(
            current.note_move_from(&previous).unwrap().new_start_beat,
            start
        );
        states.push(scheduled_score_summary(&current));
        previous = current;
    }
    states
}

fn prepared_track_summary(doc: &ProjectDocument, media: blue_data::project::HostReply) -> Value {
    let mut calls = 0;
    let plan = doc
        .prepare_track_score(&mut |request| {
            assert_eq!(
                request,
                blue_data::project::HostRequest::Audio {
                    path: "source.wav".into()
                }
            );
            calls += 1;
            Ok(media.clone())
        })
        .unwrap();
    assert_eq!(calls, 1);
    assert_eq!(plan.events.len(), 1);
    let event = &plan.events[0];
    assert!(event.key > 0 && event.track_key > 0);
    assert!(!plan.startup.csd_text.contains(&event.path));
    assert!(!plan.startup.csd_text.contains("diskin2"));
    let mixer = plan.startup.mixer_gate_bindings.as_ref();
    let gates: Vec<_> = mixer
        .into_iter()
        .flat_map(|bindings| &bindings.gates)
        .map(|gate| (&gate.locator.association, gate.initial))
        .collect();
    json!({
        "startBeat": plan.start_beat,
        "endBeat": plan.end_beat,
        "bounded": plan.bounded,
        "tailSeconds": plan.tail_seconds,
        "tempo": plan.tempo,
        "event": {
            "startBeat": event.start_beat,
            "endBeat": event.end_beat,
            "pfields": event.pfields,
            "sourceOrder": event.source_order,
            "renderedStart": event.rendered_start,
            "renderedEnd": event.rendered_end,
            "entryFrame": event.entry_frame,
        },
        "gates": gates,
    })
}

fn run(doc: &mut ProjectDocument, case: Case) -> Value {
    let previous = doc.project().map(|p| p.save_xml());
    let report = doc.load_xml(&case.xml, &case.name, &case.prefix);
    if !report.ok {
        assert_blocked(doc);
        assert_eq!(
            previous,
            doc.project().map(|p| p.save_xml()),
            "failed load changed {}",
            case.name
        );
        return json!({"report":report});
    }
    if case.launcher {
        let mut script = |request: blue_data::project::HostRequest| match request {
            blue_data::project::HostRequest::Script { duration, .. } => {
                Ok(blue_data::project::HostReply::Text {
                    text: format!("i1 0 {} 100 0.125", duration / 4.),
                })
            }
            _ => Err("Only scripts are answered.".into()),
        };
        let plan = doc
            .prepare_clips(
                false,
                blue_data::project::ClipHost {
                    javascript: case.launcher_script,
                    callback: case.launcher_script.then_some(&mut script),
                    ..Default::default()
                },
            )
            .unwrap()
            .0;
        if case.launcher_score {
            return json!({
                "report": report,
                "launcher": plan.clips,
                "launcherScore": {"events": plan.events, "scoreTrackKeys": plan.score_track_keys},
            });
        }
        return json!({"report":report,"launcher":plan.clips});
    }
    if let Some(media) = case.prepared_track_media {
        return json!({"report": report, "preparedTrack": prepared_track_summary(doc, media)});
    }
    if let Some(moves) = case.scheduled_score_moves {
        return json!({"report": report, "scheduledScore": exercise_scheduled_score(doc, moves)});
    }
    if case.scheduled_score_fallback {
        assert!(doc.prepare_scheduled_score().is_err());
        let ordinary = doc.to_realtime_engine_plan().is_ok();
        return json!({"report": report, "scheduledScore": {"ordinary": ordinary}});
    }
    if let Some(steps) = case.authoring_steps {
        return json!({
            "report": report,
            "authoring": exercise_authoring(doc, steps, &case.name),
        });
    }
    if let Some(edits) = case.pattern_grid_steps {
        return json!({
            "report": report,
            "patternGrid": exercise_pattern_grid(doc, edits, case.pattern_source_row, &case.name),
        });
    }
    if let Some(op) = case.clip_roll_move {
        return json!({"report": report, "pianoRoll": exercise_clip_roll(doc, op, &case.name)});
    }
    if let Some(edits) = case.piano_roll_steps {
        return json!({
            "report": report,
            "pianoRoll": exercise_piano_roll(doc, edits, case.pattern_source_row, &case.name),
        });
    }
    if let Some(edits) = case.arrangement_steps {
        return json!({
            "report": report,
            "arrangement": exercise_arrangement(doc, edits, &case.name),
        });
    }
    if let Some(edits) = case.clips_steps {
        let state = |doc: &ProjectDocument| {
            json!({
                "xml": doc.project().unwrap().save_xml(),
                "toCSD": doc.to_csd().unwrap(),
                "toDiskCSD": doc.to_disk_csd().unwrap(),
            })
        };
        let before = state(doc);
        let mut steps = Vec::with_capacity(edits.len());
        for edit in edits {
            let op = match edit {
                GridStep::Edit(edit) => ProjectOperation::Clips(doc.clips_patch(edit)),
                GridStep::Place { place } => {
                    let preview = doc.preview_clips_placement(&place).unwrap();
                    assert!(preview.blockers.is_empty());
                    ProjectOperation::ClipsPlacement(preview.patch())
                }
            };
            let revision = doc.revision();
            let changed = doc.submit(op.clone()).unwrap().is_some();
            assert_eq!(doc.revision(), revision + u32::from(changed));
            if changed {
                assert!(doc.submit(op).is_err());
            }
            let mut step = state(doc);
            step["changed"] = changed.into();
            steps.push(step);
        }
        let saved = state(doc);
        assert!(
            doc.load_xml(saved["xml"].as_str().unwrap(), &case.name, &case.prefix)
                .ok
        );
        assert_eq!(state(doc), saved);
        return json!({"report":report,"clips":{"before":before,"steps":steps}});
    }
    if let Some(edits) = case.score_timing_steps {
        let state = |doc: &ProjectDocument| {
            json!({
                "timing": doc.score_timing().unwrap(),
                "xml": doc.project().unwrap().save_xml(),
                "toCSD": doc.to_csd().unwrap(),
                "toDiskCSD": doc.to_disk_csd().unwrap(),
            })
        };
        let before = state(doc);
        let mut steps = Vec::with_capacity(edits.len());
        for edit in edits {
            let patch = doc.score_timing_patch(edit);
            let revision = doc.revision();
            let changed = doc
                .submit(ProjectOperation::ScoreTiming(patch.clone()))
                .unwrap()
                .is_some();
            assert_eq!(doc.revision(), revision + u32::from(changed));
            if changed {
                assert!(doc.submit(ProjectOperation::ScoreTiming(patch)).is_err());
            }
            let mut step = state(doc);
            step["changed"] = changed.into();
            steps.push(step);
        }
        let saved = state(doc);
        assert!(
            doc.load_xml(saved["xml"].as_str().unwrap(), &case.name, &case.prefix)
                .ok
        );
        assert_eq!(state(doc), saved);
        return json!({"report":report,"scoreTiming":{"before":before,"steps":steps}});
    }
    if let Some(blue_live) = case.blue_live_case {
        use blue_data::project::BlueLiveTrigger;
        let state = |doc: &ProjectDocument| {
            let read = |request| match doc.prepare_blue_live_trigger(request) {
                Ok(batch) => json!(batch.notes),
                Err(_) => json!({"failed": true}),
            };
            json!({
                "selected": read(BlueLiveTrigger::Selected(blue_live.selected_id.clone())),
                "enabled": read(BlueLiveTrigger::Enabled),
            })
        };
        let before = state(doc);
        if let Some(repair) = blue_live.audio_repair {
            assert_eq!(
                doc.repairable_audio_paths(),
                [repair.original_path.as_str()]
            );
            let replacement = repair.replacement_path.clone();
            let patch = doc.audio_repair_patch(vec![repair]);
            let change = doc
                .submit(ProjectOperation::AudioRepair(patch))
                .unwrap()
                .unwrap();
            assert_eq!(change.kind, ChangeKind::AudioAssetsRelinked);
            assert_eq!(doc.repairable_audio_paths(), [replacement]);
            assert!(
                doc.prepare_blue_live_trigger(BlueLiveTrigger::Selected("take".into()))
                    .is_err()
            );
        }
        if let Some(LivePatternEdit { slot, op }) = blue_live.pattern_edit {
            let target = &blue_live.selected_id;
            let grid = |doc: &ProjectDocument| doc.blue_live_pattern_grid(&slot, target).unwrap();
            let original = grid(doc);
            let patch = doc.blue_live_pattern_grid_patch(slot, target.clone(), op);
            let change = doc
                .submit(ProjectOperation::BlueLivePatternGrid(patch))
                .unwrap()
                .unwrap();
            assert_eq!(change.kind, ChangeKind::BlueLive);
            assert_ne!(grid(doc), original);
            let edited = state(doc);
            let redo = doc.replay(&change.inverse).unwrap();
            assert_eq!(grid(doc), original);
            assert_eq!(state(doc), before);
            doc.replay(&redo.inverse).unwrap();
            assert_eq!(state(doc), edited);
        }
        if let Some(LiveRollMove { slot, op }) = blue_live.roll_move {
            let target = &blue_live.selected_id;
            let original = doc.project().unwrap().save_xml();
            let roll = |doc: &ProjectDocument| doc.blue_live_piano_roll(&slot, target).unwrap();
            assert_eq!(roll(doc).notes[0].start, 0.5);
            let patch = doc.blue_live_piano_roll_patch(slot, target.clone(), op);
            let change = doc
                .submit(ProjectOperation::BlueLivePianoRoll(patch))
                .unwrap()
                .unwrap();
            assert_eq!(change.kind, ChangeKind::BlueLive);
            assert_eq!(roll(doc).notes[0].start, 1.);
            let edited = state(doc);
            let redo = doc.replay(&change.inverse).unwrap();
            assert_eq!(state(doc), before);
            assert_eq!(doc.project().unwrap().save_xml(), original);
            doc.replay(&redo.inverse).unwrap();
            assert_eq!(state(doc), edited);
        }
        for edit in blue_live.edits {
            let patch = doc.blue_live_patch(edit);
            assert!(
                doc.submit(ProjectOperation::BlueLive(patch))
                    .unwrap()
                    .is_some()
            );
        }
        let after = state(doc);
        let xml = doc.project().unwrap().save_xml();
        assert!(doc.load_xml(&xml, &case.name, &case.prefix).ok);
        assert_eq!(after, state(doc));
        assert_eq!(doc.project().unwrap().save_xml(), xml);
        return json!({"report": report, "live": {"before": before, "after": after, "xml": xml}});
    }
    if let Some(edits) = case.midi_input_steps {
        let state = |doc: &ProjectDocument| {
            let values: Vec<_> = [
                (0, 0),
                (59, 1),
                (60, 64),
                (61, 90),
                (70, 126),
                (127, 127),
                (255, 255),
            ]
            .map(|(key, velocity)| doc.map_midi_input(key, velocity).unwrap())
            .into();
            json!({"snapshot": doc.midi_input().unwrap(), "values": values})
        };
        let before = state(doc);
        let mut steps = Vec::new();
        for edit in edits {
            let patch = doc.midi_input_patch(edit);
            let operation = ProjectOperation::MidiInput(patch);
            assert!(doc.submit(operation.clone()).unwrap().is_some());
            assert!(matches!(
                doc.submit(operation),
                Err(EditError::StaleRevision)
            ));
            steps.push(state(doc));
        }
        let xml = doc.project().unwrap().save_xml();
        assert!(doc.load_xml(&xml, &case.name, &case.prefix).ok);
        assert_eq!(&state(doc), steps.last().unwrap());
        assert_eq!(doc.project().unwrap().save_xml(), xml);
        return json!({"report": report, "midiInput": {"before": before, "steps": steps, "xml": xml}});
    }
    if let Some(edits) = case.scratch_pad_edits {
        let before = json!(doc.scratch_pad().unwrap());
        let mut steps = Vec::new();
        for edit in edits {
            let old = doc.scratch_pad().unwrap();
            let changed = edit.text.as_deref().is_some_and(|text| text != old.text)
                || edit
                    .word_wrap_enabled
                    .is_some_and(|wrap| wrap != old.word_wrap_enabled);
            let operation = ProjectOperation::ScratchPad(doc.scratch_pad_patch(edit));
            assert_eq!(doc.submit(operation.clone()).unwrap().is_some(), changed);
            if changed {
                assert!(matches!(
                    doc.submit(operation),
                    Err(EditError::StaleRevision)
                ));
            }
            steps.push(json!(doc.scratch_pad().unwrap()));
        }
        let xml = doc.project().unwrap().save_xml();
        assert!(doc.load_xml(&xml, &case.name, &case.prefix).ok);
        assert_eq!(doc.project().unwrap().save_xml(), xml);
        return json!({"report": report, "scratchPad": {
            "before": before, "steps": steps, "xml": xml, "reopened": doc.scratch_pad().unwrap()
        }});
    }
    if case.project_code.is_some() || case.project_properties.is_some() {
        if let Some(edit) = case.project_properties {
            let patch = doc.project_properties_patch(edit);
            assert!(
                doc.submit(ProjectOperation::ProjectProperties(patch))
                    .unwrap()
                    .is_some()
            );
        }
        for (field, text) in case.project_code.unwrap_or_default() {
            let patch = doc.project_code_patch(field, text.clone());
            assert!(
                doc.submit(ProjectOperation::ProjectCode(patch))
                    .unwrap()
                    .is_some()
            );
            assert_eq!(doc.project_code(field).unwrap(), text);
        }
        let state = |doc: &ProjectDocument| {
            json!({
                "xml": doc.project().unwrap().save_xml(),
                "toCSD": doc.to_csd().unwrap(), "toDiskCSD": doc.to_disk_csd().unwrap()
            })
        };
        let saved = state(doc);
        assert!(
            doc.load_xml(saved["xml"].as_str().unwrap(), &case.name, &case.prefix)
                .ok
        );
        assert_eq!(state(doc), saved);
        return json!({"report":report,"projectSource":saved});
    }
    if let Some(edits) = case.project_opcode_steps {
        return json!({
            "report": report,
            "projectOpcodes": exercise_project_opcodes(doc, edits, &case.name),
        });
    }
    if let Some(pass) = case.automation_playback {
        let first = automation_playback_state(doc, &pass.sample_times);
        let saved = doc.project().unwrap().save_xml();
        assert!(doc.load_xml(&saved, &case.name, &case.prefix).ok);
        assert_eq!(
            automation_playback_state(doc, &pass.sample_times),
            first,
            "automation pass after reload"
        );
        return json!({"report": report, "automationPlayback": first});
    }
    if case.automation {
        let state = |doc: &ProjectDocument| {
            json!({
                "xml":doc.project().unwrap().save_xml(),
                "toCSD":doc.to_csd().unwrap(),"toDiskCSD":doc.to_disk_csd().unwrap()
            })
        };
        let before = state(doc);
        let snap = doc.automation_snapshot();
        let gain = snap
            .parameters
            .iter()
            .find(|p| p.id == "study-gain")
            .unwrap();
        let patch = doc.automation_patch(
            snap.layers[0].id.clone(),
            blue_data::project::AutomationEdit::Assign {
                owner: gain.owner.clone(),
                id: gain.id.clone(),
                enable: true,
            },
        );
        let change = doc
            .submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap();
        let after = state(doc);
        let redo = doc.replay(&change.inverse).unwrap();
        assert_eq!(state(doc), before);
        doc.replay(&redo.inverse).unwrap();
        assert_eq!(state(doc), after);
        let mut states = vec![before, after];
        for mut step in case.automation_point_steps {
            step["id"] = json!(gain.id);
            step["owner"] = json!(gain.owner);
            let op: AutomationEdit = serde_json::from_value(step).unwrap();
            let patch = doc.automation_patch(snap.layers[0].id.clone(), op);
            let revision = doc.revision();
            let baseline = doc.history_state();
            let previous = states.last().unwrap();
            let preview = doc.preview_automation_points(&patch).unwrap();
            assert_eq!(state(doc), *previous);
            assert_eq!(doc.revision(), revision);
            let change = doc
                .submit(ProjectOperation::Automation(patch.clone()))
                .unwrap();
            let found = doc
                .automation_snapshot()
                .parameters
                .into_iter()
                .find(|p| p.id == gain.id)
                .unwrap()
                .points;
            assert_eq!(preview, found);
            let edited = state(doc);
            if let Some(change) = change {
                assert_eq!(change.kind, ChangeKind::Automation);
                assert_eq!(
                    doc.preview_automation_points(&patch),
                    Err(EditError::StaleRevision)
                );
                let redo = doc.replay(&change.inverse).unwrap();
                assert_eq!(doc.history_state(), baseline);
                assert_eq!(state(doc), *previous);
                doc.replay(&redo.inverse).unwrap();
                assert_eq!(state(doc), edited);
            } else {
                assert_eq!(doc.revision(), revision);
                assert_eq!(doc.history_state(), baseline);
                assert_eq!(edited, *previous);
            }
            states.push(edited);
        }
        if case.automation_joint {
            let timeline = doc.keyed_score_timeline();
            let phrase = &timeline[0].layers[0].objects[0];
            let patch = doc.automation_range_patch(
                0.,
                phrase.duration_beats,
                vec![
                    AutomationRangeRow {
                        layer: snap.layers[0].id.clone(),
                        lines: vec![AutomationRangeLine {
                            owner: gain.owner.clone(),
                            id: gain.id.clone(),
                        }],
                    },
                    AutomationRangeRow {
                        layer: snap.layers[1].id.clone(),
                        lines: vec![],
                    },
                ],
                vec![phrase.key.to_opaque_id()],
                AutomationRangeTransform::Scale {
                    edge: AutomationScaleEdge::Right,
                    factor: 0.5,
                },
            );
            let preview = doc.preview_automation_range(&patch).unwrap();
            let before = states.last().unwrap();
            assert_eq!(state(doc), *before);
            let change = doc
                .submit(ProjectOperation::AutomationRange(patch))
                .unwrap()
                .unwrap();
            assert_eq!(
                change.kind,
                ChangeKind::AutomationRange {
                    points: true,
                    placements: true
                }
            );
            let timeline = doc.keyed_score_timeline();
            let changed = &timeline[0].layers[0].objects[0];
            assert_eq!(changed.key, phrase.key);
            assert_eq!(changed.start_beat, preview.placements[0].start_beat);
            assert_eq!(changed.duration_beats, preview.placements[0].duration_beats);
            let after = state(doc);
            let redo = doc.replay(&change.inverse).unwrap();
            assert_eq!(state(doc), *before);
            doc.replay(&redo.inverse).unwrap();
            assert_eq!(state(doc), after);
            states.push(after);
        }
        let last = states.last().unwrap();
        assert!(
            doc.load_xml(last["xml"].as_str().unwrap(), &case.name, &case.prefix)
                .ok
        );
        assert_eq!(state(doc), *last);
        return json!({"report":report,"automation":states});
    }
    if let Some(edits) = case.mixer_steps {
        return json!({
            "report": report,
            "mixer": exercise_mixer(doc, edits, &case.name),
        });
    }
    if case.meters {
        return json!({
            "report": report,
            "meters": exercise_meters(doc, &case.name, &json!(report.diagnostics)),
        });
    }
    let project = doc.project().unwrap();
    let before = project.save_xml();
    let projection = case.timeline.then(|| timeline(doc));
    let tables = project.table_numbers().take(4).collect::<Vec<_>>();
    if case.requires_host {
        assert!(doc.to_csd().is_err());
        assert!(doc.to_disk_csd().is_err());
        assert!(doc.to_realtime_playback_csd().is_err());
        assert_eq!(doc.project().unwrap().save_xml(), before);
    }
    let mut csd = Vec::new();
    let reject = matches!(case.compile, Some(Compile::InvalidEdit));
    let first_reload = case.compile.as_ref().map(|_| {
        csd.push(compile_pair(doc, false, case.playback, case.runtime));
        let issues = reload(doc, &before, &case.name);
        csd.push(compile_pair(doc, false, case.playback, case.runtime));
        issues
    });
    let mut edit = case.edit;
    let instruments = case.instrument_text.map(|text| {
        let targets = doc.instrument_targets();
        edit.instrument = Some(InstrumentEdit {
            target: targets[1].id.clone(),
            text,
            ..Default::default()
        });
        targets
    });
    let copy = doc.clone();
    let id = case.nested.then(|| doc.score_targets()[1].id.clone());
    let inverse = if let Some(target) = &id {
        let patch = doc.patch(Some(target.clone()), edit);
        let inverse = doc.apply_patch(patch.clone()).unwrap();
        assert!(doc.apply_patch(patch).is_err());
        inverse
    } else {
        let undo = doc.edit(edit).unwrap();
        let target = undo
            .score_text
            .as_ref()
            .map(|_| doc.score_targets()[0].id.clone());
        doc.patch(target, undo)
    };
    assert_eq!(
        copy.project().unwrap().save_xml(),
        before,
        "independent clone"
    );
    let edited = doc.project().unwrap().save_xml();
    if case.compile.is_some() {
        csd.push(compile_pair(doc, reject, case.playback, case.runtime));
    }
    let redo = doc.apply_patch(inverse).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), before, "undo");
    if case.nested || instruments.is_some() {
        assert_eq!(
            compile_pair(doc, false, case.playback, case.runtime),
            csd[0]
        );
    }
    doc.apply_patch(redo).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), edited, "redo");
    if let Some(target) = id {
        assert_eq!(doc.score_targets()[1].id, target);
    }
    if case.nested || instruments.is_some() {
        assert_eq!(
            compile_pair(doc, false, case.playback, case.runtime),
            csd[2]
        );
    }
    if let Some(targets) = &instruments {
        assert_eq!(doc.instrument_targets()[1].id, targets[1].id);
    }
    let reopen = reload(doc, &edited, &case.name);
    if let Some(issues) = first_reload {
        assert_eq!(issues, reopen, "canonical warnings changed");
    }
    if case.compile.is_some() {
        csd.push(compile_pair(doc, reject, case.playback, case.runtime));
    }
    let reloaded = doc.project().unwrap();
    assert!(reloaded.table_numbers().take(4).eq(tables.iter().copied()));
    let mut result = json!({
        "instruments": instruments, "updated": instruments.as_ref().map(|_| doc.instrument_targets()),
        "report": report, "csd": csd, "before": before, "edited": edited,
        "view": reloaded.view(), "reopen": reopen, "tables": tables, "timeline": projection
    });
    if let Some(edits) = case.marker_edits {
        result["markers"] = exercise_markers(doc, edits, csd.last().unwrap(), &reopen, &case.name);
    }
    if let Some(edits) = case.placement_edits {
        result["placements"] = exercise_placements(doc, edits, &reopen, &case.name);
    }
    if let Some(edits) = case.layer_steps {
        result["layers"] = exercise_layers(doc, edits, &reopen, &case.name);
    }
    if let Some(selection_case) = case.selection_case {
        result["selection"] = exercise_selection(doc, selection_case, &reopen, &case.name);
    }
    if let Some(edits) = case.object_property_steps {
        result["objectProperties"] = exercise_object_properties(doc, edits, &reopen, &case.name);
    }
    if let Some(start) = case.structure_start {
        result["structure"] = exercise_structure(doc, start, &reopen, &case.name);
    }
    result
}

fn main() -> Result<(), serde_json::Error> {
    let cases: Vec<Case> = serde_json::from_reader(std::io::stdin().lock())?;
    let mut doc = ProjectDocument::default();
    assert_blocked(&doc);
    assert!(!doc.load_xml("<broken>", "bad.blue", "bad").ok);
    assert_blocked(&doc);
    let results: Vec<_> = cases.into_iter().map(|case| run(&mut doc, case)).collect();
    serde_json::to_writer(std::io::stdout().lock(), &results)
}
