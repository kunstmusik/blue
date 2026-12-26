use blue_data::project::{
    ChangeKind, EditError, GateLocator, MixerChannel, MixerEdit, MixerEntry, MixerPatch,
    MixerRoutingIssue, MixerTap, ProjectChange, ProjectDocument, ProjectOperation, SendTransfer,
};

const STUDY: &str = include_str!("../../../fixtures/mixer-insert-study.blue");
const AUTOMATED: &str = r#"<send><sendChannel>Bus</sendChannel><level>0.27</level>
  <parameter name="Send Amount" uniqueId="send-original" automationEnabled="true" value="0.51" curve="STEP">
    <points><point time="0" value="0.83"/><point time="1" value="0.67"/></points>
  </parameter>
</send>"#;

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "mixer-sends.blue", "fixture");
    assert!(report.ok, "{report:?}");
    doc
}

fn with_source_send(send: &str) -> String {
    STUDY.replacen(
        r#"<effectsChain bin="pre"/>"#,
        &format!(r#"<effectsChain bin="pre">{send}</effectsChain>"#),
        1,
    )
}

fn channel(doc: &ProjectDocument, name: &str) -> MixerChannel {
    doc.mixer_snapshot()
        .channels
        .into_iter()
        .find(|channel| channel.name == name)
        .unwrap()
}

fn xml(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn submit(doc: &mut ProjectDocument, op: MixerEdit) -> Result<Option<ProjectChange>, EditError> {
    doc.submit(ProjectOperation::Mixer(doc.mixer_patch(op)))
}

fn apply(doc: &mut ProjectDocument, op: MixerEdit) -> ProjectChange {
    let change = submit(doc, op).unwrap().unwrap();
    assert_eq!(change.kind, ChangeKind::Mixer);
    change
}

fn reject(doc: &mut ProjectDocument, op: MixerEdit, expected: EditError) {
    let before = (
        xml(doc),
        doc.revision(),
        doc.history_state(),
        doc.mixer_snapshot(),
    );
    assert_eq!(submit(doc, op).unwrap_err(), expected);
    assert_eq!(
        (
            xml(doc),
            doc.revision(),
            doc.history_state(),
            doc.mixer_snapshot()
        ),
        before
    );
}

fn gate(doc: &ProjectDocument, entry: &MixerEntry) -> GateLocator {
    let identity = format!("send:{}", entry.send.as_ref().unwrap().parameter_id);
    doc.to_realtime_playback_csd()
        .unwrap()
        .mixer_gate_bindings
        .unwrap()
        .gates
        .into_iter()
        .find(|gate| gate.locator.entry_identity == identity)
        .unwrap()
        .locator
}

#[test]
fn add_both_taps_and_edit_full_precision_amounts_without_losing_redo() {
    let mut doc = load(STUDY);
    let source = channel(&doc, "1");
    let bus = channel(&doc, "Bus");
    let master = channel(&doc, "Master");
    let saved = doc.history_state();
    let before = xml(&doc);
    reject(
        &mut doc,
        MixerEdit::AddSend {
            channel: master.id.clone(),
            tap: MixerTap::Pre,
            destination: bus.id.clone(),
        },
        EditError::MixerRouting(MixerRoutingIssue::MasterCannotRoute),
    );
    reject(
        &mut doc,
        MixerEdit::AddSend {
            channel: bus.id.clone(),
            tap: MixerTap::Post,
            destination: source.id.clone(),
        },
        EditError::MixerRouting(MixerRoutingIssue::SourceDestination),
    );
    let add = MixerEdit::AddSend {
        channel: source.id.clone(),
        tap: MixerTap::Pre,
        destination: bus.id.clone(),
    };
    assert_eq!(add.label(), "Add Send");
    let add = apply(&mut doc, add);
    let pre = channel(&doc, "1").pre.pop().unwrap();
    let send = pre.send.as_ref().unwrap();
    assert!(pre.enabled);
    assert_eq!(send.amount, 1.0);
    assert_eq!(send.destination.as_ref(), Some(&bus.id));
    assert!(!send.amount_automated);
    assert_eq!(gate(&doc, &pre).chain_kind, Some("pre"));
    assert_ne!(doc.history_state(), saved);
    let redo = doc.replay(&add.inverse).unwrap();
    assert_eq!(doc.history_state(), saved);
    assert_eq!(xml(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(channel(&doc, "1").pre, std::slice::from_ref(&pre));

    apply(
        &mut doc,
        MixerEdit::AddSend {
            channel: source.id,
            tap: MixerTap::Post,
            destination: master.id.clone(),
        },
    );
    let post = channel(&doc, "1").post.pop().unwrap();
    assert_ne!(post.id, pre.id);
    assert_ne!(post.send.as_ref().unwrap().parameter_id, send.parameter_id);
    assert_eq!(gate(&doc, &post).chain_kind, Some("post"));

    let precise = 0.271_234_567_891_234;
    let amount = |amount| MixerEdit::SetSendAmount {
        target: pre.id.clone(),
        amount,
    };
    let first = apply(&mut doc, amount(precise));
    let precise_xml = xml(&doc);
    assert_eq!(
        channel(&doc, "1").pre[0].send.as_ref().unwrap().amount,
        precise
    );
    assert_eq!(
        channel(&load(&precise_xml), "1").pre[0]
            .send
            .as_ref()
            .unwrap()
            .amount,
        precise
    );

    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.0001, 1.0001] {
        reject(&mut doc, amount(bad), EditError::InvalidMixerSendAmount);
    }
    let zero = apply(&mut doc, amount(0.0));
    assert_eq!(channel(&doc, "1").pre[0].send.as_ref().unwrap().amount, 0.0);
    let redo = doc.replay(&zero.inverse).unwrap();
    assert_eq!(xml(&doc), precise_xml);
    let revision = doc.revision();
    assert!(submit(&mut doc, amount(precise)).unwrap().is_none());
    assert_eq!(doc.revision(), revision);
    assert_ne!(doc.history_state(), saved);
    reject(&mut doc, amount(-1.0), EditError::InvalidMixerSendAmount);
    let undo = doc.replay(&redo.inverse).unwrap();
    doc.replay(&undo.inverse).unwrap();
    doc.replay(&first.inverse).unwrap();
    assert_eq!(channel(&doc, "1").pre, std::slice::from_ref(&pre));
    apply(&mut doc, amount(0.25));
    assert_eq!(
        doc.replay(&redo.inverse).unwrap_err(),
        EditError::HistoryStateMismatch
    );

    apply(
        &mut doc,
        MixerEdit::SetSendDestination {
            target: pre.id.clone(),
            destination: master.id,
        },
    );
    apply(&mut doc, amount(1.0));
    let retargeted = &channel(&doc, "1").pre[0];
    assert_eq!(retargeted.name, "Master");
    assert_eq!(retargeted.id, pre.id);
    assert_eq!(
        retargeted.send.as_ref().unwrap().parameter_id,
        send.parameter_id
    );
}

#[test]
fn moving_between_strips_preserves_automation_and_rebinds_gate_owner_and_tap() {
    let source_send = AUTOMATED.replace(">Bus<", ">Master<");
    let fixture = with_source_send(&source_send).replace(
        r#"<soundLayer name="Layer 1">"#,
        r#"<soundLayer name="Layer 1"><parameterId>send-original</parameterId>"#,
    );
    let mut doc = load(&fixture);
    let original = channel(&doc, "1").pre.pop().unwrap();
    let bus = channel(&doc, "Bus");
    let master = channel(&doc, "Master");
    let before_xml = xml(&doc);
    let original_gate = serde_json::to_value(gate(&doc, &original)).unwrap();
    assert!(original.send.as_ref().unwrap().amount_automated);
    reject(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: original.id.clone(),
            amount: 1.0,
        },
        EditError::AutomatedMixerSendAmount,
    );
    assert_eq!(
        doc.mixer_send_move_choices(&original.id)
            .unwrap()
            .iter()
            .find(|choice| choice.id == master.id)
            .unwrap()
            .issue,
        Some(MixerRoutingIssue::MasterCannotRoute)
    );
    reject(
        &mut doc,
        MixerEdit::MoveSend {
            target: original.id.clone(),
            channel: master.id,
            tap: MixerTap::Post,
        },
        EditError::MixerRouting(MixerRoutingIssue::MasterCannotRoute),
    );

    let moved = apply(
        &mut doc,
        MixerEdit::MoveSend {
            target: original.id.clone(),
            channel: bus.id,
            tap: MixerTap::Post,
        },
    );
    let moved_xml = xml(&doc);
    assert!(channel(&doc, "1").pre.is_empty());
    let new = channel(&doc, "Bus").post.pop().unwrap();
    assert_eq!(
        (&new.id, &new.name, &new.send.as_ref().unwrap().parameter_id),
        (
            &original.id,
            &original.name,
            &original.send.as_ref().unwrap().parameter_id
        )
    );
    let new_gate = gate(&doc, &new);
    assert_eq!(new_gate.channel_kind, "sub");
    assert_eq!(new_gate.chain_kind, Some("post"));
    assert_eq!(new_gate.entry_identity, "send:send-original");
    assert_ne!(serde_json::to_value(new_gate).unwrap(), original_gate);
    assert!(moved_xml.contains("<parameterId>send-original</parameterId>"));
    let redo = doc.replay(&moved.inverse).unwrap();
    assert_eq!(xml(&doc), before_xml);
    assert_eq!(
        serde_json::to_value(gate(&doc, &original)).unwrap(),
        original_gate
    );
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&doc), moved_xml);
    assert_eq!(xml(&load(&moved_xml)), moved_xml);
}

