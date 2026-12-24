use blue_data::project::{
    ArrangementEdit, BsbEdit, ChangeKind, EditError, EffectEdit, LiveEdit, MixerEdit, MixerTap,
    ProjectChange, ProjectDocument, ProjectOpcodeEdit, ProjectOpcodeSnapshot, ProjectOpcodeStyle,
    ProjectOperation,
};

const STUDY: &str = include_str!("../../../fixtures/mixer-insert-study.blue");
const PRE_CALL: &str = "kScale PreScale 1, <gain>\naout1 = ain1 * kScale\naout2 = ain2 * kScale";

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "effect-udos.blue", "effect-udos");
    assert!(report.ok, "{report:?}");
    document
}

fn master(document: &ProjectDocument) -> (String, String, String) {
    let snapshot = document.mixer_snapshot();
    let channel = snapshot.channels.last().unwrap();
    (
        channel.id.clone(),
        channel.pre[0].id.clone(),
        channel.post[0].id.clone(),
    )
}

fn rows(document: &ProjectDocument, owner: &str) -> Vec<ProjectOpcodeSnapshot> {
    document.effect_opcode_state(owner).unwrap().opcodes
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().checked_save_xml().unwrap()
}

fn submit(
    document: &mut ProjectDocument,
    op: MixerEdit,
) -> Result<Option<ProjectChange>, EditError> {
    document.submit(ProjectOperation::Mixer(document.mixer_patch(op)))
}

fn edit(target: &str, edits: Vec<EffectEdit>) -> MixerEdit {
    MixerEdit::EditEffect {
        target: target.into(),
        edits,
    }
}

fn opcode(edit: ProjectOpcodeEdit) -> EffectEdit {
    EffectEdit::Opcode { edit }
}

fn modify(id: &str, name: Option<&str>, code: Option<&str>) -> ProjectOpcodeEdit {
    ProjectOpcodeEdit::Edit {
        id: id.into(),
        name: name.map(str::to_owned),
        inputs: None,
        out_types: None,
        code: code.map(str::to_owned),
        comments: None,
    }
}

fn add() -> EffectEdit {
    opcode(ProjectOpcodeEdit::Add {
        style: ProjectOpcodeStyle::Modern,
        after: None,
    })
}

fn body(document: &ProjectDocument, target: &str, code: &str) -> EffectEdit {
    let snapshot = document.effect_snapshot(target).unwrap();
    EffectEdit::Definition {
        name: snapshot.name,
        inputs: snapshot.inputs,
        outputs: snapshot.outputs,
        modern: snapshot.modern,
        code: code.into(),
        comments: snapshot.comments,
    }
}

fn reject(document: &mut ProjectDocument, op: MixerEdit, expected: EditError) {
    let before = (
        save(document),
        document.revision(),
        document.history_state(),
        document.to_disk_csd().unwrap(),
    );
    assert_eq!(submit(document, op).unwrap_err(), expected);
    assert_eq!(
        (
            save(document),
            document.revision(),
            document.history_state(),
            document.to_disk_csd().unwrap()
        ),
        before
    );
}

