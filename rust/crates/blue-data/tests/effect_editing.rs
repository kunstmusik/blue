use blue_data::project::{
    BsbEdit, BsbKind, BsbProperty, ChangeKind, EditError, EffectEdit, EffectSnapshot, MixerEdit,
    MixerPatch, MixerTap, ProjectChange, ProjectDocument, ProjectOperation,
};

const STUDY: &str = include_str!("../../../fixtures/mixer-insert-study.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "effect.blue", "effect");
    assert!(report.ok, "{report:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn gains(doc: &ProjectDocument) -> (String, String) {
    let mixer = doc.mixer_snapshot();
    let master = mixer.channels.last().unwrap();
    (master.pre[0].id.clone(), master.post[0].id.clone())
}

fn submit(doc: &mut ProjectDocument, edit: MixerEdit) -> Result<Option<ProjectChange>, EditError> {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
}

fn batch(target: &str, edits: Vec<EffectEdit>) -> MixerEdit {
    MixerEdit::EditEffect {
        target: target.to_owned(),
        edits,
    }
}

fn knob(value: f64) -> EffectEdit {
    EffectEdit::Widget {
        edit: BsbEdit::SetValue {
            widget: "pre-knob".into(),
            value,
        },
    }
}

fn definition(snapshot: EffectSnapshot) -> EffectEdit {
    EffectEdit::Definition {
        name: snapshot.name,
        inputs: snapshot.inputs,
        outputs: snapshot.outputs,
        modern: snapshot.modern,
        code: snapshot.code,
        comments: snapshot.comments,
    }
}

fn reject(doc: &mut ProjectDocument, edit: MixerEdit, error: EditError) {
    let before = (save(doc), doc.revision(), doc.history_state());
    assert_eq!(submit(doc, edit).unwrap_err(), error);
    assert_eq!((save(doc), doc.revision(), doc.history_state()), before);
}

#[test]
fn a_combined_batch_follows_a_moved_instance_and_round_trips_through_history() {
    let mut doc = load(STUDY);
    let (target, sibling) = gains(&doc);
    let sibling_before = doc.effect_snapshot(&sibling).unwrap();
    let original = doc.effect_snapshot(&target).unwrap();
    assert_eq!(original.name, sibling_before.name);
    assert!(original.udo_code.contains("PreScale"));
    assert!(sibling_before.udo_code.contains("PostScale"));
    assert!(original.interface.presets.is_empty());

    let stale = doc.mixer_patch(batch(&target, vec![knob(0.5)]));
    submit(
        &mut doc,
        MixerEdit::MoveEntry {
            target: target.clone(),
            tap: MixerTap::Post,
            index: 1,
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        doc.submit(ProjectOperation::Mixer(stale)).unwrap_err(),
        EditError::StaleRevision
    );

    let saved_state = doc.history_state();
    let before = save(&doc);
    let before_csd = doc.to_disk_csd().unwrap();
    let mut draft = original.clone();
    draft.name = "Gain <adjusted>".into();
    draft.modern = true;
    draft.code = "  ; reviewed gain\r\n\taout1 = ain1 * <gain>\naout2 = ain2 * <gain>\n\n".into();
    draft.comments = "\tBoth channels & bypass preserved.\n".into();
    let change = submit(
        &mut doc,
        batch(&target, vec![knob(0.5), definition(draft.clone())]),
    )
    .unwrap()
    .unwrap();
    assert_eq!(change.kind, ChangeKind::Mixer);
    let updated = doc.effect_snapshot(&target).unwrap();
    assert_eq!(updated.code, draft.code);
    assert_eq!(updated.comments, draft.comments);
    assert_eq!(updated.udo_code, original.udo_code);
    assert_eq!(doc.effect_snapshot(&sibling).unwrap(), sibling_before);
    let BsbKind::Knob { value, binding, .. } = &updated.interface.widgets[1].kind else {
        panic!("expected the projected pre knob");
    };
    assert_eq!(*value, 0.5);
    assert_eq!(binding.parameter_id.as_deref(), Some("master-pre-gain"));
    assert_eq!(binding.fixed_value, Some(0.5));
    let snapshot = doc.mixer_snapshot();
    let master = snapshot.channels.last().unwrap();
    assert_eq!(master.post[1].id, target);
    assert_eq!(master.post[1].name, draft.name);
    assert!(master.post[1].enabled);

    let after = save(&doc);
    let after_csd = doc.to_disk_csd().unwrap();
    assert_ne!(after_csd, before_csd);
    assert!(after_csd.contains("; reviewed gain"));
    assert_ne!(doc.history_state(), saved_state);
    let reloaded = load(&after);
    let reloaded_mixer = reloaded.mixer_snapshot();
    let reloaded_id = &reloaded_mixer.channels.last().unwrap().post[1].id;
    assert_eq!(reloaded.effect_snapshot(reloaded_id).unwrap(), updated);
    assert_eq!(save(&reloaded), after);
    assert_eq!(reloaded.to_disk_csd().unwrap(), after_csd);

    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), saved_state);
    assert_eq!(doc.effect_snapshot(&target).unwrap(), original);
    assert_eq!(save(&doc), before);
    assert_eq!(doc.to_disk_csd().unwrap(), before_csd);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.effect_snapshot(&target).unwrap(), updated);
    assert_eq!(save(&doc), after);
}

