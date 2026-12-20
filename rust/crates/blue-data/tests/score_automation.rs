use blue_data::project::{
    AutomationEdit as Edit, ChangeKind, EditError, ProjectChange, ProjectDocument, ProjectOperation,
};

const GAIN: &str = include_str!("../../../fixtures/automation-gain.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut d = ProjectDocument::default();
    let report = d.load_xml(xml, "gain.blue", "gain");
    assert!(report.ok, "{report:?}");
    d
}
fn save(d: &ProjectDocument) -> String {
    d.project().unwrap().save_xml()
}
fn edit(d: &ProjectDocument, row: usize, op: Edit) -> ProjectOperation {
    ProjectOperation::Automation(
        d.automation_patch(d.automation_snapshot().layers[row].id.clone(), op),
    )
}
fn apply(d: &mut ProjectDocument, row: usize, op: Edit) -> ProjectChange {
    let patch = edit(d, row, op);
    let change = d.submit(patch).unwrap().unwrap();
    assert_eq!(change.kind, ChangeKind::Automation);
    change
}
fn assign(d: &ProjectDocument, id: &str) -> Edit {
    let p = d
        .automation_snapshot()
        .parameters
        .into_iter()
        .find(|p| p.id == id)
        .unwrap();
    Edit::Assign {
        owner: p.owner,
        id: p.id,
        enable: true,
    }
}

#[test]
fn reassignment_and_explicit_move_preserve_distinct_color_semantics() {
    let mut d = load(GAIN);
    let op = assign(&d, "study-gain");
    let Edit::Assign {
        ref owner, ref id, ..
    } = op
    else {
        unreachable!()
    };
    let stale = edit(&d, 0, op.clone());
    let original = save(&d);
    let first = apply(&mut d, 0, op.clone());
    let initial = save(&d);
    assert_ne!(initial, original);
    assert_eq!(d.submit(stale).unwrap_err(), EditError::StaleRevision);
    let color = apply(
        &mut d,
        0,
        Edit::Color {
            owner: owner.clone(),
            id: id.clone(),
            color: 0x123456,
        },
    );
    let colored = save(&d);
    let from = d.automation_snapshot().layers[0].id.clone();
    let moved = apply(
        &mut d,
        1,
        Edit::Move {
            owner: owner.clone(),
            id: id.clone(),
            from,
        },
    );
    let state = d.automation_snapshot();
    assert_eq!(
        state.parameters.iter().find(|p| p.id == *id).unwrap().color,
        Some(0x123456)
    );
    assert!(state.layers[0].ids.is_empty());
    assert_eq!(state.layers[1].selected, 0);
    let redo = d.replay(&moved.inverse).unwrap();
    assert_eq!(save(&d), colored);
    let rejected = edit(
        &d,
        1,
        Edit::Assign {
            owner: "wrong".into(),
            id: id.clone(),
            enable: true,
        },
    );
    assert_eq!(
        d.submit(rejected).unwrap_err(),
        EditError::InvalidAutomationTarget
    );
    let noop = edit(&d, 0, op.clone());
    assert!(d.submit(noop).unwrap().is_none());
    let undo = d.replay(&redo.inverse).unwrap();
    d.replay(&undo.inverse).unwrap();
    let reassigned = apply(&mut d, 1, op.clone());
    assert_eq!(
        d.automation_snapshot()
            .parameters
            .iter()
            .find(|p| p.id == *id)
            .unwrap()
            .color,
        Some(0x20dd00)
    );
    assert!(d.replay(&redo.inverse).is_err());
    let cleared = apply(&mut d, 1, Edit::Clear);
    let gain = d
        .automation_snapshot()
        .parameters
        .into_iter()
        .find(|p| p.id == *id)
        .unwrap();
    assert!(!gain.enabled);
    assert_eq!(gain.points.len(), 4);
    for change in [cleared, reassigned, color, first] {
        d.replay(&change.inverse).unwrap();
    }
    assert_eq!(save(&d), original);
}

