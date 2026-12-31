use blue_data::project::{
    ArrangementEdit, BsbEdit, BsbInterface, BsbKind, EditError, ProjectDocument, ProjectOperation,
};

const XML: &str = include_str!("../../../fixtures/bsb-controls.blue");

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
fn builder_drafts_replay_all_code_buffers_without_replacing_widgets() {
    use blue_data::project::{InstrumentEdit, ProjectEdit};
    let mut doc = load(XML);
    let row = doc.instrument_targets().remove(0);
    assert_eq!(row.always_on.as_deref(), Some(""));
    let before = (save(&doc), state(&doc), doc.history_state());
    let edit = ProjectEdit {
        instrument: Some(InstrumentEdit {
            target: row.id.clone(),
            text: row.text.unwrap().replace("440", "330"),
            always_on: Some("; Running <gain>".into()),
            global_orc: Some("; Global controls <gain>".into()),
            global_sco: Some("; Global score".into()),
            comment: Some("Δ\t&\n".into()),
        }),
        ..Default::default()
    };
    let op = ProjectOperation::Text(doc.patch(None, edit));
    let change = doc.submit(op).unwrap().unwrap();
    let after = save(&doc);
    assert_eq!(state(&doc), before.1);
    let csd = doc.to_csd().unwrap();
    assert!(csd.contains("; Running gk_blue_auto0") && csd.contains(", 330"));
    let reopened = load(&after);
    assert_eq!(reopened.to_csd().unwrap(), csd);
    assert_eq!(save(&reopened), after);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!((save(&doc), state(&doc), doc.history_state()), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), after);
}

