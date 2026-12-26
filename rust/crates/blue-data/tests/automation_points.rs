use blue_data::project::{
    AutomationEdit as Edit, AutomationParameter, AutomationPatch, ChangeKind, EditError,
    ProjectDocument, ProjectOperation,
};
use serde_json::json;

const GAIN: &str = include_str!("../../../fixtures/automation-gain.blue");
const ID: &str = "study-gain";

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "gain.blue", "gain");
    assert!(report.ok, "{report:?}");
    doc
}

fn setup(curve: &str, resolution: &str, points: &[(f64, f64)]) -> ProjectDocument {
    let start = GAIN.find("<linePoint").unwrap();
    let end = GAIN[start..].find("</line>").unwrap() + start;
    let cs = points
        .iter()
        .map(|(x, y)| format!(r#"<linePoint x="{x}" y="{y}"/>"#))
        .collect::<String>();
    let xml = format!("{}{cs}{}", &GAIN[..start], &GAIN[end..])
        .replace(r#"bdresolution="-1""#, &format!(r#"bdresolution="{resolution}""#))
        .replace(r#"automationEnabled="false""#, &format!(r#"automationEnabled="true" curve="{curve}""#))
        .replace(r#"<soundLayer name="Layer 1">"#,
            r#"<soundLayer name="Layer 1" automationSelectedIndex="0"><parameterId>study-gain</parameterId>"#);
    load(&xml)
}

fn xml(doc: &ProjectDocument) -> String {
    doc.project().unwrap().save_xml()
}

fn parameter(doc: &ProjectDocument) -> AutomationParameter {
    doc.automation_snapshot()
        .parameters
        .into_iter()
        .find(|p| p.id == ID)
        .unwrap()
}

fn patch(doc: &ProjectDocument, row: usize, fields: serde_json::Value) -> AutomationPatch {
    let s = doc.automation_snapshot();
    let mut op = fields;
    op["owner"] = json!(parameter(doc).owner);
    op["id"] = json!(ID);
    serde_json::from_value(json!({
        "document": s.document, "revision": s.revision, "layer": s.layers[row].id, "op": op,
    }))
    .unwrap()
}

fn preview(doc: &ProjectDocument, fields: serde_json::Value) -> Result<Vec<(f64, f64)>, EditError> {
    doc.preview_automation_points(&patch(doc, 0, fields))
}

#[test]
fn point_preview_commit_reload_and_history_share_one_curve() {
    let mut doc = setup("LINEAR", "0.25", &[(0., 0.), (4., 1.)]);
    let saved = doc.history_state();
    let original = xml(&doc);
    let original_parameter = parameter(&doc);
    let original_csd = [doc.to_csd().unwrap(), doc.to_disk_csd().unwrap()];
    let insertion = patch(
        &doc,
        0,
        json!({"type":"insertPoint","index":1,"time":2,"value":0.19}),
    );
    let expected = [(0., 0.), (2., 0.25), (4., 1.)];
    assert_eq!(doc.preview_automation_points(&insertion).unwrap(), expected);
    assert_eq!(
        original_parameter.preview_points(&insertion.op).unwrap(),
        expected
    );
    assert_eq!(xml(&doc), original);
    assert_eq!(doc.history_state(), saved);
    assert_eq!(insertion.op.label(), "Add Automation Point");
    let committed = doc
        .submit(ProjectOperation::Automation(insertion.clone()))
        .unwrap()
        .unwrap();
    assert_eq!(committed.kind, ChangeKind::Automation);
    assert_ne!(doc.history_state(), saved);
    let authored = parameter(&doc);
    assert_eq!(authored.points, expected);
    assert_eq!(authored.owner, original_parameter.owner);
    assert_eq!(authored.resolution, original_parameter.resolution);
    assert_eq!(authored.fixed, original_parameter.fixed);
    assert_eq!(authored.color, original_parameter.color);
    assert_eq!(parameter(&load(&xml(&doc))).points, expected);
    assert_eq!(
        doc.preview_automation_points(&insertion),
        Err(EditError::StaleRevision)
    );
    let next_csd = [doc.to_csd().unwrap(), doc.to_disk_csd().unwrap()];
    assert_ne!(next_csd, original_csd);

    let redo = doc.replay(&committed.inverse).unwrap();
    assert_eq!(doc.history_state(), saved);
    assert_eq!(xml(&doc), original);
    assert_eq!(
        [doc.to_csd().unwrap(), doc.to_disk_csd().unwrap()],
        original_csd
    );

    let revision = doc.revision();
    let zero = patch(
        &doc,
        0,
        json!({"type":"movePoint","index":0,"time":8,"value":0}),
    );
    assert!(
        doc.submit(ProjectOperation::Automation(zero))
            .unwrap()
            .is_none()
    );
    let invalid = patch(&doc, 0, json!({"type":"deletePoint","index":0}));
    assert_eq!(
        doc.submit(ProjectOperation::Automation(invalid))
            .unwrap_err(),
        EditError::InvalidAutomationTarget
    );
    assert_eq!(doc.revision(), revision);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(parameter(&doc).points, expected);
    assert_eq!(
        [doc.to_csd().unwrap(), doc.to_disk_csd().unwrap()],
        next_csd
    );
}

#[test]
fn point_slots_prevent_reordering_and_keep_legacy_first_coordinates() {
    let mut doc = setup("LINEAR", "-1", &[(1., 0.), (2., 2.), (2., 3.), (4., 4.)]);
    let revision = doc.revision();
    let original = xml(&doc);
    for (edit, expected) in [
        (
            json!({"type":"movePoint","index":2,"time":-1,"value":3.5}),
            vec![(1., 0.), (2., 2.), (2., 3.5), (4., 4.)],
        ),
        (
            json!({"type":"movePoint","index":0,"time":-1,"value":0.5}),
            vec![(1., 0.5), (2., 2.), (2., 3.), (4., 4.)],
        ),
        (
            json!({"type":"insertPoint","index":3,"time":-1,"value":-100}),
            vec![(1., 0.), (2., 2.), (2., 3.), (2., -96.), (4., 4.)],
        ),
        (
            json!({"type":"insertPoint","index":1,"time":4,"value":1.5}),
            vec![(1., 0.), (2., 1.5), (2., 2.), (2., 3.), (4., 4.)],
        ),
        (
            json!({"type":"deletePoint","index":1}),
            vec![(1., 0.), (2., 3.), (4., 4.)],
        ),
    ] {
        assert_eq!(preview(&doc, edit).unwrap(), expected);
    }
    for (row, edit) in [
        (
            0,
            json!({"type":"insertPoint","index":2,"time":2,"value":1.5}),
        ),
        (0, json!({"type":"movePoint","index":99,"time":4,"value":0})),
        (1, json!({"type":"deletePoint","index":1})),
    ] {
        let bad = patch(&doc, row, edit);
        assert_eq!(
            doc.preview_automation_points(&bad),
            Err(EditError::InvalidAutomationTarget)
        );
        assert_eq!(
            doc.submit(ProjectOperation::Automation(bad)).unwrap_err(),
            EditError::InvalidAutomationTarget
        );
    }
    let mut bad = patch(&doc, 0, json!({"type":"deletePoint","index":1}));
    bad.op = Edit::MovePoint {
        owner: parameter(&doc).owner,
        id: ID.into(),
        index: 0,
        time: f64::NAN,
        value: 1.,
    };
    assert_eq!(
        doc.preview_automation_points(&bad),
        Err(EditError::InvalidAutomationTarget)
    );
    assert_eq!(
        doc.submit(ProjectOperation::Automation(bad)).unwrap_err(),
        EditError::InvalidAutomationTarget
    );
    assert_eq!(doc.revision(), revision);
    assert_eq!(xml(&doc), original);
}

#[test]
fn scale_keeps_outside_linear_curve_and_reloads_the_same_anchors() {
    let mut doc = setup("LINEAR", "-1", &[(0., 0.), (2., 2.), (4., 4.)]);
    let scale = patch(
        &doc,
        0,
        json!({"type":"scaleRange","start":1,"end":3,"anchor":1,"factor":0.5}),
    );
    // Live Electron scaleRangeWithAnchors, with the same original points.
    let expected = [(0., 0.), (1., 1.), (1.5, 2.), (2., 3.), (3., 3.), (4., 4.)];
    assert_eq!(doc.preview_automation_points(&scale).unwrap(), expected);
    let change = doc
        .submit(ProjectOperation::Automation(scale))
        .unwrap()
        .unwrap();
    assert_eq!(parameter(&load(&xml(&doc))).points, expected);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(parameter(&doc).points, [(0., 0.), (2., 2.), (4., 4.)]);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(parameter(&doc).points, expected);
}

#[test]
fn move_preserves_ordered_ties_and_corrects_the_outer_side_after_the_destination() {
    let doc = setup("LINEAR", "-1", &[(0., 0.), (2., 2.), (2., 3.), (4., 4.)]);
    let result = preview(
        &doc,
        json!({"type":"moveRange","start":1,"end":3,"delta":1}),
    )
    .unwrap();
    // Electron ends with [(4,4),(4,3.5)], changing the post-destination tail.
    assert_eq!(
        result,
        [
            (0., 0.),
            (1., 1.),
            (2., 1.),
            (3., 2.),
            (3., 3.),
            (4., 3.5),
            (4., 4.)
        ]
    );
}

#[test]
fn nonlinear_anchors_use_the_stored_curve_type() {
    let stepped = setup("STEP", "-1", &[(0., 1.), (2., 2.), (4., 4.)]);
    let stretched = preview(
        &stepped,
        json!({"type":"scaleRange","start":1,"end":3,"anchor":1,"factor":0.5}),
    )
    .unwrap();
    assert_eq!(stretched, [(0., 1.), (1.5, 2.), (4., 4.)]);

    let exponential = setup("EXPONENTIAL", "-1", &[(0., 0.5), (2., 2.), (4., 8.)]);
    let stretched = preview(
        &exponential,
        json!({"type":"scaleRange","start":1,"end":3,"anchor":1,"factor":0.5}),
    )
    .unwrap();
    assert_eq!(
        stretched,
        [(0., 0.5), (1., 1.), (1.5, 2.), (2., 4.), (3., 4.), (4., 8.)]
    );
}

#[test]
fn unrepresentable_split_rejects_atomically_and_empty_or_zero_edits_do_nothing() {
    let mut doc = setup("LINEAR", "1", &[(0., 0.), (4., 3.), (6., 3.)]);
    let xml_before = xml(&doc);
    let history = doc.history_state();
    let revision = doc.revision();
    let divide = patch(
        &doc,
        0,
        json!({"type":"moveRange","start":2,"end":5,"delta":2}),
    );
    assert_eq!(
        doc.preview_automation_points(&divide),
        Err(EditError::InvalidAutomationTarget)
    );
    assert_eq!(
        doc.submit(ProjectOperation::Automation(divide))
            .unwrap_err(),
        EditError::InvalidAutomationTarget
    );
    for noop in [
        json!({"type":"moveRange","start":1,"end":3,"delta":1}),
        json!({"type":"moveRange","start":2,"end":5,"delta":0}),
        json!({"type":"scaleRange","start":2,"end":5,"anchor":2,"factor":1}),
        json!({"type":"shiftRangeValues","start":0,"end":5,"delta":0}),
    ] {
        let request = patch(&doc, 0, noop);
        assert!(
            doc.submit(ProjectOperation::Automation(request))
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(doc.history_state(), history);
    assert_eq!(doc.revision(), revision);
    assert_eq!(xml(&doc), xml_before);
}

fn replay_automation_edit(doc: &mut ProjectDocument, fields: serde_json::Value) {
    let snapshot = |doc: &ProjectDocument| {
        let automation = doc.automation_snapshot();
        (
            xml(doc),
            doc.history_state(),
            automation.layers,
            automation.parameters,
        )
    };
    let before = snapshot(doc);
    let op = ProjectOperation::Automation(patch(doc, 0, fields));
    let change = doc.submit(op).unwrap().unwrap();
    assert_eq!(change.kind, ChangeKind::Automation);
    let after = snapshot(doc);
    assert_ne!(before.0, after.0);
    assert_ne!(before.1, after.1);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(snapshot(doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(snapshot(doc), after);
}

#[test]
fn shifted_values_keep_bounds_quantization_and_outside_points() {
    let mut doc = setup("LINEAR", "0.25", &[(0., 0.), (1., 1.), (2., 12.), (3., 1.)]);
    let shift = json!({"type":"shiftRangeValues","start":1,"end":2,"delta":0.19});
    let expected = [(0., 0.), (1., 1.25), (2., 12.), (3., 1.)];
    assert_eq!(preview(&doc, shift.clone()).unwrap(), expected);
    replay_automation_edit(&mut doc, shift);
    assert_eq!(parameter(&doc).points, expected);
    assert_eq!(parameter(&load(&xml(&doc))).points, expected);
}

#[test]
fn deleting_an_interior_point_replays_without_reassigning_the_line() {
    let mut doc = setup("LINEAR", "0.25", &[(0., 0.), (1., 1.), (2., 12.), (3., 1.)]);
    let layers = doc.automation_snapshot().layers;
    let mut expected = parameter(&doc);
    expected.points.remove(1);
    replay_automation_edit(&mut doc, json!({"type":"deletePoint","index":1}));
    assert_eq!(parameter(&doc), expected);
    assert_eq!(doc.automation_snapshot().layers, layers);
    assert_eq!(parameter(&load(&xml(&doc))).points, expected.points);
}

#[test]
fn selecting_an_assigned_line_restores_the_previous_empty_selection_on_undo() {
    let assigned = setup("LINEAR", "0.25", &[(0., 0.), (1., 1.)]);
    let mut doc = load(&xml(&assigned).replace(
        r#"automationSelectedIndex="0""#,
        r#"automationSelectedIndex="-1""#,
    ));
    let mut expected = doc.automation_snapshot();
    assert_eq!(expected.layers[0].selected, -1);
    expected.layers[0].selected = 0;
    replay_automation_edit(&mut doc, json!({"type":"select"}));
    let selected = doc.automation_snapshot();
    assert_eq!(selected.layers, expected.layers);
    assert_eq!(selected.parameters, expected.parameters);
    assert_eq!(load(&xml(&doc)).automation_snapshot().layers[0].selected, 0);
}

#[test]
fn requests_accept_only_named_author_edits() {
    for op in [
        json!(["movePoint", "owner", "id", 0, 0, 0]),
        json!({"type":"restorePoints","owner":"owner","id":"id","points":[]}),
        json!({"type":"movePoint","owner":"owner","id":"id","index":0,"time":0,"value":0,"extra":0}),
    ] {
        assert!(
            serde_json::from_value::<AutomationPatch>(json!({
                "document":"gain","revision":1,"layer":"layer","op":op,
            }))
            .is_err()
        );
    }
}

#[test]
fn quarter_step_snaps_from_an_exact_zero_minimum_through_effect_xml() {
    let fixture = include_str!("../../../fixtures/mixer-insert-study.blue");
    let source = fixture.replace(
        r#"uniqueId="master-pre-gain" min="0" max="1" value="0.25" bdresolution="-1""#,
        r#"uniqueId="study-gain" min="0" max="1" value="0.25" bdresolution="0.25""#,
    );
    let mut doc = load(&source);
    assert_eq!(parameter(&doc).min, 0.);
    let assignment = patch(&doc, 0, json!({"type":"assign","enable":true}));
    doc.submit(ProjectOperation::Automation(assignment))
        .unwrap()
        .unwrap();
    let request = patch(
        &doc,
        0,
        json!({"type":"insertPoint","index":1,"time":0.5,"value":0.19}),
    );
    let expected = [(0., 0.25), (0.5, 0.25)];
    assert_eq!(doc.preview_automation_points(&request).unwrap(), expected);
    doc.submit(ProjectOperation::Automation(request))
        .unwrap()
        .unwrap();
    assert_eq!(parameter(&doc).points, expected);
    assert_eq!(parameter(&load(&xml(&doc))).points, expected);
}

#[test]
fn an_exact_step_anchor_can_still_change_playback_and_must_be_rejected() {
    let doc = setup(
        "STEP",
        "5",
        &[(0., -6.), (4., -11.), (5., 4.), (8., 4.), (12., 4.)],
    );
    // Before beat two the stored Step is -6, but the descending playback
    // bias makes it evaluate to 0. A flat split evaluates to -5.
    assert_eq!(
        preview(
            &doc,
            json!({"type":"moveRange","start":2,"end":6,"delta":7})
        ),
        Err(EditError::InvalidAutomationTarget)
    );
}

#[test]
fn disjoint_move_preserves_the_inner_anchor_after_stitching_outer_edges() {
    let doc = setup("LINEAR", "-1", &[(0., 0.), (2., 2.), (4., 0.)]);
    let next = preview(
        &doc,
        json!({"type":"moveRange","start":1,"end":3,"delta":4}),
    )
    .unwrap();
    assert!(
        next.windows(3).any(|p| p == [(5., 0.), (5., 1.), (6., 2.)]),
        "{next:?}"
    );
}

#[test]
fn rebasing_a_quantized_ramp_cannot_change_playback_in_the_gap() {
    let mut doc = setup("LINEAR", "1", &[(0., -56.), (28., 12.), (30., 8.)]);
    // At beat 21 the original rounds to -6. Rebasing to (14,-22)
    // would instead quantize the value to -5.
    let before = xml(&doc);
    let op = patch(
        &doc,
        0,
        json!({"type":"moveRange","start":28,"end":42,"delta":-28}),
    );
    assert_eq!(
        doc.preview_automation_points(&op),
        Err(EditError::InvalidAutomationTarget)
    );
    assert_eq!(
        doc.submit(ProjectOperation::Automation(op)).unwrap_err(),
        EditError::InvalidAutomationTarget
    );
    assert_eq!(xml(&doc), before);
}

#[test]
fn decimal_half_step_matches_electron_on_a_disabled_assigned_line() {
    let fixture = include_str!("../../../fixtures/mixer-insert-study.blue");
    let source = fixture.replace(
        r#"uniqueId="master-pre-gain" min="0" max="1" value="0.25" bdresolution="-1""#,
        r#"uniqueId="study-gain" min="0" max="1" value="0.3" bdresolution="0.3""#,
    );
    let mut doc = load(&source);
    let assignment = patch(&doc, 0, json!({"type":"assign","enable":false}));
    doc.submit(ProjectOperation::Automation(assignment))
        .unwrap()
        .unwrap();
    let index = parameter(&doc).points.len();
    let request = patch(
        &doc,
        0,
        json!({"type":"insertPoint","index":index,"time":1,"value":0.15}),
    );
    let preview = doc.preview_automation_points(&request).unwrap();
    assert_eq!(preview.last().unwrap().1, 0.3);
    doc.submit(ProjectOperation::Automation(request))
        .unwrap()
        .unwrap();
    let reloaded = parameter(&load(&xml(&doc)));
    assert_eq!(reloaded.points, preview);
    assert!(!reloaded.enabled);
}

#[test]
fn continuous_mixer_ramps_accept_fractional_marquee_edges_without_distorting_outside_audio() {
    // Two rows from the live Electron Score study, at both viewport sizes.
    for values in [
        [0., -61.7716535433, -5., -20., -40., -61.7716535433],
        [-12., -24., -2., -17., -24., -6.],
    ] {
        let old: Vec<_> = [0., 1.74, 3.68, 5.2, 6.7, 9.65]
            .into_iter()
            .zip(values)
            .collect();
        for (start, end) in [(1.65, 5.31), (1.6, 3.8)] {
            let mut doc = setup("LINEAR", "-1", &old);
            let delta = 0.3799999999999999;
            let edit = patch(
                &doc,
                0,
                json!({"type":"moveRange","start":start,"end":end,"delta":delta}),
            );
            let change = doc
                .submit(ProjectOperation::Automation(edit))
                .unwrap()
                .unwrap();
            let points = parameter(&load(&xml(&doc))).points;
            assert!(points.contains(&(1.74 + delta, values[1])));
            let at = |pts: &[(f64, f64)], x: f64| {
                let i = pts.partition_point(|p| p.0 <= x);
                let (a, b) = pts[i - 1];
                let (c, d) = pts[i];
                b + (d - b) / (c - a) * (x - a)
            };
            for i in 1..965 {
                let x = i as f64 / 100.;
                if x < start || x > end + delta {
                    assert!((at(&old, x) - at(&points, x)).abs() < 1e-12);
                }
            }
            doc.replay(&change.inverse).unwrap();
            assert_eq!(parameter(&doc).points, old);
        }
    }
}
