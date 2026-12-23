//! Control edits never ask the host to stop. The history classification says
//! whether every changed value has a channel in a running pass.
use blue_data::project::{
    ArrangementEdit, BlueX7Edit, BsbEdit, BsbGridStyle, BsbPosition, BsbPresetEdit,
    LiveControlError, LiveEdit, ProjectDocument, ProjectOperation,
};

const XML: &str = include_str!("../../../fixtures/bsb-controls.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "controls.blue", "control-edits");
    assert!(report.ok, "{report:?}");
    doc
}

fn submit(doc: &mut ProjectDocument, edit: BsbEdit) -> blue_data::project::ProjectChange {
    let target = doc.instrument_targets()[0].id.clone();
    let patch = doc.arrangement_patch(ArrangementEdit::Bsb { target, edit });
    doc.submit(ProjectOperation::Arrangement(patch))
        .unwrap()
        .unwrap()
}

/// Exhaustive on purpose: a new edit variant must be classified here.
fn expected(edit: &BsbEdit) -> Option<LiveEdit> {
    use BsbEdit::*;
    match edit {
        SetValue { .. }
        | SetChecked { .. }
        | SelectItem { .. }
        | SetSlider { .. }
        | SetX { .. }
        | SetY { .. }
        | SetXy { .. } => Some(LiveEdit::Manual),
        // Stored presets have nothing to hear.
        Presets { .. } => Some(LiveEdit::Stored),
        SetText { .. } | SetChannel { .. } | SetLine { .. } | Recall { .. } => {
            Some(LiveEdit::Compiled)
        }
        MakeGroup { .. }
        | BreakGroup { .. }
        | PasteWidgets { .. }
        | AddWidget { .. }
        | RemoveWidgets { .. }
        | RenameWidget { .. }
        | MoveWidgets { .. }
        | ResizeFrom { .. }
        | Resize { .. }
        | SetGrid { .. }
        | SetProperty { .. }
        | DropdownItem { .. }
        | LineDefinition { .. } => None,
    }
}

#[test]
fn every_value_variant_is_a_control_edit_for_commit_undo_and_redo() {
    // The fixture's gain knob is the only widget with a bound parameter.
    let bound = load(XML);
    let text = |widget: &str| BsbEdit::SetText {
        widget: widget.into(),
        value: "changed".into(),
    };
    let edits = [
        BsbEdit::SetValue {
            widget: "gain-control".into(),
            value: 0.5,
        },
        text("note"),
        text("sample"),
        BsbEdit::SetLine {
            widget: "envelope".into(),
            index: 0,
            points: vec![(0., 0.), (0.6, 0.5), (1., 0.)],
        },
        BsbEdit::Recall {
            preset: "loud".into(),
        },
        BsbEdit::Presets {
            edit: BsbPresetEdit::AddFolder {
                parent: vec![],
                name: "Extra".into(),
            },
        },
        BsbEdit::SetGrid {
            style: BsbGridStyle::Dot,
            width: 9,
            height: 9,
            snap: true,
        },
        BsbEdit::RemoveWidgets {
            widgets: vec!["head".into()],
        },
        BsbEdit::MoveWidgets {
            positions: vec![BsbPosition {
                widget: "head".into(),
                x: 3,
                y: 4,
            }],
        },
    ];
    for edit in edits {
        let mut doc = bound.clone();
        let class = expected(&edit);
        let change = submit(&mut doc, edit.clone());
        assert_eq!(change.inverse.live_edit(), class, "{edit:?}");
        let undo = doc.replay(&change.inverse).unwrap();
        assert_eq!(undo.inverse.live_edit(), class, "undo {edit:?}");
        let redo = doc.replay(&undo.inverse).unwrap();
        assert_eq!(redo.inverse.live_edit(), class, "redo {edit:?}");
    }
    // Value widgets without an automatable binding are compiled text.
    for edit in [
        BsbEdit::SetChecked {
            widget: "tone".into(),
            checked: false,
        },
        BsbEdit::SelectItem {
            widget: "wave".into(),
            item: "square".into(),
        },
        BsbEdit::SetSlider {
            widget: "H-bank".into(),
            index: 0,
            value: 0.5,
        },
        BsbEdit::SetX {
            widget: "pad".into(),
            value: 0.5,
        },
        BsbEdit::SetY {
            widget: "pad".into(),
            value: 0.5,
        },
        BsbEdit::SetXy {
            widget: "pad".into(),
            x: 0.5,
            y: 0.5,
        },
    ] {
        let mut doc = bound.clone();
        let change = submit(&mut doc, edit.clone());
        assert_eq!(
            change.inverse.live_edit(),
            Some(LiveEdit::Compiled),
            "{edit:?}"
        );
    }
}

#[test]
fn a_mixed_recall_writes_the_live_part_and_reports_the_rest() {
    let mut doc = load(XML);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let before = plan.live_state(&doc).unwrap();
    let change = submit(
        &mut doc,
        BsbEdit::Recall {
            preset: "loud".into(),
        },
    );
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Compiled));
    let update = before.update_to(&plan.live_state(&doc).unwrap()).unwrap();
    assert_eq!(
        update
            .values
            .iter()
            .map(|v| (v.parameter_id.as_str(), v.value))
            .collect::<Vec<_>>(),
        [("gain-id", 0.5)]
    );
    assert_eq!(update.deferred, None);
}

#[test]
fn a_value_without_a_live_reader_is_deferred_and_later_revisions_continue() {
    // A disabled instrument has no channel in the pass.
    let xml = XML.replacen(r#"isEnabled="true""#, r#"isEnabled="false""#, 1);
    assert_ne!(xml, XML);
    let mut doc = load(&xml);
    let plan = doc.to_realtime_engine_plan().unwrap();
    let before = plan.live_state(&doc).unwrap();
    submit(
        &mut doc,
        BsbEdit::SetValue {
            widget: "gain-control".into(),
            value: 0.5,
        },
    );
    let after = plan.live_state(&doc).unwrap();
    let update = before.update_to(&after).unwrap();
    assert!(update.values.is_empty());
    assert_eq!(update.deferred, Some(LiveControlError::Unsupported));
    // A host that could not project an edit keeps its state at the new revision.
    submit(
        &mut doc,
        BsbEdit::SetText {
            widget: "note".into(),
            value: "next".into(),
        },
    );
    let later = plan.live_state(&doc).unwrap();
    assert!(after.update_to(&later).unwrap().values.is_empty());
    let skipped = before.at_revision(doc.revision() - 1);
    assert!(skipped.update_to(&later).is_ok());
}

#[test]
fn blue_x7_reset_is_always_a_control_edit() {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml("<blueData/>", "x7.blue", "x7").ok);
    let patch = doc.arrangement_patch(ArrangementEdit::AddBlueX7 {});
    doc.submit(ProjectOperation::Arrangement(patch)).unwrap();
    let target = doc.instrument_targets()[0].id.clone();
    let edit = |doc: &mut ProjectDocument, edit| {
        let patch = doc.arrangement_patch(ArrangementEdit::BlueX7 {
            target: target.clone(),
            edit,
        });
        doc.submit(ProjectOperation::Arrangement(patch))
            .unwrap()
            .unwrap()
            .inverse
            .live_edit()
    };
    assert_eq!(
        edit(
            &mut doc,
            BlueX7Edit::SetControl {
                key: "common.algorithm".into(),
                value: 5,
            }
        ),
        Some(LiveEdit::Manual)
    );
    assert_eq!(
        edit(&mut doc, BlueX7Edit::ResetVoice {}),
        Some(LiveEdit::Manual)
    );
}