#[test]
fn mixed_batch_uses_absolute_aliases_and_retains_both_effect_instances() {
    let mut document = load(STUDY);
    let (_, target, sibling) = master(&document);
    let original = rows(&document, &target);
    let sibling_original = rows(&document, &sibling);
    let sibling_snapshot = document.effect_snapshot(&sibling).unwrap();
    let saved = document.history_state();
    let saved_xml = save(&document);
    let definition = body(&document, &target, PRE_CALL);
    let change = submit(
        &mut document,
        edit(
            &target,
            vec![
                definition,
                add(),
                opcode(modify(
                    "effect-opcode@1",
                    Some("DraftHelper"),
                    Some("prints \"helper\""),
                )),
                opcode(ProjectOpcodeEdit::Duplicate {
                    id: original[0].id.clone(),
                }),
                opcode(ProjectOpcodeEdit::Move {
                    id: "effect-opcode@3".into(),
                    to: 0,
                }),
                opcode(modify(
                    &original[0].id,
                    None,
                    Some("kValue, kGain xin\nxout kValue * kGain * 2"),
                )),
                EffectEdit::Widget {
                    edit: BsbEdit::SetValue {
                        widget: "pre-knob".into(),
                        value: 0.5,
                    },
                },
            ],
        ),
    )
    .unwrap()
    .unwrap();
    let edited = rows(&document, &target);
    assert_eq!(change.kind, ChangeKind::Mixer);
    assert_eq!(change.inverse.live_edit(), Some(LiveEdit::Compiled));
    assert_eq!(document.revision(), 1);
    assert_eq!(edited[0].name, "PreScaleCopy");
    assert_eq!(edited[1].id, original[0].id);
    assert_eq!(edited[2].name, "DraftHelper");
    assert_eq!(rows(&document, &sibling), sibling_original);
    assert_eq!(
        document.effect_snapshot(&sibling).unwrap(),
        sibling_snapshot
    );
    let edited_csd = document.to_disk_csd().unwrap();
    assert!(edited_csd.contains("kScale PreScale 1,"), "{edited_csd}");
    assert!(edited_csd.contains("xout kValue * kGain * 2"));
    let authored = save(&document);
    assert!(!authored.contains("effect-opcode"));
    let reopened = load(&authored);
    let (_, target_reload, _) = master(&reopened);
    assert_ne!(rows(&reopened, &target_reload)[0].id, edited[0].id);
    assert_eq!(save(&reopened), authored);
    assert_eq!(reopened.to_disk_csd().unwrap(), edited_csd);

    let redo = document.replay(&change.inverse).unwrap();
    assert_eq!(rows(&document, &target), original);
    assert_eq!(document.history_state(), saved);
    assert_eq!(save(&document), saved_xml);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(rows(&document, &target), edited);
    assert_eq!(document.to_disk_csd().unwrap(), edited_csd);
}

#[test]
fn unpublished_draft_keys_remap_to_earlier_batch_additions() {
    let mut document = load(STUDY);
    let (channel, _, _) = master(&document);
    let (mut draft, target) = document.new_effect_draft(&channel, MixerTap::Post).unwrap();
    submit(&mut draft, edit(&target, vec![add()]))
        .unwrap()
        .unwrap();
    let draft_id = rows(&draft, &target)[0].id.clone();
    let mut change = modify(&draft_id, Some("Accepted"), Some("prints \"accepted\""));
    reject(
        &mut document,
        MixerEdit::AddEffect {
            channel: channel.clone(),
            tap: MixerTap::Post,
            edits: vec![add(), opcode(change.clone())],
        },
        EditError::InvalidEffectOpcodeTarget,
    );
    change
        .map_target(|id| {
            assert_eq!(id, draft_id);
            Ok::<_, EditError>("effect-opcode@0".into())
        })
        .unwrap();
    let applied = submit(
        &mut document,
        MixerEdit::AddEffect {
            channel,
            tap: MixerTap::Post,
            edits: vec![add(), opcode(change)],
        },
    )
    .unwrap()
    .unwrap();
    let new_id = document.mixer_snapshot().channels.last().unwrap().post[1]
        .id
        .clone();
    let accepted = rows(&document, &new_id);
    assert_eq!(accepted[0].name, "Accepted");
    assert_ne!(accepted[0].id, draft_id);
    let redo = document.replay(&applied.inverse).unwrap();
    assert_eq!(
        document.effect_opcode_state(&new_id).unwrap_err(),
        EditError::MissingMixerEntryTarget
    );
    document.replay(&redo.inverse).unwrap();
    assert_eq!(rows(&document, &new_id), accepted);
}

#[test]
fn wrong_owner_invalid_alias_and_reintroduced_call_leave_the_batch_and_redo_intact() {
    let mut document = load(STUDY);
    let (_, target, sibling) = master(&document);
    let id = rows(&document, &target)[0].id.clone();
    let foreign = rows(&document, &sibling)[0].id.clone();
    let committed = submit(&mut document, edit(&target, vec![add()]))
        .unwrap()
        .unwrap();
    let redo = document.replay(&committed.inverse).unwrap();
    let code = body(&document, &target, PRE_CALL);
    for (edits, expected) in [
        (
            vec![add(), opcode(modify(&foreign, Some("Wrong"), None))],
            EditError::MissingEffectOpcodeTarget,
        ),
        (
            vec![
                opcode(modify("effect-opcode@1", Some("Forward"), None)),
                add(),
            ],
            EditError::InvalidEffectOpcodeBatchTarget,
        ),
        (
            vec![
                add(),
                opcode(modify("effect-opcode@00", Some("Malformed"), None)),
            ],
            EditError::InvalidEffectOpcodeBatchTarget,
        ),
        (
            vec![
                add(),
                opcode(ProjectOpcodeEdit::Remove {
                    id: "effect-opcode@0".into(),
                }),
                opcode(modify("effect-opcode@0", Some("Deleted"), None)),
            ],
            EditError::InvalidEffectOpcodeBatchTarget,
        ),
        (
            vec![
                opcode(ProjectOpcodeEdit::Remove { id: id.clone() }),
                code.clone(),
            ],
            EditError::ProjectOpcodeReferenced,
        ),
        (
            vec![code, opcode(ProjectOpcodeEdit::Remove { id })],
            EditError::ProjectOpcodeReferenced,
        ),
    ] {
        reject(&mut document, edit(&target, edits), expected);
    }
    assert!(
        submit(
            &mut document,
            edit(
                &target,
                vec![
                    add(),
                    opcode(ProjectOpcodeEdit::Remove {
                        id: "effect-opcode@0".into()
                    })
                ]
            )
        )
        .unwrap()
        .is_none()
    );
    document.replay(&redo.inverse).unwrap();
    assert_eq!(rows(&document, &target).len(), 2);
}