#[test]
fn no_op_or_rejected_batch_keeps_the_redo_branch() {
    let mut doc = load(STUDY);
    let (target, _) = gains(&doc);
    let change = submit(&mut doc, batch(&target, vec![knob(0.5)]))
        .unwrap()
        .unwrap();
    let changed = save(&doc);
    let redo = doc.replay(&change.inverse).unwrap();
    let before = (save(&doc), doc.revision(), doc.history_state());
    for edits in [vec![], vec![knob(0.25)], vec![knob(0.75), knob(0.25)]] {
        assert!(submit(&mut doc, batch(&target, edits)).unwrap().is_none());
    }
    let mut bad = doc.effect_snapshot(&target).unwrap();
    bad.comments = "\0".into();
    reject(
        &mut doc,
        batch(&target, vec![knob(0.6), definition(bad)]),
        EditError::InvalidProjectText,
    );
    reject(
        &mut doc,
        batch(&target, vec![knob(0.6), knob(f64::NAN)]),
        EditError::InvalidBsbValue,
    );
    reject(
        &mut doc,
        batch(
            &target,
            vec![EffectEdit::Widget {
                edit: BsbEdit::Recall {
                    preset: "none".into(),
                },
            }],
        ),
        EditError::EffectPresetsUnsupported,
    );
    assert_eq!((save(&doc), doc.revision(), doc.history_state()), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), changed);
}

#[test]
fn an_xml_equal_font_edit_is_undoable_with_or_without_unchanged_steps() {
    let xml = STUDY.replace(
        "<label>Master Pre</label>",
        "<label>Master Pre</label><font><size>12.25</size></font>",
    );
    for include_unchanged_definition in [false, true] {
        let mut doc = load(&xml);
        let (target, _) = gains(&doc);
        let before = save(&doc);
        let original = doc.effect_snapshot(&target).unwrap();
        let font_size = |snapshot: &EffectSnapshot| {
            let BsbKind::Label { font, .. } = &snapshot.interface.widgets[0].kind else {
                panic!("expected the pre label");
            };
            font.size
        };
        assert_eq!(font_size(&original), 12.25);

        let mut edits = vec![EffectEdit::Widget {
            edit: BsbEdit::SetProperty {
                widget: "pre-label".into(),
                property: BsbProperty::Font {
                    family: "Roboto".into(),
                    size: 12,
                    style: 0,
                },
            },
        }];
        if include_unchanged_definition {
            edits.push(definition(original.clone()));
        }
        let change = submit(&mut doc, batch(&target, edits)).unwrap().unwrap();
        assert_eq!(save(&doc), before);
        assert_eq!(font_size(&doc.effect_snapshot(&target).unwrap()), 12.);
        let redo = doc.replay(&change.inverse).unwrap();
        assert_eq!(doc.effect_snapshot(&target).unwrap(), original);
        doc.replay(&redo.inverse).unwrap();
        assert_eq!(font_size(&doc.effect_snapshot(&target).unwrap()), 12.);
    }
}

