use blue_data::project::{
    ArrangementEdit, BsbEdit, BsbInterface, BsbKind, EditError, ProjectDocument, ProjectOperation,
};

const XML: &str = include_str!("bsb-controls.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "controls.blue", "fixture");
    assert!(report.ok, "{report:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn state(doc: &ProjectDocument) -> BsbInterface {
    doc.bsb_interface(&doc.instrument_targets()[0].id).unwrap()
}

fn op(doc: &ProjectDocument, edit: BsbEdit) -> ProjectOperation {
    ProjectOperation::Arrangement(doc.arrangement_patch(ArrangementEdit::Bsb {
        target: doc.instrument_targets()[0].id.clone(),
        edit,
    }))
}

fn gain(value: f64) -> BsbEdit {
    BsbEdit::SetValue {
        widget: "gain-control".into(),
        value,
    }
}

#[test]
fn one_nested_change_updates_only_its_bound_value_and_round_trips() {
    let mut doc = load(XML);
    let before = state(&doc);
    let saved = doc.history_state();
    let target = doc.instrument_targets()[0].id.clone();
    let original = save(&doc);
    let csd = doc.to_csd().unwrap();
    let stale = op(&doc, gain(0.75));
    assert!(doc.submit(op(&doc, gain(0.25))).unwrap().is_none());
    assert_eq!(saved, doc.history_state());
    let change = doc.submit(op(&doc, gain(0.5))).unwrap().unwrap();
    assert_ne!(doc.history_state(), saved);
    let after = doc.bsb_interface(&target).unwrap();
    assert_eq!(&after.widgets[1..], &before.widgets[1..]);
    let BsbKind::Group {
        children,
        width,
        height,
        ..
    } = &after.widgets[0].kind
    else {
        panic!()
    };
    assert_eq!((*width, *height), (20, 20));
    let BsbKind::Knob {
        value,
        width,
        binding,
        ..
    } = &children[0].kind
    else {
        panic!()
    };
    assert_eq!((*width, *value), (60, 0.5));
    assert_eq!(binding.parameter_id.as_deref(), Some("gain-id"));
    assert_eq!(binding.fixed_value, Some(0.5));
    assert!(after.preset_modified);
    let updated = doc.to_csd().unwrap();
    assert!(csd.contains("gk_blue_auto0 init 0.25"));
    assert!(updated.contains("gk_blue_auto0 init 0.5"));
    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    let reopened = load(&save(&doc));
    assert_eq!(state(&reopened), after);
    assert_eq!(reopened.to_csd().unwrap(), updated);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(save(&doc), original);
    assert_eq!(doc.history_state(), saved);
    assert_eq!(doc.bsb_interface(&target).unwrap(), before);
    let rev = doc.revision();
    for invalid in [
        gain(f64::NAN),
        gain(2.0),
        BsbEdit::SetValue {
            widget: "wave".into(),
            value: 0.5,
        },
    ] {
        assert_eq!(
            doc.submit(op(&doc, invalid)).unwrap_err(),
            EditError::InvalidBsbValue
        );
    }
    assert_eq!(doc.revision(), rev);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(state(&doc), after);
}

#[test]
fn explicit_write_recovers_a_different_fixed_value_and_undo_restores_it() {
    let mut doc = load(&XML.replace(r#"value="0.25""#, r#"value="0.75""#));
    let before = save(&doc);
    assert!(doc.to_csd().unwrap().contains("gk_blue_auto0 init 0.75"));
    let change = doc.submit(op(&doc, gain(0.25))).unwrap().unwrap();
    assert!(doc.to_csd().unwrap().contains("gk_blue_auto0 init 0.25"));
    assert!(doc.submit(op(&doc, gain(0.25))).unwrap().is_none());
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(save(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert!(doc.to_csd().unwrap().contains("gk_blue_auto0 init 0.25"));
}

#[test]
fn reject_ambiguous_subchannels_and_deletion_of_a_pinned_origin() {
    let mut doc = load(&XML .replacen("<score>", "<mixer><subChannels><channel><name>Bus</name></channel><channel><name>Bus</name></channel></subChannels></mixer><score>", 1)
        .replace("rightBound=\"true\"", "rightBound=\"false\""));
    let before = (save(&doc), doc.revision());
    assert_eq!(state(&doc).channels, ["Master"]);
    let route = BsbEdit::SetChannel {
        widget: "out".into(),
        channel: "Bus".into(),
    };
    let line = BsbEdit::SetLine {
        widget: "envelope".into(),
        index: 0,
        points: vec![],
    };
    assert_eq!(
        doc.submit(op(&doc, route)).unwrap_err(),
        EditError::InvalidBsbChannel
    );
    assert_eq!(
        doc.submit(op(&doc, line)).unwrap_err(),
        EditError::InvalidBsbValue
    );
    assert_eq!((save(&doc), doc.revision()), before);
}

#[test]
fn a_continuous_slider_reuses_the_exact_submitted_value() {
    let mut doc = load(&XML.replace(
        "<value>0.1</value><bdresolution>0.05",
        "<minimum>-1</minimum><value>0.1</value><bdresolution>-1",
    ));
    let edit = BsbEdit::SetValue {
        widget: "amount".into(),
        value: 0.1,
    };
    assert!(doc.submit(op(&doc, edit)).unwrap().is_none());
}

#[test]
fn preset_changes_multiple_members_once_and_late_errors_publish_nothing() {
    let recall = || BsbEdit::Recall {
        preset: "loud".into(),
    };
    let mut doc = load(XML);
    let original = save(&doc);
    let change = doc.submit(op(&doc, recall())).unwrap().unwrap();
    let current = save(&doc);
    let ui = state(&doc);
    assert_eq!(ui.selected_preset_id.as_deref(), Some("loud"));
    assert!(!ui.preset_modified);
    assert!(doc.submit(op(&doc, recall())).unwrap().is_none());
    let csd = doc.to_csd().unwrap();
    assert!(csd.contains("gk_blue_auto0 init 0.5"));
    assert!(csd.contains("; other controls 0.75 0.75 0.75 0.25 2 "));
    assert_eq!(load(&current).to_csd().unwrap(), csd);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(save(&doc), original);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), current);
    let mut invalid = load(&XML.replace("0.75:0.25</setting>", "0.75:bad</setting>"));
    let prior = (save(&invalid), invalid.revision());
    assert!(invalid.submit(op(&invalid, recall())).is_err());
    assert_eq!((save(&invalid), invalid.revision()), prior);
}

#[test]
fn performance_edits_restore_text_arrays_curves_and_preset_metadata() {
    let mut doc = load(XML);
    for edit in [
        BsbEdit::SetText {
            widget: "note".into(),
            value: "A & B λ".into(),
        },
        BsbEdit::SetText {
            widget: "sample".into(),
            value: "a path/音.wav".into(),
        },
        BsbEdit::SetChecked {
            widget: "tone".into(),
            checked: false,
        },
        BsbEdit::SelectItem {
            widget: "wave".into(),
            item: "square".into(),
        },
        BsbEdit::SetValue {
            widget: "mix".into(),
            value: 0.82,
        },
        BsbEdit::SetSlider {
            widget: "H-bank".into(),
            index: 1,
            value: 0.125,
        },
        BsbEdit::SetSlider {
            widget: "V-bank".into(),
            index: 0,
            value: 0.875,
        },
        BsbEdit::SetXy {
            widget: "pad".into(),
            x: 0.1,
            y: 0.9,
        },
        BsbEdit::SetLine {
            widget: "envelope".into(),
            index: 0,
            points: vec![(0., 0.), (0.6, 0.5), (1., 0.)],
        },
    ] {
        let original = save(&doc);
        let changed = doc.submit(op(&doc, edit)).unwrap().unwrap();
        let after = save(&doc);
        assert_ne!(after, original);
        let reloaded = load(&after);
        assert_eq!(state(&doc), state(&reloaded));
        assert_eq!(doc.to_csd().unwrap(), reloaded.to_csd().unwrap());
        let redo = doc.replay(&changed.inverse).unwrap();
        assert_eq!(save(&doc), original);
        doc.replay(&redo.inverse).unwrap();
        assert_eq!(save(&doc), after);
    }
}

#[test]
fn midi_example_recalls_legacy_relative_values_and_undo_restores_them() {
    let mut doc = load(include_str!(
        "../../../../examples/features/blueLiveMidi.blue"
    ));
    let snapshot = save(&doc);
    let edit = BsbEdit::Recall {
        preset: "-2120470317".into(),
    };
    let change = doc.submit(op(&doc, edit)).unwrap().unwrap();
    let ui = state(&doc);
    let cut = ui.widgets.iter().find(|w| w.name == "cutoff").unwrap();
    let BsbKind::Knob { value, binding, .. } = &cut.kind else {
        panic!()
    };
    assert_eq!(*value, 1000.);
    assert_eq!(binding.fixed_value, Some(1000.));
    assert_eq!(state(&load(&save(&doc))), ui);
    doc.replay(&change.inverse).unwrap();
    assert_eq!(save(&doc), snapshot);
}