#[test]
fn copying_and_moving_effects_rekeys_copies_and_retains_original_keys() {
    let mut document = load(STUDY);
    let (_, target, sibling) = master(&document);
    let original = rows(&document, &target);
    let sibling_original = rows(&document, &sibling);
    let copied = submit(
        &mut document,
        MixerEdit::DuplicateEffect {
            target: target.clone(),
        },
    )
    .unwrap()
    .unwrap();
    let copy = document.mixer_snapshot().channels.last().unwrap().pre[1]
        .id
        .clone();
    let copied_rows = rows(&document, &copy);
    assert_ne!(copied_rows[0].id, original[0].id);
    assert_eq!(copied_rows[0].code, original[0].code);
    let moved = submit(
        &mut document,
        MixerEdit::MoveEntry {
            target: target.clone(),
            tap: MixerTap::Post,
            index: 1,
        },
    )
    .unwrap()
    .unwrap();
    let removed = submit(
        &mut document,
        MixerEdit::RemoveEntry {
            target: target.clone(),
        },
    )
    .unwrap()
    .unwrap();
    assert!(document.effect_opcode_state(&target).is_err());
    document.replay(&removed.inverse).unwrap();
    assert_eq!(rows(&document, &target), original);
    document.replay(&moved.inverse).unwrap();
    assert_eq!(rows(&document, &target), original);
    assert_eq!(rows(&document, &sibling), sibling_original);
    let redo_copy = document.replay(&copied.inverse).unwrap();
    assert!(document.effect_opcode_state(&copy).is_err());
    document.replay(&redo_copy.inverse).unwrap();
    assert_eq!(rows(&document, &copy), copied_rows);
}

#[test]
fn assignment_cannot_create_a_sequential_alias_in_a_later_effect() {
    let inst_udo = "<opcodeList><udo><opcodeName>Foo</opcodeName><outTypes>k</outTypes><inTypes>kk</inTypes><codeBody>kValue, kGain xin\nxout kValue * kGain * 2</codeBody></udo></opcodeList>";
    let effect_udo = "<udo><opcodeName>Foo</opcodeName><outTypes>k</outTypes><inTypes>kk</inTypes><codeBody>kValue, kGain xin\nxout kValue * kGain * 3</codeBody></udo>";
    let xml = STUDY
        .replacen(
            "</instrumentText>",
            &format!("</instrumentText>{inst_udo}"),
            1,
        )
        .replacen(
            "Pre example opcode.</comments>\n            </udo>",
            &format!("Pre example opcode.</comments>\n            </udo>{effect_udo}"),
            1,
        )
        .replacen(
            "aout1 = ain1 * &lt;gain&gt;\naout2 = ain2 * &lt;gain&gt;",
            &PRE_CALL.replace('<', "&lt;").replace('>', "&gt;"),
            1,
        );
    let mut document = load(&xml);
    let target = document.instrument_targets().remove(0).id;
    let id = document
        .instrument_opcode_state(&target)
        .unwrap()
        .opcodes
        .remove(0)
        .id;
    let (_, pre, _) = master(&document);
    let code = rows(&document, &pre)[0].code.clone();
    let before = (
        save(&document),
        document.revision(),
        document.history_state(),
        document.to_disk_csd().unwrap(),
    );
    assert!(before.3.contains("kScale PreScale 1,"));
    let op = ArrangementEdit::Opcode {
        target,
        edit: modify(&id, None, Some(&code)),
    };
    assert_eq!(
        document
            .submit(ProjectOperation::Arrangement(
                document.arrangement_patch(op)
            ))
            .unwrap_err(),
        EditError::ProjectOpcodeReferenced
    );
    assert_eq!(
        (
            save(&document),
            document.revision(),
            document.history_state(),
            document.to_disk_csd().unwrap()
        ),
        before
    );
}