#[test]
fn preserve_bypass_and_legacy_ports_and_validate_changed_ports() {
    let xml = STUDY.replacen(
        "<enabled>true</enabled>\n          <numIns>2</numIns>",
        "<enabled>false</enabled>\n          <numIns>1000</numIns>",
        1,
    );
    let mut doc = load(&xml);
    let (target, _) = gains(&doc);
    let mut draft = doc.effect_snapshot(&target).unwrap();
    assert_eq!(draft.inputs, 1000);
    draft.comments = "Edit a bypassed legacy effect".into();
    submit(&mut doc, batch(&target, vec![definition(draft.clone())]))
        .unwrap()
        .unwrap();
    assert_eq!(doc.effect_snapshot(&target).unwrap(), draft);
    let mixer = doc.mixer_snapshot();
    assert!(!mixer.channels.last().unwrap().pre[0].enabled);

    for count in [-1, 257, i64::MAX] {
        draft.inputs = count;
        reject(
            &mut doc,
            batch(&target, vec![definition(draft.clone())]),
            EditError::InvalidEffectPortCount,
        );
    }
    draft.inputs = 0;
    draft.outputs = 256;
    submit(&mut doc, batch(&target, vec![definition(draft.clone())]))
        .unwrap()
        .unwrap();
    assert_eq!(doc.effect_snapshot(&target).unwrap(), draft);
}

fn remove_pre_knob() -> EffectEdit {
    EffectEdit::Widget {
        edit: BsbEdit::RemoveWidgets {
            widgets: vec!["pre-knob".into()],
        },
    }
}

#[test]
fn protect_code_and_automation_when_editing_the_interface() {
    let mut doc = load(STUDY);
    let (target, _) = gains(&doc);
    let remove = remove_pre_knob();
    reject(
        &mut doc,
        batch(&target, vec![remove.clone()]),
        EditError::BsbDesignConflict,
    );
    let assigned = STUDY.replace(
        r#"<soundLayer name="Layer 1">"#,
        r#"<soundLayer name="Layer 1"><parameterId>master-pre-gain</parameterId>"#,
    );
    let mut doc = load(&assigned);
    let (target, _) = gains(&doc);
    let mut draft = doc.effect_snapshot(&target).unwrap();
    draft.code.clear();
    reject(
        &mut doc,
        batch(&target, vec![definition(draft), remove]),
        EditError::MixerAutomationReference,
    );
    let automated = STUDY.replace(
        r#"uniqueId="master-pre-gain""#,
        r#"uniqueId="master-pre-gain" automationEnabled="true""#,
    );
    let mut doc = load(&automated);
    let (target, _) = gains(&doc);
    reject(
        &mut doc,
        batch(&target, vec![knob(0.75)]),
        EditError::BsbAutomation,
    );
}

#[test]
fn an_effect_cannot_drop_a_fallback_parameter_used_in_its_code() {
    let xml = STUDY.replacen(
        "<objectName>gain</objectName>",
        "<objectName> gain </objectName>",
        1,
    );
    let mut doc = load(&xml);
    let (target, _) = gains(&doc);
    let before = doc.to_disk_csd().unwrap();
    assert!(!before.contains("<gain>"));
    reject(
        &mut doc,
        batch(&target, vec![remove_pre_knob()]),
        EditError::BsbDesignConflict,
    );
    assert_eq!(doc.to_disk_csd().unwrap(), before);
}

#[test]
fn new_effect_cannot_reference_a_key_created_then_removed_within_the_draft() {
    let mut doc = load(STUDY);
    let master = doc.mixer_snapshot().channels.last().unwrap().id.clone();
    let (target, _) = gains(&doc);
    let change = submit(&mut doc, batch(&target, vec![knob(0.5)]))
        .unwrap()
        .unwrap();
    let redo = doc.replay(&change.inverse).unwrap();
    for edit in [
        BsbEdit::RenameWidget {
            widget: "dial".into(),
            name: "gain".into(),
        },
        BsbEdit::RemoveWidgets {
            widgets: vec!["dial".into()],
        },
    ] {
        reject(
            &mut doc,
            MixerEdit::AddEffect {
                channel: master.clone(),
                tap: MixerTap::Pre,
                edits: vec![
                    EffectEdit::Widget {
                        edit: BsbEdit::AddWidget {
                            parent: None,
                            widget: "dial".into(),
                            kind: blue_data::project::BsbWidgetType::Knob,
                            x: 10,
                            y: 10,
                        },
                    },
                    EffectEdit::Widget { edit },
                    EffectEdit::Definition {
                        name: "Gain".into(),
                        inputs: 2,
                        outputs: 2,
                        modern: true,
                        code: "aout1 = ain1 * <bsbObj1>".into(),
                        comments: String::new(),
                    },
                ],
            },
            EditError::BsbDesignConflict,
        );
    }
    doc.replay(&redo.inverse).unwrap();
}

