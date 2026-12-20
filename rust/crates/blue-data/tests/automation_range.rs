use blue_data::project::{
    AutomationRangeLine, AutomationRangePatch, AutomationRangeRow,
    AutomationRangeTransform as Transform, AutomationScaleEdge as Edge, ChangeKind, EditError,
    HostReply, HostRequest, ProjectDocument, ProjectOperation, StructureEdit,
};
use serde_json::json;

const MIXED: &str = include_str!("../../../fixtures/mixer-track-audio-interleaved.blue");
const NESTED: &str = include_str!("../../../fixtures/targets.blue");
const ID: &str = "mono-range";

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "range.blue", "range");
    assert!(report.ok, "{report:?}");
    doc
}

fn xml(doc: &ProjectDocument) -> String {
    doc.project().unwrap().save_xml()
}

fn fixture(curve: &str, resolution: &str, points: &str) -> String {
    let marker = r#"<name>Mono</name><outChannel>Master</outChannel><level>0</level><muted>false</muted><solo>false</solo>"#;
    MIXED.replace(
        marker,
        &format!(r#"{marker}<parameter name="Volume" label="dB" uniqueId="{ID}" min="-96" max="12" value="0" bdresolution="{resolution}" curve="{curve}" automationEnabled="true"><line version="2" min="-96" max="12" bdresolution="{resolution}"><points>{points}</points></line></parameter>"#),
    ).replace(
        r#"<track name="Mono" uniqueId="mono-track">"#,
        &format!(r#"<track name="Mono" uniqueId="mono-track" automationSelectedIndex="0"><parameterId>{ID}</parameterId>"#),
    )
}

fn rows(doc: &ProjectDocument) -> Vec<AutomationRangeRow> {
    let snapshot = doc.automation_snapshot();
    let parameter = snapshot.parameters.iter().find(|p| p.id == ID);
    snapshot
        .layers
        .iter()
        .map(|layer| AutomationRangeRow {
            layer: layer.id.clone(),
            lines: parameter
                .filter(|p| layer.ids.contains(&p.id))
                .map(|p| AutomationRangeLine {
                    owner: p.owner.clone(),
                    id: p.id.clone(),
                })
                .into_iter()
                .collect(),
        })
        .collect()
}

fn clip(doc: &ProjectDocument, slot: usize) -> String {
    doc.keyed_score_timeline()[0].layers[0].clips[slot]
        .key
        .to_opaque_id()
}
fn object(doc: &ProjectDocument, slot: usize) -> String {
    doc.keyed_score_timeline()[0].layers[0].objects[slot]
        .key
        .to_opaque_id()
}

fn render(doc: &ProjectDocument) -> [String; 2] {
    [false, true].map(|disk| {
        doc.compile_with_host(disk, &mut |request| match request {
            HostRequest::Audio { path } => {
                let channels = if path == "mono.wav" { 1 } else { 2 };
                Ok(HostReply::Audio {
                    path,
                    channels,
                    sample_rate: 44100,
                    frames: 44100,
                })
            }
            _ => panic!("unexpected host request {request:?}"),
        })
        .unwrap()
    })
}

#[test]
fn one_entry_moves_curve_clip_and_object_with_the_same_clamped_delta() {
    let mut doc = load(&fixture("LINEAR", "-1", "0,0 4,0 6,0 10,0"));
    let before = xml(&doc);
    let storage = doc.history_state();
    let original_csd = render(&doc);
    let original = doc.keyed_score_timeline();
    let patch = doc.automation_range_patch(
        2.5,
        7.,
        rows(&doc),
        vec![clip(&doc, 0), object(&doc, 0)],
        Transform::Move { delta: -4. },
    );
    let preview = doc.preview_automation_range(&patch).unwrap();
    assert_eq!((preview.start, preview.end), (0.5, 5.));
    assert_eq!(
        preview.lines[0].points,
        [(0., 0.), (2., 0.), (4., 0.), (10., 0.)]
    );
    assert_eq!(preview.placements[0].start_beat, 0.);
    assert_eq!(preview.placements[1].start_beat, 2.);
    assert_eq!(xml(&doc), before);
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
    assert_eq!(change.inverse.live_edit(), None);
    assert_ne!(doc.history_state(), storage);
    let edited = xml(&doc);
    let edited_csd = render(&doc);
    assert_ne!(edited_csd, original_csd);
    assert_eq!(render(&load(&edited)), edited_csd);
    let after = doc.keyed_score_timeline();
    let mono = &after[0].layers[0];
    assert_eq!(mono.clips[0].key, original[0].layers[0].clips[0].key);
    assert_eq!(mono.clips[0].slot, 0);
    assert_eq!(mono.clips[1], original[0].layers[0].clips[1]);
    assert_eq!(mono.objects[0].key, original[0].layers[0].objects[0].key);
    assert_eq!(mono.objects[1], original[0].layers[0].objects[1]);
    assert_eq!(after[0].layers[1], original[0].layers[1]);
    assert!(edited.contains("<totalSeconds>0</totalSeconds>"));
    assert!(edited.contains("<totalSeconds>0.5</totalSeconds>"));
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), storage);
    assert_eq!(xml(&doc), before);
    assert_eq!(render(&doc), original_csd);
    assert_eq!(doc.keyed_score_timeline(), original);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.keyed_score_timeline(), after);
    assert_eq!(xml(&doc), edited);
    assert_eq!(render(&doc), edited_csd);
}