#[test]
fn names_allocated_in_an_existing_preview_replay_exactly_on_acceptance() {
    let xml = STUDY.replacen("PreScale</opcodeName>", "newOpcode</opcodeName>", 1);
    let mut document = load(&xml);
    let (_, target, _) = master(&document);
    let id = rows(&document, &target)[0].id.clone();
    let rename = opcode(modify(&id, Some("Freed"), None));
    let mut preview = document.clone();
    submit(&mut preview, edit(&target, vec![rename.clone()]))
        .unwrap()
        .unwrap();
    submit(&mut preview, edit(&target, vec![add()]))
        .unwrap()
        .unwrap();
    let predicted = rows(&preview, &target).remove(1);
    assert_eq!(predicted.name, "newOpcode");
    submit(&mut document, edit(&target, vec![rename, add()]))
        .unwrap()
        .unwrap();
    let accepted = rows(&document, &target).remove(1);
    assert_eq!(accepted.name, predicted.name);
    assert_ne!(accepted.id, predicted.id);
}

#[test]
fn effect_edits_cannot_create_sequential_aliases_in_the_same_or_a_later_instance() {
    let pre_foo = "<udo><opcodeName>Foo</opcodeName><outTypes>k</outTypes><inTypes>kk</inTypes><codeBody>kValue, kGain xin\nxout kValue * kGain * 3</codeBody></udo>";
    const SOURCE: &str = "kValue, kGain xin\nxout kValue * kGain";
    let same = STUDY.replace("<arrangement>", &format!("<opcodeList><udo><opcodeName>Foo</opcodeName><outTypes>k</outTypes><inTypes>kk</inTypes><codeBody>{SOURCE}</codeBody></udo></opcodeList><arrangement>"))
        .replacen("xout kValue * kGain", "xout kValue * kGain * 2", 2)
        .replacen(&format!("<codeBody>{SOURCE} * 2</codeBody></udo></opcodeList>"), &format!("<codeBody>{SOURCE}</codeBody></udo></opcodeList>"), 1)
        .replacen("Pre example opcode.</comments>\n            </udo>", &format!("Pre example opcode.</comments>\n            </udo>{pre_foo}"), 1)
        .replacen("aout1 = ain1 * &lt;gain&gt;\naout2 = ain2 * &lt;gain&gt;", &PRE_CALL.replace('<', "&lt;").replace('>', "&gt;"), 1);
    let later = STUDY.replacen("PreScale</opcodeName>", "Foo</opcodeName>", 1)
        .replacen("xout kValue * kGain", "xout kValue * kGain * 2", 1)
        .replacen("Post example opcode.</comments>\n            </udo>", &format!("Post example opcode.</comments>\n            </udo>{pre_foo}"), 1)
        .replace("; Master Post gain\naout1 = ain1 * &lt;gain&gt;\naout2 = ain2 * &lt;gain&gt;",
            "; Master Post gain\nkScale PostScale 1, &lt;gain&gt;\naout1 = ain1 * kScale\naout2 = ain2 * kScale");
    for xml in [same, later] {
        let mut document = load(&xml);
        let (_, pre, _) = master(&document);
        let id = rows(&document, &pre)[0].id.clone();
        reject(
            &mut document,
            edit(&pre, vec![opcode(modify(&id, None, Some(SOURCE)))]),
            EditError::ProjectOpcodeReferenced,
        );
    }
}

#[test]
fn staged_new_udo_can_establish_its_signature_before_the_effect_calls_it() {
    let mut document = load(STUDY);
    let (_, target, _) = master(&document);
    let caller = body(
        &document,
        &target,
        "kScale GainX <gain>\naout1 = ain1 * kScale\naout2 = ain2 * kScale",
    );
    let signature = ProjectOpcodeEdit::Edit {
        id: "effect-opcode@0".into(),
        name: None,
        inputs: Some("kGain".into()),
        out_types: Some("k".into()),
        code: Some("xout kGain".into()),
        comments: None,
    };
    submit(
        &mut document,
        edit(
            &target,
            vec![
                add(),
                opcode(modify("effect-opcode@0", Some("GainX"), None)),
                opcode(signature),
                caller,
            ],
        ),
    )
    .unwrap()
    .unwrap();
    let csd = document.to_disk_csd().unwrap();
    assert!(csd.contains("opcode GainX(kGain):k"), "{csd}");
    assert!(csd.contains("kScale GainX gk_blue_auto"), "{csd}");
}