#[test]
fn multiple_references_are_repaired_only_by_a_deliberate_assignment() {
    let mut d=load(&GAIN.replace("<soundLayer name=\"Layer 1\">","<soundLayer name=\"Layer 1\"><parameterId>study-gain</parameterId><parameterId>missing</parameterId>").replace("<soundLayer name=\"Layer 2\"/>","<soundLayer name=\"Layer 2\"><parameterId>study-gain</parameterId></soundLayer>"));
    let original = save(&d);
    let bad = edit(&d, 0, Edit::Clear);
    assert_eq!(
        d.submit(bad).unwrap_err(),
        EditError::InvalidAutomationTarget
    );
    assert_eq!(save(&d), original);
    let cleanup = apply(&mut d, 0, Edit::Cleanup);
    let op = assign(&d, "study-gain");
    let repair = apply(&mut d, 1, op);
    assert!(d.automation_snapshot().layers[0].ids.is_empty());
    d.replay(&repair.inverse).unwrap();
    d.replay(&cleanup.inverse).unwrap();
    assert_eq!(save(&d), original);
}

#[test]
fn selected_id_uses_reference_punctuation_order_and_preserves_unknown_collation() {
    for (id, ids) in [
        ("param_2", vec!["param_2", "param-1"]),
        ("é", vec!["param-1", "é"]),
    ] {
        let mut d=load(&GAIN.replace("<soundLayer name=\"Layer 2\"/>",&format!(r#"<soundLayer name="Layer 2" automationSelectedIndex="0"><parameterId>param-1</parameterId><parameterId>{id}</parameterId></soundLayer>"#)));
        let layer = &d.automation_snapshot().layers[1];
        assert_eq!(layer.ids, ids);
        assert_eq!(layer.selected, 0);
        assert_eq!(load(&save(&d)).automation_snapshot().layers[1].ids, ids);
        if !id.is_ascii() {
            let bad = edit(&d, 1, Edit::Cleanup);
            assert_eq!(
                d.submit(bad).unwrap_err(),
                EditError::InvalidAutomationTarget
            );
        }
    }
}

#[test]
fn wrong_track_cannot_claim_a_linked_source() {
    let mut d = load(include_str!("../../../fixtures/mixer-track-audio.blue"));
    let state = d.automation_snapshot();
    let p = state
        .parameters
        .iter()
        .find(|p| p.track.as_ref() == Some(&state.layers[0].id) && p.menu)
        .unwrap();
    let op = assign(&d, &p.id);
    let bad = edit(&d, 1, op.clone());
    assert_eq!(
        d.submit(bad).unwrap_err(),
        EditError::InvalidAutomationTarget
    );
    apply(&mut d, 0, op);
    assert_eq!(
        d.automation_snapshot().layers[0].ids,
        std::slice::from_ref(&p.id)
    );
}

#[test]
fn nested_layer_reassignment_selects_without_reordering_collation_ties() {
    let score = include_str!("../../../fixtures/targets.blue")
        .split_once("<score>")
        .unwrap()
        .1;
    let xml = format!("{}<score>{score}", GAIN.split_once("<score>").unwrap().0)
        .replace(r#"<soundLayer name="Inner">"#, r#"<soundLayer name="Inner" automationSelectedIndex="1"><parameterId>study-gain</parameterId><parameterId>STUDY-GAIN</parameterId>"#);
    let mut d = load(&xml);
    let original = save(&d);
    let op = assign(&d, "study-gain");
    let change = apply(&mut d, 1, op.clone());
    let nested = &d.automation_snapshot().layers[1];
    assert_eq!(nested.ids, ["study-gain", "STUDY-GAIN"]);
    assert_eq!(nested.selected, 0);
    let noop = edit(&d, 1, op);
    assert!(d.submit(noop).unwrap().is_none());
    assert_eq!(
        load(&save(&d)).automation_snapshot().layers[1].ids,
        nested.ids
    );
    d.replay(&change.inverse).unwrap();
    assert_eq!(save(&d), original);
}