#[test]
fn a_batch_cannot_restore_a_reference_to_a_widget_it_removed() {
    let mut doc = load(STUDY);
    let (target, _) = gains(&doc);
    let original = doc.effect_snapshot(&target).unwrap();
    let mut without_reference = original.clone();
    without_reference.code = "aout1 = ain1\naout2 = ain2".into();
    reject(
        &mut doc,
        batch(
            &target,
            vec![
                definition(without_reference.clone()),
                remove_pre_knob(),
                definition(original.clone()),
            ],
        ),
        EditError::BsbDesignConflict,
    );

    let change = submit(
        &mut doc,
        batch(&target, vec![definition(without_reference)]),
    )
    .unwrap()
    .unwrap();
    reject(
        &mut doc,
        batch(
            &target,
            vec![remove_pre_knob(), definition(original.clone())],
        ),
        EditError::BsbDesignConflict,
    );
    doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.effect_snapshot(&target).unwrap(), original);
}

#[test]
fn a_later_widget_value_cannot_reference_a_removed_replacement() {
    let xml = STUDY
        .replacen(
            "aout1 = ain1 * &lt;gain&gt;\naout2 = ain2 * &lt;gain&gt;",
            "aout1 = ain1 * &lt;formula&gt;\naout2 = ain2 * &lt;formula&gt;",
            1,
        )
        .replacen(
            "</bsbObject>\n            </bsbObject>\n          </graphicInterface>",
            r#"</bsbObject>
              <bsbObject type="blue.orchestra.blueSynthBuilder.BSBTextField" uniqueId="formula">
                <objectName>formula</objectName><value>0.25</value>
              </bsbObject>
            </bsbObject>
          </graphicInterface>"#,
            1,
        );
    let mut doc = load(&xml);
    let (target, _) = gains(&doc);
    assert!(!doc.to_disk_csd().unwrap().contains("<formula>"));
    reject(
        &mut doc,
        batch(
            &target,
            vec![
                remove_pre_knob(),
                EffectEdit::Widget {
                    edit: BsbEdit::SetText {
                        widget: "formula".into(),
                        value: "<gain>".into(),
                    },
                },
            ],
        ),
        EditError::BsbDesignConflict,
    );
}

#[test]
fn pasting_effect_widgets_does_not_reuse_a_document_parameter_identity() {
    let xml = STUDY.replace(
        r#"<soundLayer name="Layer 1">"#,
        r#"<soundLayer name="Layer 1"><parameterId>bsb-design-copy-0-parameter-1</parameterId>"#,
    );
    let mut doc = load(&xml);
    let (target, sibling) = gains(&doc);
    let original = doc.effect_snapshot(&target).unwrap();
    let xml = doc
        .copy_effect_widgets(&target, &["pre-knob".into()])
        .unwrap();
    let mut parameters = Vec::new();
    for id in [&target, &sibling] {
        submit(
            &mut doc,
            batch(
                id,
                vec![EffectEdit::Widget {
                    edit: BsbEdit::PasteWidgets {
                        parent: None,
                        xml: xml.clone(),
                        seed: "copy".into(),
                        x: 40,
                        y: 80,
                    },
                }],
            ),
        )
        .unwrap()
        .unwrap();
        let snapshot = doc.effect_snapshot(id).unwrap();
        let widget = snapshot.interface.widgets.last().unwrap();
        assert_eq!(widget.id, "copy-0");
        let BsbKind::Knob { binding, .. } = &widget.kind else {
            panic!("expected pasted knob");
        };
        parameters.push(binding.parameter_id.clone().unwrap());
    }
    assert_ne!(parameters[0], parameters[1]);
    assert!(
        parameters
            .iter()
            .all(|id| id != "bsb-design-copy-0-parameter-1")
    );
    assert_eq!(
        doc.effect_snapshot(&target).unwrap().interface.widgets[0..2],
        original.interface.widgets
    );
    let saved = save(&doc);
    assert_eq!(save(&load(&saved)), saved);
}