#[test]
fn enabled_track_declarations_participate_in_effect_alias_validation() {
    const SOURCE: &str = "kValue, kGain xin\nxout kValue * kGain";
    let track = format!(
        "<trackLayerGroup name=\"Tracks\" uniqueId=\"track-udo-group\"><tracks><track uniqueId=\"track-udo-voice\" name=\"Track UDO\"><instrument type=\"blue.orchestra.GenericInstrument\"><name>Track Foo</name><opcodeList><udo><opcodeName>Foo</opcodeName><outTypes>k</outTypes><inTypes>kk</inTypes><codeBody>{SOURCE}</codeBody></udo></opcodeList></instrument></track></tracks></trackLayerGroup>"
    );
    let local_foo = "<udo><opcodeName>Foo</opcodeName><outTypes>k</outTypes><inTypes>kk</inTypes><codeBody>kValue, kGain xin\nxout kValue * kGain * 3</codeBody></udo>";
    let xml = STUDY
        .replacen(SOURCE, &format!("{SOURCE} * 2"), 1)
        .replacen(
            "Pre example opcode.</comments>\n            </udo>",
            &format!("Pre example opcode.</comments>\n            </udo>{local_foo}"),
            1,
        )
        .replacen(
            "aout1 = ain1 * &lt;gain&gt;\naout2 = ain2 * &lt;gain&gt;",
            &PRE_CALL.replace('<', "&lt;").replace('>', "&gt;"),
            1,
        )
        .replace("  </score>", &format!("{track}</score>"));
    let mut document = load(&xml);
    let (_, pre, _) = master(&document);
    let id = rows(&document, &pre)[0].id.clone();
    let initial = document.to_disk_csd().unwrap();
    assert!(initial.contains("opcode Foo,k,kk"), "{initial}");
    assert!(initial.contains("kScale PreScale 1,"), "{initial}");
    reject(
        &mut document,
        edit(&pre, vec![opcode(modify(&id, None, Some(SOURCE)))]),
        EditError::ProjectOpcodeReferenced,
    );
}

#[test]
fn caller_and_used_udo_can_be_renamed_in_one_batch() {
    let xml = STUDY.replacen(
        "aout1 = ain1 * &lt;gain&gt;\naout2 = ain2 * &lt;gain&gt;",
        &PRE_CALL.replace('<', "&lt;").replace('>', "&gt;"),
        1,
    );
    let mut document = load(&xml);
    let (_, target, _) = master(&document);
    let id = rows(&document, &target)[0].id.clone();
    let original = document.to_disk_csd().unwrap();
    let rename = opcode(modify(&id, Some("RenamedScale"), None));
    reject(
        &mut document,
        edit(&target, vec![rename.clone()]),
        EditError::ProjectOpcodeReferenced,
    );
    let rewritten = body(
        &document,
        &target,
        &PRE_CALL.replace("PreScale", "RenamedScale"),
    );
    let accepted = submit(&mut document, edit(&target, vec![rewritten, rename]))
        .unwrap()
        .unwrap();
    let final_csd = document.to_disk_csd().unwrap();
    assert!(final_csd.contains("kScale RenamedScale 1,"));
    assert_eq!(rows(&document, &target)[0].id, id);
    let redo = document.replay(&accepted.inverse).unwrap();
    assert_eq!(document.to_disk_csd().unwrap(), original);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(document.to_disk_csd().unwrap(), final_csd);

    let captured = xml.replace(
        "kScale PreScale 1, &lt;gain&gt;",
        "kScale PreScale 1, &lt;gain&gt;\nkExisting RenamedScale 1, &lt;gain&gt;",
    );
    let mut document = load(&captured);
    let (_, target, _) = master(&document);
    let id = rows(&document, &target)[0].id.clone();
    let rewritten = body(
        &document,
        &target,
        &PRE_CALL.replace("PreScale", "RenamedScale"),
    );
    reject(
        &mut document,
        edit(
            &target,
            vec![rewritten, opcode(modify(&id, Some("RenamedScale"), None))],
        ),
        EditError::ProjectOpcodeReferenced,
    );
}