#[test]
fn a_new_always_on_name_cannot_collide_or_publish_sibling_edits() {
    use blue_data::project::{InstrumentEdit, ProjectEdit};
    let xml = XML.replace(r#"arrangementId="1""#,r#"arrangementId="Lead""#)
        .replace("</arrangement>",r#"<instrumentAssignment arrangementId="Lead_alwaysOn" isEnabled="true"><instrument type="blue.orchestra.GenericInstrument"/></instrumentAssignment></arrangement>"#);
    let mut doc = load(&xml);
    let before = (save(&doc), doc.revision());
    for (index, error) in [
        EditError::ArrangementGeneratedId,
        EditError::MissingInstrumentTarget,
    ]
    .into_iter()
    .enumerate()
    {
        let edit = ProjectEdit {
            title: Some("Rejected".into()),
            instrument: Some(InstrumentEdit {
                target: doc.instrument_targets()[index].id.clone(),
                text: "; new code".into(),
                always_on: Some("k1 init 1".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(doc.edit(edit).unwrap_err(), error);
        assert_eq!((save(&doc), doc.revision()), before);
    }
}

#[test]
fn a_widget_expanding_into_always_on_code_cannot_claim_an_existing_name() {
    use blue_data::project::{InstrumentEdit, ProjectEdit};
    let xml=XML.replace(r#"arrangementId="1""#,r#"arrangementId="Lead""#)
        .replace("<value>Example</value>", "<value/>")
        .replace("</instrument>", "<alwaysOnInstrumentText>&lt;desc&gt;</alwaysOnInstrumentText></instrument>")
        .replace("</arrangement>",r#"<instrumentAssignment arrangementId="Lead_alwaysOn" isEnabled="true"><instrument type="blue.orchestra.GenericInstrument"><instrumentText>kOne init 2</instrumentText></instrument></instrumentAssignment></arrangement>"#)
        .replace(r#"<preset name="Loud" uniqueId="loud">"#,r#"<preset name="Loud" uniqueId="loud"><setting name="desc">kOne init 1</setting>"#);
    let mut doc = load(&xml);
    let prior = (save(&doc), doc.revision());
    let row = doc.instrument_targets().remove(0);
    let edit = ProjectEdit {
        instrument: Some(InstrumentEdit {
            target: row.id,
            text: row.text.unwrap(),
            always_on: Some("kOne init 1".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(
        doc.edit(edit).unwrap_err(),
        EditError::ArrangementGeneratedId
    );
    for edit in [
        BsbEdit::SetText {
            widget: "note".into(),
            value: "kOne init 1".into(),
        },
        BsbEdit::Recall {
            preset: "loud".into(),
        },
    ] {
        assert_eq!(
            doc.submit(op(&doc, edit)).unwrap_err(),
            EditError::ArrangementGeneratedId
        );
    }
    assert_eq!((save(&doc), doc.revision()), prior);
}

#[test]
fn slider_preview_and_committed_bank_value_share_the_same_grid() {
    let mut doc = load(XML);
    let ui = state(&doc);
    let BsbKind::SliderBank {
        resolution,
        min,
        max,
        ..
    } = &ui.widgets.iter().find(|w| w.id == "H-bank").unwrap().kind
    else {
        panic!()
    };
    let snap = |v| resolution.snap_slider(v, *min, *max);
    assert_eq!(snap(f64::NAN), None);
    assert_eq!(snap(-1.), Some(0.));
    assert_eq!(snap(1.4), Some(1.));
    for v in [0.0625, 0.435, 0.63, 0.9375] {
        let edit = BsbEdit::SetSlider {
            widget: "H-bank".into(),
            index: 0,
            value: v,
        };
        doc.submit(op(&doc, edit)).unwrap();
        let ui = state(&doc);
        let BsbKind::SliderBank { sliders, .. } =
            &ui.widgets.iter().find(|w| w.id == "H-bank").unwrap().kind
        else {
            panic!()
        };
        assert_eq!(snap(v), Some(sliders[0].value));
    }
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

#[test]
fn channel_assignment_and_pad_resize_replay_on_the_same_widgets() {
    let mut doc = load(&XML.replacen(
        "<score>",
        "<mixer><subChannels><channel><name>Bus</name></channel></subChannels></mixer><score>",
        1,
    ));
    let target = doc.instrument_targets()[0].id.clone();
    let snapshot = |doc: &ProjectDocument| {
        (
            save(doc),
            doc.history_state(),
            doc.bsb_interface(&target).unwrap(),
        )
    };
    for edit in [
        BsbEdit::SetChannel {
            widget: "out".into(),
            channel: "Bus".into(),
        },
        BsbEdit::ResizeFrom {
            widget: "pad".into(),
            x: 24,
            y: 22,
            width: Some(200),
            height: Some(154),
        },
    ] {
        let before = snapshot(&doc);
        let change = doc.submit(op(&doc, edit)).unwrap().unwrap();
        let after = snapshot(&doc);
        assert_ne!(before.0, after.0);
        assert_ne!(before.1, after.1);
        assert_eq!(state(&load(&after.0)), after.2);
        let redo = doc.replay(&change.inverse).unwrap();
        assert_eq!(snapshot(&doc), before);
        doc.replay(&redo.inverse).unwrap();
        assert_eq!(snapshot(&doc), after);
    }

    let interface = state(&doc);
    let widget = |id: &str| interface.widgets.iter().find(|w| w.id == id).unwrap();
    assert!(matches!(&widget("out").kind,
        BsbKind::SubChannelDropdown {channel_output, ..} if channel_output == "Bus"));
    let pad = widget("pad");
    assert_eq!((pad.x, pad.y), (24, 22));
    assert!(matches!(
        pad.kind,
        BsbKind::XyController {
            width: 200,
            height: 154,
            ..
        }
    ));
}

#[test]
fn bundled_patterns_bass_drum_tuning_survives_reopen_undo_and_redo_in_both_profiles() {
    fn profiles(doc: &ProjectDocument) -> [String; 2] {
        [doc.to_csd().unwrap(), doc.to_disk_csd().unwrap()]
    }

    let mut doc = load(include_str!(
        "../../../../examples/general/patternsLayerGroupExample.blue"
    ));
    let instrument = doc.instrument_targets().remove(0);
    assert_eq!(instrument.name, "b909");
    let before = save(&doc);
    let original = profiles(&doc);
    let initial = doc.history_state();
    let tune = state(&doc)
        .widgets
        .into_iter()
        .find(|w| w.name == "bd_tune")
        .unwrap();
    let edit = BsbEdit::SetValue {
        widget: tune.id,
        value: 0.625,
    };
    let change = doc.submit(op(&doc, edit)).unwrap().unwrap();
    let edited = save(&doc);
    let updated = profiles(&doc);
    let committed = doc.history_state();
    assert_ne!(initial, committed);
    for (old, new) in original.iter().zip(&updated) {
        assert_eq!(old.matches(" init 0.33826926").count(), 1);
        assert!(old.replace(" init 0.33826926", " init 0.625") == *new);
    }

    let reopened = load(&edited);
    let ui = state(&reopened);
    let knob = ui.widgets.iter().find(|w| w.name == "bd_tune").unwrap();
    let BsbKind::Knob { value, binding, .. } = &knob.kind else {
        panic!("expected the b909 bass drum tuning knob");
    };
    assert_eq!(*value, 0.625);
    assert_eq!(binding.parameter_id.as_deref(), Some("2058652931"));
    assert_eq!(binding.fixed_value, Some(0.625));
    assert!(save(&reopened) == edited);
    assert!(profiles(&reopened) == updated);

    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), initial);
    assert_eq!(doc.instrument_targets()[0].id, instrument.id);
    assert!(save(&doc) == before);
    assert!(profiles(&doc) == original);

    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.history_state(), committed);
    assert_eq!(doc.instrument_targets()[0].id, instrument.id);
    assert!(save(&doc) == edited);
    assert!(profiles(&doc) == updated);
}

#[test]
fn descending_legacy_line_cannot_bypass_recall_validation_as_a_noop() {
    let xml=XML.replace("<points>0,0 0.25,1 1,0</points>", r#"<linePoint x="0" y="0"/><linePoint x="0.75" y="1"/><linePoint x="0.5" y="0"/><linePoint x="1" y="0"/>"#)
      .replace(r#"<setting name="partials">"#, r#"<setting name="envelope">version=2@_@curve:0:0:0.75:1:0.5:0:1:0</setting><setting name="partials">"#);
    let mut doc = load(&xml);
    let before = (save(&doc), doc.revision(), doc.history_state());
    let recall = op(
        &doc,
        BsbEdit::Recall {
            preset: "loud".into(),
        },
    );
    assert!(doc.submit(recall).is_err());
    assert_eq!((save(&doc), doc.revision(), doc.history_state()), before);
}

#[test]
fn root_id_does_not_shadow_a_nested_control() {
    let mut doc = load(&XML.replacen(r#"BSBGroup">"#, r#"BSBGroup" uniqueId="gain-control">"#, 1));
    let before = save(&doc);
    assert_eq!(before.matches(r#"uniqueId="gain-control""#).count(), 2);
    let change = doc.submit(op(&doc, gain(0.5))).unwrap().unwrap();
    assert!(doc.to_csd().unwrap().contains("gk_blue_auto0 init 0.5"));
    assert_eq!(save(&doc).matches(r#"uniqueId="gain-control""#).count(), 2);
    doc.replay(&change.inverse).unwrap();
    assert_eq!(save(&doc), before);
}