#[test]
fn one_effect_batch_reserves_replacement_binding_ids_between_pastes() {
    let xml = STUDY.replace(
        r#"<soundLayer name="Layer 1">"#,
        r#"<soundLayer name="Layer 1"><parameterId>bsb-design-b-0-parameter-1</parameterId><parameterId>bsb-design-c-0-parameter-2</parameterId>"#,
    );
    let mut doc = load(&xml);
    let (target, _) = gains(&doc);
    let xml = doc
        .copy_effect_widgets(&target, &["pre-knob".into()])
        .unwrap();
    let edits = ["b", "c"]
        .map(|seed| EffectEdit::Widget {
            edit: BsbEdit::PasteWidgets {
                parent: None,
                xml: xml.clone(),
                seed: seed.into(),
                x: 20,
                y: 20,
            },
        })
        .into();
    submit(&mut doc, batch(&target, edits)).unwrap().unwrap();

    let snapshot = doc.effect_snapshot(&target).unwrap();
    let parameter = |index: usize| {
        let BsbKind::Knob { binding, .. } = &snapshot.interface.widgets[index].kind else {
            panic!("expected pasted knob");
        };
        binding.parameter_id.as_deref().unwrap()
    };
    assert_ne!(parameter(2), parameter(3));
    for index in [2, 3] {
        assert!(
            !["bsb-design-b-0-parameter-1", "bsb-design-c-0-parameter-2"]
                .contains(&parameter(index))
        );
    }
    let saved = save(&doc);
    assert_eq!(save(&load(&saved)), saved);
}

#[test]
fn effect_targets_and_wire_commands_are_strict() {
    let xml = STUDY.replacen(
        r#"<effectsChain bin="pre"/>"#,
        r#"<effectsChain bin="pre"><send><sendChannel>Bus</sendChannel></send></effectsChain>"#,
        1,
    );
    let mut doc = load(&xml);
    let (target, _) = gains(&doc);
    let send = doc.mixer_snapshot().channels[0].pre[0].id.clone();
    assert_eq!(
        doc.effect_snapshot(&send).unwrap_err(),
        EditError::WrongMixerEntryKind
    );
    assert_eq!(
        doc.copy_effect_widgets(&send, &[]).unwrap_err(),
        EditError::WrongMixerEntryKind,
    );
    reject(
        &mut doc,
        batch(&send, vec![knob(0.5)]),
        EditError::WrongMixerEntryKind,
    );
    submit(
        &mut doc,
        MixerEdit::RemoveEntry {
            target: target.clone(),
        },
    )
    .unwrap()
    .unwrap();
    reject(
        &mut doc,
        batch(&target, vec![knob(0.5)]),
        EditError::MissingMixerEntryTarget,
    );

    let valid = r#"{"document":"d","revision":1,"op":{"type":"editEffect","target":"e","edits":[{"type":"definition","name":"Gain","inputs":2,"outputs":2,"modern":false,"code":"","comments":""},{"type":"widget","edit":{"type":"setValue","widget":"k","value":0.5}}]}}"#;
    let patch: MixerPatch = serde_json::from_str(valid).unwrap();
    assert_eq!(serde_json::to_string(&patch).unwrap(), valid);
    for item in [
        r#"["definition","Gain",2,2,false,"",""]"#,
        r#"{"type":"definition","name":"Gain","inputs":2,"outputs":2,"modern":false,"code":"","comments":"","enabled":true}"#,
        r#"{"type":"definition","name":"Gain","inputs":2,"outputs":2,"modern":"CLASSIC","code":"","comments":""}"#,
        r#"{"type":"widget","edit":["setValue","k",0.5]}"#,
        r#"{"type":"widget","edit":{"type":"setValue","widget":"k","value":0.5,"extra":0}}"#,
        r#"{"type":"swapEffect","effect":{}}"#,
    ] {
        let wire = format!(
            r#"{{"document":"d","revision":1,"op":{{"type":"editEffect","target":"e","edits":[{item}]}}}}"#
        );
        assert!(serde_json::from_str::<MixerPatch>(&wire).is_err(), "{wire}");
    }
}