#[test]
fn each_scale_edge_respects_authored_clip_timebases_and_preserves_mixed_order() {
    for (edge, expected) in [(Edge::Right, 2.), (Edge::Left, 5.5)] {
        let mut doc = load(MIXED);
        let patch = doc.automation_range_patch(
            2.,
            9.,
            rows(&doc),
            vec![clip(&doc, 0), object(&doc, 0), clip(&doc, 1)],
            Transform::Scale { edge, factor: 0.5 },
        );
        let preview = doc.preview_automation_range(&patch).unwrap();
        assert_eq!(
            (
                preview.placements[0].start_beat,
                preview.placements[0].duration_beats
            ),
            (expected, 0.5)
        );
        doc.submit(ProjectOperation::AutomationRange(patch))
            .unwrap()
            .unwrap();
        let edited = xml(&doc);
        assert!(edited.contains("<totalSeconds>0.25</totalSeconds>"));
        let mono = &doc.keyed_score_timeline()[0].layers[0];
        assert_eq!((mono.clips[0].slot, mono.clips[1].slot), (0, 2));
        assert_eq!(mono.clips[0].start_beat, Some(expected));
        assert_eq!(mono.clips[0].duration_beats, Some(0.5));
        assert_eq!(xml(&load(&edited)), edited);
    }
}

fn rejected(doc: &mut ProjectDocument, patch: AutomationRangePatch, expected: EditError) {
    let before = xml(doc);
    let revision = doc.revision();
    let history = doc.history_state();
    assert_eq!(doc.preview_automation_range(&patch), Err(expected));
    assert_eq!(
        doc.submit(ProjectOperation::AutomationRange(patch))
            .unwrap_err(),
        expected
    );
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), history);
    assert_eq!(xml(doc), before);
}