#[test]
fn renamed_transfer_and_duplicate_have_independent_manual_amount_and_keep_curve() {
    let input = AUTOMATED.replace("<level>", "<enabled>false</enabled><level>");
    let labeled = input.replace(
        r#"name="Send Amount""#,
        r#"name="Send Amount" label=" Wet &amp; dry ""#,
    );
    let mut doc = load(&with_source_send(&labeled));
    let unlabeled = load(&with_source_send(&input));
    assert_eq!(doc.to_disk_csd().unwrap(), unlabeled.to_disk_csd().unwrap());
    let source = channel(&doc, "1");
    let bus = channel(&doc, "Bus");
    let original = &source.pre[0];
    let transfer = doc.copy_send(&original.id).unwrap();
    assert_eq!(transfer.destination(), bus.id);
    let transfer: SendTransfer =
        serde_json::from_value(serde_json::to_value(transfer).unwrap()).unwrap();
    let paste = |channel| MixerEdit::PasteSend {
        channel,
        tap: MixerTap::Pre,
        after: Some(original.id.clone()),
        send: transfer.clone(),
    };

    let duplicate = apply(
        &mut doc,
        MixerEdit::DuplicateSend {
            target: original.id.clone(),
        },
    );
    let duplicate_entry = channel(&doc, "1").pre.pop().unwrap();
    assert_ne!(duplicate_entry.id, original.id);
    assert_eq!(xml(&doc).matches(r#"label=" Wet &amp; dry ""#).count(), 2);
    let undo_duplicate = doc.replay(&duplicate.inverse).unwrap();
    doc.replay(&undo_duplicate.inverse).unwrap();
    doc.replay(&duplicate.inverse).unwrap();

    apply(
        &mut doc,
        MixerEdit::RenameSubchannel {
            target: bus.id,
            name: "Return".into(),
        },
    );
    let previous = xml(&doc);
    let change = apply(&mut doc, paste(source.id));
    let entries = channel(&doc, "1").pre;
    let copy = &entries[1];
    assert_eq!(copy.name, "Return");
    assert_ne!(copy.id, original.id);
    assert_ne!(copy.id, duplicate_entry.id);
    assert!(!copy.enabled);
    let send = copy.send.as_ref().unwrap();
    assert_eq!(send.amount, 0.27);
    assert!(!send.amount_automated);
    assert_ne!(send.parameter_id, "send-original");
    assert_ne!(
        send.parameter_id,
        duplicate_entry.send.unwrap().parameter_id
    );

    let save = xml(&doc);
    assert!(save.contains(r#"automationEnabled="false" value="0.27""#));
    assert!(save.contains(r#"automationEnabled="true" value="0.51""#));
    for owner in [&doc, &load(&save)] {
        let catalog = owner.automation_snapshot();
        for id in ["send-original", send.parameter_id.as_str()] {
            let binding = catalog.parameters.iter().find(|p| p.id == id).unwrap();
            assert_eq!(binding.name, "Send Amount");
            assert_eq!(binding.label, " Wet & dry ");
            assert_eq!(binding.unit, " Wet & dry ");
            assert_eq!((binding.min, binding.max), (0.0, 1.0));
        }
        let parameters = owner.to_realtime_playback_csd().unwrap().parameters;
        let original = parameters
            .iter()
            .find(|p| p.unique_id == "send-original")
            .unwrap();
        let copied = parameters
            .iter()
            .find(|p| p.unique_id == send.parameter_id)
            .unwrap();
        assert_eq!(original.value, 0.83);
        assert_eq!(copied.value, 0.27);
        assert_eq!(copied.points, [(0.0, 0.83), (1.0, 0.67)]);
        assert_eq!(copied.curve, original.curve);
        assert!(!copied.automation_enabled);
    }
    let amount = apply(
        &mut doc,
        MixerEdit::SetSendAmount {
            target: copy.id.clone(),
            amount: 0.4,
        },
    );
    let edited = xml(&doc);
    assert_eq!(edited.matches(r#"label=" Wet &amp; dry ""#).count(), 2);
    let reloaded = load(&edited);
    let updated = channel(&reloaded, "1").pre;
    assert_eq!(updated[0].send.as_ref().unwrap().amount, 0.27);
    assert_eq!(updated[1].send.as_ref().unwrap().amount, 0.4);
    assert_eq!(
        updated[1].send.as_ref().unwrap().parameter_id,
        send.parameter_id
    );
    doc.replay(&amount.inverse).unwrap();
    assert_eq!(xml(&doc), save);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_eq!(xml(&doc), previous);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(xml(&doc), save);

    let mut other = load(STUDY);
    let other_source = channel(&other, "1");
    reject(
        &mut other,
        MixerEdit::PasteSend {
            channel: other_source.id,
            tap: MixerTap::Pre,
            after: None,
            send: transfer,
        },
        EditError::WrongDocument,
    );
}

#[test]
fn unsafe_copy_and_cycle_are_atomic_and_a_new_bus_cannot_inherit_a_transfer() {
    let orphan = r#"<send><sendChannel>Missing</sendChannel><enabled>false</enabled></send>"#;
    let mut doc = load(&with_source_send(orphan));
    let source = channel(&doc, "1");
    let bus = channel(&doc, "Bus");
    let target = source.pre[0].id.clone();
    assert_eq!(
        source.pre[0].send.as_ref().unwrap().issue,
        Some(MixerRoutingIssue::MissingDestination)
    );
    assert_eq!(
        doc.copy_send(&target).unwrap_err(),
        EditError::MixerRouting(MixerRoutingIssue::MissingDestination)
    );
    let ambiguous = with_source_send(&orphan.replace(">Missing<", ">Bus<")).replace(
        "</channelList>\n    <channel>",
        "<channel><name>Bus</name></channel></channelList>\n    <channel>",
    );
    let ambiguous = load(&ambiguous);
    let entry = channel(&ambiguous, "1").pre.pop().unwrap();
    assert_eq!(
        ambiguous.copy_send(&entry.id).unwrap_err(),
        EditError::MixerRouting(MixerRoutingIssue::AmbiguousDestination)
    );

    apply(
        &mut doc,
        MixerEdit::SetSendDestination {
            target: target.clone(),
            destination: bus.id.clone(),
        },
    );
    let transfer = doc.copy_send(&target).unwrap();
    let paste = |channel| MixerEdit::PasteSend {
        channel,
        tap: MixerTap::Post,
        after: None,
        send: transfer.clone(),
    };
    reject(
        &mut doc,
        paste(bus.id.clone()),
        EditError::MixerRouting(MixerRoutingIssue::Feedback),
    );
    reject(
        &mut doc,
        MixerEdit::MoveSend {
            target,
            channel: bus.id.clone(),
            tap: MixerTap::Post,
        },
        EditError::MixerRouting(MixerRoutingIssue::Feedback),
    );

    apply(&mut doc, MixerEdit::AddSubchannel {});
    let replacement = channel(&doc, "SubChannel2");
    apply(&mut doc, MixerEdit::RemoveSubchannel { target: bus.id });
    apply(
        &mut doc,
        MixerEdit::RenameSubchannel {
            target: replacement.id,
            name: "Bus".into(),
        },
    );
    reject(
        &mut doc,
        paste(source.id),
        EditError::MissingMixerChannelTarget,
    );
}

#[test]
fn a_hidden_edge_blocks_feedback_in_insertion_retargeting_and_legacy_tap_move() {
    let fixture = with_source_send(AUTOMATED)
        .replace(
            "</channelList>\n    <channel>",
            r#"<channel><name>Second</name><outChannel>Master</outChannel><effectsChain bin="pre">
              <send><sendChannel>Bus</sendChannel><enabled>false</enabled><level>0</level></send>
            </effectsChain></channel></channelList>
    <channel>"#,
        )
        .replace(
            r#"<effectsChain bin="pre"/><effectsChain bin="post"/>"#,
            r#"<effectsChain bin="pre"><send><sendChannel>Second</sendChannel><enabled>false</enabled></send>
            <send><sendChannel>Master</sendChannel></send></effectsChain><effectsChain bin="post"/>"#,
        );
    let mut doc = load(&fixture);
    let bus = channel(&doc, "Bus");
    let second = channel(&doc, "Second");
    let feedback = EditError::MixerRouting(MixerRoutingIssue::Feedback);
    assert_eq!(
        bus.pre[0].send.as_ref().unwrap().issue,
        Some(MixerRoutingIssue::Feedback)
    );
    reject(
        &mut doc,
        MixerEdit::AddSend {
            channel: bus.id.clone(),
            destination: second.id.clone(),
            tap: MixerTap::Post,
        },
        feedback,
    );
    reject(
        &mut doc,
        MixerEdit::SetSendDestination {
            target: bus.pre[1].id.clone(),
            destination: second.id,
        },
        feedback,
    );
    reject(
        &mut doc,
        MixerEdit::MoveEntry {
            target: bus.pre[0].id.clone(),
            tap: MixerTap::Post,
            index: 0,
        },
        feedback,
    );
    reject(
        &mut doc,
        MixerEdit::SetEntryEnabled {
            target: bus.pre[0].id.clone(),
            enabled: true,
        },
        EditError::InvalidMixerSend,
    );

    // Bypass is allowed on a preexisting feedback edge. Undo restores the
    // exact imported flag without attempting a newly authored enable.
    let active = fixture.replacen(
        "<enabled>false</enabled></send>",
        "<enabled>true</enabled></send>",
        1,
    );
    let mut legacy = load(&active);
    let legacy_send = channel(&legacy, "Bus").pre[0].clone();
    assert!(legacy_send.enabled);
    let before = xml(&legacy);
    let bypass = apply(
        &mut legacy,
        MixerEdit::SetEntryEnabled {
            target: legacy_send.id.clone(),
            enabled: false,
        },
    );
    assert!(!channel(&legacy, "Bus").pre[0].enabled);
    legacy.replay(&bypass.inverse).unwrap();
    assert_eq!(xml(&legacy), before);

    // Moving the same legacy edge to a source breaks the cycle.
    let source = channel(&doc, "1");
    apply(
        &mut doc,
        MixerEdit::MoveSend {
            target: bus.pre[0].id.clone(),
            channel: source.id,
            tap: MixerTap::Post,
        },
    );
    assert_eq!(channel(&doc, "1").post[0].id, bus.pre[0].id);
    assert_eq!(
        channel(&doc, "1").post[0].send.as_ref().unwrap().issue,
        None
    );
}

#[test]
fn send_operations_require_named_fields_and_private_inverses_have_no_wire_form() {
    let patch = |op: &str| format!(r#"{{"document":"d","revision":0,"op":{op}}}"#);
    for op in [
        r#"{"type":"addSend","channel":"c","tap":"pre","destination":"r"}"#,
        r#"{"type":"moveSend","target":"s","channel":"c","tap":"post"}"#,
        r#"{"type":"setSendDestination","target":"s","destination":"r"}"#,
        r#"{"type":"setSendAmount","target":"s","amount":0.61}"#,
        r#"{"type":"duplicateSend","target":"s"}"#,
    ] {
        let request: MixerPatch = serde_json::from_str(&patch(op)).unwrap();
        assert_eq!(
            serde_json::to_value(request.op).unwrap(),
            serde_json::from_str::<serde_json::Value>(op).unwrap()
        );
    }
    for op in [
        r#"["setSendAmount","s",0.61]"#,
        r#"{"type":"setSendAmount","target":"s","amount":0.61,"extra":false}"#,
        r#"{"type":"restoreSendAmount","target":"s","amount":0.61}"#,
        r#"{"type":"pasteSend","channel":"c","tap":"pre","send":[1,"d","s","<send/>"]}"#,
        r#"{"type":"pasteSend","channel":"c","tap":"pre","send":{"version":1,"document":"d","destination":"r","sendXml":"<effect/>"}}"#,
    ] {
        assert!(
            serde_json::from_str::<MixerPatch>(&patch(op)).is_err(),
            "{op}"
        );
    }
}
#[test]
fn out_of_range_legacy_amount_cannot_be_relocated_or_copied_until_repaired() {
    for amount in [-0.001, 1.01] {
        let mut doc = load(&with_source_send(&format!(
            "<send><sendChannel>Master</sendChannel><level>{amount}</level></send>"
        )));
        let target = channel(&doc, "1").pre[0].id.clone();
        let bus = channel(&doc, "Bus").id;
        let before = xml(&doc);
        assert_eq!(
            doc.copy_send(&target).unwrap_err(),
            EditError::InvalidMixerSendAmount
        );
        assert_eq!(
            doc.mixer_send_move_choices(&target)
                .unwrap()
                .iter()
                .find(|c| c.id == bus)
                .unwrap()
                .issue,
            Some(MixerRoutingIssue::InvalidSendAmount)
        );
        let step = MixerEdit::MoveSend {
            target: target.clone(),
            channel: bus,
            tap: MixerTap::Post,
        };
        reject(&mut doc, step.clone(), EditError::InvalidMixerSendAmount);
        let repair = apply(
            &mut doc,
            MixerEdit::SetSendAmount {
                target: target.clone(),
                amount: 0.3,
            },
        );
        assert!(doc.copy_send(&target).is_ok());
        let moved = apply(&mut doc, step);
        doc.replay(&moved.inverse).unwrap();
        doc.replay(&repair.inverse).unwrap();
        assert_eq!(xml(&doc), before);
    }
}