#[test]
fn bad_clip_timing_or_partial_overlap_cannot_publish_a_valid_line() {
    let mut doc = load(&fixture("STEP", "-1", "0,0 4,0 6,0 10,0"));
    let patch = doc.automation_range_patch(
        2.25,
        8.,
        rows(&doc),
        vec![clip(&doc, 0)],
        Transform::Scale {
            edge: Edge::Right,
            factor: 0.5,
        },
    );
    rejected(&mut doc, patch, EditError::InvalidPlacementBounds);
    let boundary = doc.automation_range_patch(
        3.,
        8.,
        rows(&doc),
        vec![clip(&doc, 0)],
        Transform::Move { delta: 1. },
    );
    rejected(&mut doc, boundary, EditError::InvalidPlacementBounds);

    for mode in ["original", "sync", "repitch"] {
        let source = fixture("STEP", "-1", "0,0 4,0 6,0 10,0");
        let mut source = source.replacen("</audioClip>", &format!(r#"<audioTiming version="1" mode="{mode}" endSeconds="0.5" sourceBpm="120"/></audioClip>"#), 1);
        if mode != "original" {
            source = source.replace(r#"<subjectiveDuration type="SECONDS"><totalSeconds>0.5</totalSeconds></subjectiveDuration>"#, "<duration>1</duration>");
        }
        let mut doc = load(&source);
        let patch = doc.automation_range_patch(
            2.,
            8.,
            rows(&doc),
            vec![clip(&doc, 0)],
            Transform::Scale {
                edge: Edge::Right,
                factor: 0.5,
            },
        );
        rejected(&mut doc, patch, EditError::InvalidPlacementBounds);
        let valid = doc.automation_range_patch(
            2.,
            8.,
            rows(&doc),
            vec![clip(&doc, 0)],
            Transform::Move { delta: 1. },
        );
        assert!(
            doc.submit(ProjectOperation::AutomationRange(valid))
                .unwrap()
                .is_some()
        );
        assert!(xml(&doc).contains(&format!(r#"mode="{mode}""#)));
    }
}

#[test]
fn unrepresentable_curve_leaves_other_curve_and_selected_clip_unchanged() {
    let source = fixture("LINEAR", "1", "0,0 4,3 6,3")
        .replace(
            "<name>Stereo</name><outChannel>Master</outChannel><level>0</level>",
            r#"<name>Stereo</name><outChannel>Master</outChannel><level>0</level><parameter name="Volume" label="dB" uniqueId="stereo-range" min="-96" max="12" value="0" automationEnabled="true"><line version="2" min="-96" max="12"><points>0,0 4,0 8,0</points></line></parameter>"#,
        )
        .replace(
            r#"<track name="Stereo" uniqueId="stereo-track">"#,
            r#"<track name="Stereo" uniqueId="stereo-track"><parameterId>stereo-range</parameterId>"#,
        );
    let mut doc = load(&source);
    let mut rows = rows(&doc);
    let stereo = doc
        .automation_snapshot()
        .parameters
        .into_iter()
        .find(|p| p.id == "stereo-range")
        .unwrap();
    rows[1].lines.push(AutomationRangeLine {
        owner: stereo.owner,
        id: stereo.id,
    });
    rows.reverse();
    let patch = doc.automation_range_patch(
        2.,
        5.,
        rows,
        vec![clip(&doc, 0)],
        Transform::Move { delta: 2. },
    );
    let mut first_only = patch.clone();
    first_only.rows[1].lines.clear();
    assert_eq!(
        doc.preview_automation_range(&first_only).unwrap().lines[0].points,
        [(0., 0.), (6., 0.), (8., 0.)]
    );
    rejected(&mut doc, patch, EditError::InvalidAutomationTarget);
}

#[test]
fn step_ties_stay_in_authored_order_after_joint_move() {
    let mut doc = load(&fixture("STEP", "-1", "0,0 4,1 4,2 8,2"));
    let patch = doc.automation_range_patch(
        3.,
        6.,
        rows(&doc),
        vec![object(&doc, 0)],
        Transform::Move { delta: 1. },
    );
    let preview = doc.preview_automation_range(&patch).unwrap();
    let expected = preview.lines[0].points.clone();
    assert_eq!(
        expected
            .iter()
            .filter(|p| p.0 == 5.)
            .copied()
            .collect::<Vec<_>>(),
        [(5., 1.), (5., 2.)]
    );
    let change = doc
        .submit(ProjectOperation::AutomationRange(patch))
        .unwrap()
        .unwrap();
    let reopen = load(&xml(&doc));
    assert_eq!(
        reopen
            .automation_snapshot()
            .parameters
            .into_iter()
            .find(|x| x.id == ID)
            .unwrap()
            .points,
        expected
    );
    let redo = doc.replay(&change.inverse).unwrap();
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(
        doc.keyed_score_timeline()[0].layers[0].objects[0].start_beat,
        5.
    );
}

#[test]
fn nested_repeated_names_resolve_the_local_row_and_branch_history() {
    let mut doc = load(&NESTED.replace(
        r#"<soundLayer name="Inner">"#,
        r#"<soundLayer name="Layer 1">"#,
    ));
    let original = doc.keyed_score_timeline();
    let root = &original[0].layers[0];
    let nested = &root.objects[1].layers[0];
    assert_eq!(root.name, nested.name);
    let rows = vec![AutomationRangeRow {
        layer: nested.key.to_opaque_id(),
        lines: vec![],
    }];
    let target = nested.objects[0].key.to_opaque_id();
    let request = |doc: &ProjectDocument, delta| {
        doc.automation_range_patch(
            0.,
            2.,
            rows.clone(),
            vec![target.clone()],
            Transform::Move { delta },
        )
    };
    let original_csd = render(&doc);
    let old_patch = request(&doc, 1.);
    let first = doc
        .submit(ProjectOperation::AutomationRange(old_patch.clone()))
        .unwrap()
        .unwrap();
    assert_eq!(
        first.kind,
        ChangeKind::AutomationRange {
            points: false,
            placements: true
        }
    );
    rejected(&mut doc, old_patch, EditError::StaleRevision);
    let edited = render(&doc);
    assert_ne!(edited, original_csd);
    let now = doc.keyed_score_timeline();
    assert_eq!(now[0].layers[0].objects[0], root.objects[0]);
    assert_eq!(
        now[0].layers[0].objects[1].layers[0].objects[0].start_beat,
        1.
    );
    let redo = doc.replay(&first.inverse).unwrap();
    let unchanged = request(&doc, 0.);
    assert!(
        doc.submit(ProjectOperation::AutomationRange(unchanged))
            .unwrap()
            .is_none()
    );
    let mut wrong = request(&doc, 1.);
    wrong.placements = vec![root.objects[0].key.to_opaque_id()];
    rejected(&mut doc, wrong, EditError::MissingLayerTarget);
    let undo = doc.replay(&redo.inverse).unwrap();
    assert_eq!(render(&doc), edited);
    let abandoned = doc.replay(&undo.inverse).unwrap();
    let branch = request(&doc, 0.5);
    doc.submit(ProjectOperation::AutomationRange(branch))
        .unwrap()
        .unwrap();
    assert!(doc.replay(&abandoned.inverse).is_err());
}

#[test]
fn stale_rows_and_lines_and_wrong_documents_are_atomic() {
    let mut doc = load(&fixture("LINEAR", "-1", "0,0 4,0 6,0 10,0"));
    let patch = doc.automation_range_patch(
        2.,
        5.,
        rows(&doc),
        vec![clip(&doc, 0)],
        Transform::Move { delta: 1. },
    );
    let mut bad = patch.clone();
    bad.rows[0].layer = "unknown".into();
    rejected(&mut doc, bad, EditError::InvalidLayerTarget);
    let mut bad = patch.clone();
    bad.rows[0].lines[0].owner = "obsolete".into();
    rejected(&mut doc, bad, EditError::InvalidAutomationTarget);
    let mut bad = patch.clone();
    bad.placements.push(bad.placements[0].clone());
    rejected(&mut doc, bad, EditError::DuplicateScoreTarget);
    let mut bad = patch.clone();
    bad.document = "wrong".into();
    rejected(&mut doc, bad, EditError::WrongDocument);
    let mut bad = serde_json::to_value(&patch).unwrap();
    bad["rows"][0] = json!(["positional", []]);
    assert!(serde_json::from_value::<AutomationRangePatch>(bad).is_err());
}

#[test]
fn refreshed_revision_cannot_revive_a_retired_placement_key() {
    let mut doc = load(MIXED);
    let missing = object(&doc, 0);
    let target = doc.keyed_score_timeline()[0].layers[0].objects[0]
        .target
        .clone()
        .unwrap();
    let deletion = doc.structure_patch(StructureEdit::Delete { target });
    doc.submit(ProjectOperation::Structure(deletion))
        .unwrap()
        .unwrap();
    let range = doc.automation_range_patch(
        2.,
        5.,
        rows(&doc),
        vec![missing],
        Transform::Move { delta: 1. },
    );
    rejected(&mut doc, range, EditError::MissingScoreTarget);
}

#[test]
fn scale_duration_is_independent_of_rounding_the_authored_start() {
    let source = fixture("LINEAR", "-1", "0,0 2,1 3,2 4,3").replace(
        r#"<startTime type="SECONDS"><totalSeconds>1</totalSeconds></startTime>"#,
        r#"<startTime type="BBF"><bar>1</bar><beat>3</beat><fraction>0</fraction></startTime>"#,
    );
    let simple = load(&source);
    let request = |doc: &ProjectDocument| {
        doc.automation_range_patch(
            2.,
            3.,
            rows(doc),
            vec![clip(doc, 0)],
            Transform::Scale {
                edge: Edge::Left,
                factor: 0.997,
            },
        )
    };
    let preview = simple.preview_automation_range(&request(&simple)).unwrap();
    assert!((preview.placements[0].duration_beats - 0.997).abs() < 1e-12);
    let mut derived = load(&source.replacen(
        "</audioClip>",
        r#"<audioTiming version="1" mode="original" endSeconds="0.5"/></audioClip>"#,
        1,
    ));
    let op = request(&derived);
    rejected(&mut derived, op, EditError::InvalidPlacementBounds);
}

#[test]
fn left_limit_reaches_zero_without_accepting_real_overruns_or_nonscalar_edges() {
    let doc = load(MIXED);
    let scale = |factor| {
        doc.automation_range_patch(
            1.,
            27.,
            rows(&doc),
            vec![clip(&doc, 0)],
            Transform::Scale {
                edge: Edge::Left,
                factor,
            },
        )
    };
    let limit = 27. / 26.;
    let preview = doc.preview_automation_range(&scale(limit)).unwrap();
    assert_eq!(preview.start, 0.);
    assert_eq!(
        doc.preview_automation_range(&scale(limit + 0.00001)),
        Err(EditError::InvalidPlacementBounds)
    );
    assert!(
        serde_json::from_value::<Transform>(
            json!({"type":"scale","edge":{"left":null},"factor":0.5})
        )
        .is_err()
    );
}
