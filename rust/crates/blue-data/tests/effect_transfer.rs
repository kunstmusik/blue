use blue_data::project::{
    BsbEdit, BsbKind, BsbWidgetType, ChangeKind, EditError, EffectEdit, EffectTransfer, MixerEdit,
    MixerPatch, MixerTap, ProjectChange, ProjectDocument, ProjectOperation,
};
use serde_json::{Value, json};

const STUDY: &str = include_str!("../../../fixtures/mixer-insert-study.blue");
const TRACKS: &str = include_str!("../../../fixtures/mixer-track-audio.blue");
const PRE_PARAMETER: &str = r#"<parameter name="gain" uniqueId="master-pre-gain" min="0" max="1" value="0.25" bdresolution="-1"/>"#;

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "effect transfer.blue", "transfer");
    assert!(report.ok, "{report:?}");
    document
}

fn save(document: &ProjectDocument) -> String {
    document.project().unwrap().checked_save_xml().unwrap()
}

fn channel(document: &ProjectDocument, name: &str) -> String {
    document
        .mixer_snapshot()
        .channels
        .into_iter()
        .find(|channel| channel.name == name)
        .unwrap()
        .id
}

fn entries(document: &ProjectDocument, channel_id: &str, tap: MixerTap) -> Vec<String> {
    let channel = document
        .mixer_snapshot()
        .channels
        .into_iter()
        .find(|channel| channel.id == channel_id)
        .unwrap();
    let chain = match tap {
        MixerTap::Pre => channel.pre,
        MixerTap::Post => channel.post,
    };
    chain.into_iter().map(|entry| entry.id).collect()
}

fn submit(
    document: &mut ProjectDocument,
    op: MixerEdit,
) -> Result<Option<ProjectChange>, EditError> {
    document.submit(ProjectOperation::Mixer(document.mixer_patch(op)))
}

fn paste(channel: &str, tap: MixerTap, after: Option<&str>, effect: EffectTransfer) -> MixerEdit {
    MixerEdit::PasteEffect {
        channel: channel.into(),
        tap,
        after: after.map(str::to_owned),
        effect,
    }
}

fn add(channel: &str, tap: MixerTap, edits: Vec<EffectEdit>) -> MixerEdit {
    MixerEdit::AddEffect {
        channel: channel.into(),
        tap,
        edits,
    }
}

fn definition(name: &str, inputs: i64) -> EffectEdit {
    EffectEdit::Definition {
        name: name.into(),
        inputs,
        outputs: 2,
        modern: true,
        code: "  aout1 = ain1\r\naout2 = ain2\n".into(),
        comments: "  review\t& preserve\r\n".into(),
    }
}

fn wire(effect: &EffectTransfer) -> Value {
    serde_json::to_value(effect).unwrap()
}

fn assert_rejected(document: &mut ProjectDocument, edit: MixerEdit, expected: EditError) {
    let previous = (
        save(document),
        document.revision(),
        document.history_state(),
    );
    assert_eq!(submit(document, edit).unwrap_err(), expected);
    assert_eq!(
        (
            save(document),
            document.revision(),
            document.history_state()
        ),
        previous
    );
}

#[test]
fn paste_before_requires_an_exact_anchor_and_replays_the_same_copy() {
    let mut document = load(STUDY);
    let master = channel(&document, "Master");
    let pre = entries(&document, &master, MixerTap::Pre);
    let post = entries(&document, &master, MixerTap::Post);
    let effect = document.copy_effect(&post[0]).unwrap();
    let paste = |before: &str| MixerEdit::PasteEffectBefore {
        channel: master.clone(),
        tap: MixerTap::Pre,
        before: before.into(),
        effect: effect.clone(),
    };
    let initial = save(&document);
    assert_rejected(&mut document, paste(&post[0]), EditError::MixerEntryIndex);
    let edit = paste(&pre[0]);
    assert_eq!(edit.label(), "Paste Project Effect");
    let mut wire = serde_json::to_value(&edit).unwrap();
    wire["after"] = json!(pre[0]);
    assert!(serde_json::from_value::<MixerEdit>(wire.clone()).is_err());
    wire.as_object_mut().unwrap().remove("after");
    wire.as_object_mut().unwrap().remove("before");
    assert!(serde_json::from_value::<MixerEdit>(wire).is_err());

    let change = submit(&mut document, edit).unwrap().unwrap();
    let saved = save(&document);
    let order = entries(&document, &master, MixerTap::Pre);
    assert_eq!(order[1..], pre);
    assert_ne!(order[0], post[0]);
    let redo = document.replay(&change.inverse).unwrap();
    assert_eq!(save(&document), initial);
    assert_rejected(
        &mut document,
        paste(&order[0]),
        EditError::MissingMixerEntryTarget,
    );
    document.replay(&redo.inverse).unwrap();
    assert_eq!(entries(&document, &master, MixerTap::Pre), order);
    assert_eq!(save(&document), saved);
}

#[test]
fn new_effect_draft_has_independent_keys_and_accept_appends_once() {
    let mut document = load(STUDY);
    let bus = channel(&document, "Bus");
    let master = channel(&document, "Master");
    let previous = (
        save(&document),
        document.revision(),
        document.history_state(),
    );
    let (mut draft, candidate) = document.new_effect_draft(&bus, MixerTap::Pre).unwrap();
    let blank = draft.effect_snapshot(&candidate).unwrap();
    assert_eq!(
        (&*blank.name, blank.modern, blank.inputs, blank.outputs),
        ("New Effect", true, 2, 2)
    );
    assert!(blank.code.is_empty() && blank.comments.is_empty() && blank.udo_code.is_empty());
    assert!(blank.interface.widgets.is_empty());
    assert!(blank.interface.grid.snap);
    let mut edit = draft.mixer_patch(MixerEdit::EditEffect {
        target: candidate.clone(),
        edits: vec![definition("Preview", 2)],
    });
    draft
        .submit(ProjectOperation::Mixer(edit.clone()))
        .unwrap()
        .unwrap();
    edit.revision = document.revision();
    assert_eq!(
        document.submit(ProjectOperation::Mixer(edit)).unwrap_err(),
        EditError::WrongDocument
    );
    assert_eq!(
        (
            save(&document),
            document.revision(),
            document.history_state()
        ),
        previous
    );
    assert!(entries(&document, &bus, MixerTap::Pre).is_empty());

    assert_rejected(
        &mut document,
        add(&bus, MixerTap::Pre, vec![definition("Invalid", 257)]),
        EditError::InvalidEffectPortCount,
    );
    let widget = EffectEdit::Widget {
        edit: BsbEdit::AddWidget {
            parent: None,
            widget: "control".into(),
            kind: BsbWidgetType::Knob,
            x: 3,
            y: 23,
        },
    };
    let op = add(
        &bus,
        MixerTap::Pre,
        vec![widget, definition("Published", 2)],
    );
    assert_eq!(op.label(), "Add Project Effect");
    let added = submit(&mut document, op).unwrap().unwrap();
    assert_eq!(added.kind, ChangeKind::Mixer);
    let [live]: [String; 1] = entries(&document, &bus, MixerTap::Pre).try_into().unwrap();
    assert_ne!(live, candidate);
    // The draft and rejected operation did not consume a live key.
    assert_eq!(
        live.rsplit_once(':').unwrap().1,
        candidate.rsplit_once(':').unwrap().1
    );
    let snapshot = document.effect_snapshot(&live).unwrap();
    assert_eq!(snapshot.name, "Published");
    assert_eq!(snapshot.comments, "  review\t& preserve\r\n");
    assert_eq!(snapshot.interface.widgets.len(), 1);
    assert_eq!(document.revision(), 1);

    let redo = document.replay(&added.inverse).unwrap();
    assert_eq!(save(&document), previous.0);
    assert_eq!(document.history_state(), previous.2);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(entries(&document, &bus, MixerTap::Pre), [live]);
    submit(&mut document, add(&bus, MixerTap::Post, vec![]))
        .unwrap()
        .unwrap();
    let master_count = entries(&document, &master, MixerTap::Post).len();
    submit(&mut document, add(&master, MixerTap::Post, vec![]))
        .unwrap()
        .unwrap();
    assert_eq!(entries(&document, &bus, MixerTap::Post).len(), 1);
    assert_eq!(
        entries(&document, &master, MixerTap::Post).len(),
        master_count + 1
    );
}

#[test]
fn copied_curves_keep_bindings_and_survive_exact_replay() {
    let nested = STUDY
        .replacen("<label>Master Pre</label>", "<label>Master Pre</label><font><size>12.25</size></font>", 1)
        .replacen(r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel" uniqueId="pre-label""#, r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup" uniqueId="pre-group"><bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel" uniqueId="pre-label""#, 1)
        .replacen("</bsbObject>\n            </bsbObject>", "</bsbObject></bsbObject>\n            </bsbObject>", 1);
    let xml = nested.replace(
        PRE_PARAMETER,
        r#"<parameter name="gain" uniqueId="master-pre-gain" min="0" max="1" value="0.25" bdresolution="-1" automationEnabled="true" curve="STEP"><line version="2" min="0" max="1"><linePoint x="0" y="0.25"/><linePoint x="1" y="0.75"/></line></parameter>"#,
    );
    let mut document = load(&xml);
    let master = channel(&document, "Master");
    let bus = channel(&document, "Bus");
    let source = entries(&document, &master, MixerTap::Pre)[0].clone();
    let source_view = document.effect_snapshot(&source).unwrap();
    let source_xml = save(&document);
    let capture = document.copy_effect(&source).unwrap();
    let original_clipboard = wire(&capture);
    assert_eq!(save(&document), source_xml);
    let duplicate = MixerEdit::DuplicateEffect {
        target: source.clone(),
    };
    assert_eq!(duplicate.label(), "Duplicate Project Effect");
    let added = submit(&mut document, duplicate).unwrap().unwrap();
    let adjacent = entries(&document, &master, MixerTap::Pre);
    assert_eq!(adjacent[0], source);
    let duplicate = adjacent[1].clone();
    let duplicate_view = document.effect_snapshot(&duplicate).unwrap();
    assert_eq!(source_view.code, duplicate_view.code);
    assert_eq!(source_view.udo_code, duplicate_view.udo_code);
    assert_ne!(
        source_view.interface.widgets[0].id,
        duplicate_view.interface.widgets[0].id
    );
    let duplicated_xml = save(&document);
    let duplicate_state = document.history_state();
    assert_rejected(
        &mut document,
        MixerEdit::RemoveEntry { target: duplicate },
        EditError::MixerAutomationReference,
    );
    let redo = document.replay(&added.inverse).unwrap();
    assert_eq!(
        entries(&document, &master, MixerTap::Pre),
        std::slice::from_ref(&source)
    );
    assert_eq!(save(&document), source_xml);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(document.history_state(), duplicate_state);
    assert_eq!(entries(&document, &master, MixerTap::Pre), adjacent);
    assert_eq!(save(&document), duplicated_xml);

    let decoded = serde_json::from_value::<EffectTransfer>(original_clipboard.clone()).unwrap();
    let first = submit(&mut document, paste(&bus, MixerTap::Post, None, decoded))
        .unwrap()
        .unwrap();
    let first_key = entries(&document, &bus, MixerTap::Post)[0].clone();
    let first_view = document.effect_snapshot(&first_key).unwrap();
    let BsbKind::Group { children, .. } = &first_view.interface.widgets[0].kind else {
        panic!("expected nested controls");
    };
    let BsbKind::Label { font, .. } = &children[0].kind else {
        panic!("expected the label");
    };
    assert_eq!(font.size, 12.25);
    let BsbKind::Knob { binding, .. } = &children[1].kind else {
        panic!("expected the knob");
    };
    assert_ne!(binding.parameter_id.as_deref(), Some("master-pre-gain"));
    let first_xml = save(&document);
    let redo = document.replay(&first.inverse).unwrap();
    assert!(entries(&document, &bus, MixerTap::Post).is_empty());
    document.replay(&redo.inverse).unwrap();
    assert_eq!(
        entries(&document, &bus, MixerTap::Post),
        std::slice::from_ref(&first_key)
    );
    assert_eq!(save(&document), first_xml);
    submit(
        &mut document,
        paste(&bus, MixerTap::Post, Some(&first_key), capture.clone()),
    )
    .unwrap()
    .unwrap();
    let now = entries(&document, &bus, MixerTap::Post);
    assert_eq!(now[0], first_key);
    let second_key = &now[1];
    let second_view = document.effect_snapshot(second_key).unwrap();
    assert_ne!(
        first_view.interface.widgets[0].id,
        second_view.interface.widgets[0].id
    );
    let second = wire(&document.copy_effect(second_key).unwrap());
    let second_xml = second["effectXml"].as_str().unwrap();
    assert!(second_xml.contains(r#"curve="STEP" automationEnabled="true""#));
    assert!(second_xml.contains(r#"<linePoint x="1.0" y="0.75"/>"#));
    assert!(!second_xml.contains("master-pre-gain"));
    submit(
        &mut document,
        MixerEdit::EditEffect {
            target: second_key.clone(),
            edits: vec![definition("Only the second", 2)],
        },
    )
    .unwrap()
    .unwrap();
    assert_eq!(document.effect_snapshot(&first_key).unwrap(), first_view);
    assert_eq!(document.effect_snapshot(&source).unwrap(), source_view);
    assert_eq!(wire(&capture), original_clipboard);
    let final_xml = save(&document);
    let reloaded = load(&final_xml);
    assert_eq!(save(&reloaded), final_xml);
    assert_eq!(
        document.to_disk_csd().unwrap(),
        reloaded.to_disk_csd().unwrap()
    );
}

#[test]
fn stale_selection_and_forged_routing_keep_the_redo_branch() {
    let xml = STUDY.replacen(
        "</bsbObject>\n            </bsbObject>",
        r#"</bsbObject><bsbObject type="blue.orchestra.blueSynthBuilder.BSBSubChannelDropdown" uniqueId="route"><objectName>route</objectName><channelOutput>Bus</channelOutput></bsbObject>
            </bsbObject>"#,
        1,
    );
    let mut document = load(&xml);
    let bus = channel(&document, "Bus");
    let master = channel(&document, "Master");
    let source = entries(&document, &master, MixerTap::Pre)[0].clone();
    let capture = document.copy_effect(&source).unwrap();
    let raw = wire(&capture);
    assert_eq!(
        raw["channelTargets"],
        json!([{ "name": "Bus", "target": bus }])
    );
    let applied = submit(
        &mut document,
        paste(&bus, MixerTap::Pre, None, capture.clone()),
    )
    .unwrap()
    .unwrap();
    let changed = save(&document);
    let redo = document.replay(&applied.inverse).unwrap();
    assert_rejected(
        &mut document,
        paste(&bus, MixerTap::Pre, Some(&source), capture.clone()),
        EditError::MixerEntryIndex,
    );
    let mut forged = raw.clone();
    forged["channelTargets"][0]["target"] = json!(master);
    let forged = serde_json::from_value::<EffectTransfer>(forged).unwrap();
    assert_rejected(
        &mut document,
        paste(&bus, MixerTap::Pre, None, forged),
        EditError::InvalidBsbChannel,
    );
    let mut foreign = load(&xml);
    let foreign_bus = channel(&foreign, "Bus");
    assert_rejected(
        &mut foreign,
        paste(&foreign_bus, MixerTap::Pre, None, capture.clone()),
        EditError::WrongDocument,
    );
    for edit in [
        json!([]),
        json!({"type":"detach","key":0}),
        json!({"type":"restore","key":0}),
    ] {
        assert!(
            serde_json::from_value::<MixerPatch>(json!({
                "document": raw["document"],
                "revision": document.revision(),
                "op": edit,
            }))
            .is_err()
        );
    }
    for (from, to) in [
        ("<numIns>2</numIns>", "<numIns>-1</numIns>"),
        ("uniqueId=\"pre-label\"", "uniqueId=\"pre-knob\""),
        (
            "<opcodeName>PreScale</opcodeName>",
            "<opcodeName>bad name</opcodeName>",
        ),
        (
            "<name>Gain</name>",
            "<name>Gain</name><!-- not canonical -->",
        ),
    ] {
        let mut payload = raw.clone();
        let original = raw["effectXml"].as_str().unwrap();
        assert!(original.contains(from), "{from}");
        payload["effectXml"] = json!(original.replace(from, to));
        assert!(
            serde_json::from_value::<EffectTransfer>(payload).is_err(),
            "{to}"
        );
    }
    assert_eq!(wire(&capture), raw);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(save(&document), changed);
}

#[test]
fn grouped_track_depth_is_checked_at_the_effect_destination() {
    // A grouped Track has two extra ancestors compared with Master.
    for (groups, expected) in [(53, Ok(())), (54, Err(EditError::InvalidBsbDesign))] {
        let mut nested =
            r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">"#.repeat(groups + 1);
        nested.push_str(r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel"><label>Deep label</label></bsbObject>"#);
        nested.push_str(&"</bsbObject>".repeat(groups + 1));
        let mut xml = TRACKS.to_owned();
        let index = xml.rfind(r#"<effectsChain bin="pre"/>"#).unwrap();
        xml.replace_range(index..index + r#"<effectsChain bin="pre"/>"#.len(), &format!(
            r#"<effectsChain bin="pre"><effect><graphicInterface>{nested}</graphicInterface></effect></effectsChain>"#
        ));
        let mut document = load(&xml);
        let master = channel(&document, "Master");
        let track = channel(&document, "Mono");
        let source = &entries(&document, &master, MixerTap::Pre)[0];
        let capture = document.copy_effect(source).unwrap();
        let op = paste(&track, MixerTap::Post, None, capture);
        match expected {
            Ok(()) => {
                submit(&mut document, op).unwrap().unwrap();
                let xml = save(&document);
                assert_eq!(save(&load(&xml)), xml);
            }
            Err(error) => assert_rejected(&mut document, op, error),
        }
    }
}

#[test]
fn cut_preserves_snapshots_and_fresh_bindings_respect_orphaned_lanes() {
    let xml = STUDY.replacen(
        r#"<soundLayer name="Layer 1">"#,
        r#"<soundLayer name="Layer 1"><parameterId>master-pre-gain</parameterId><parameterId>mixer-effect-0-parameter-0</parameterId>"#,
        1,
    );
    let mut document = load(&xml);
    let master = channel(&document, "Master");
    let bus = channel(&document, "Bus");
    let source = entries(&document, &master, MixerTap::Pre)[0].clone();
    let capture = document.copy_effect(&source).unwrap();
    let snapshot = wire(&capture);
    let placed = submit(&mut document, paste(&bus, MixerTap::Pre, None, capture))
        .unwrap()
        .unwrap();
    let copy = entries(&document, &bus, MixerTap::Pre)[0].clone();
    let copied = wire(&document.copy_effect(&copy).unwrap());
    let copy_xml = copied["effectXml"].as_str().unwrap();
    assert!(!copy_xml.contains("mixer-effect-0-parameter-0"));
    assert!(!copy_xml.contains("master-pre-gain"));
    assert!(copy_xml.contains("mixer-effect-0-parameter-1"));
    let changed = save(&document);
    assert!(changed.contains("<parameterId>master-pre-gain</parameterId>"));
    assert!(changed.contains("<parameterId>mixer-effect-0-parameter-0</parameterId>"));

    let redo = document.replay(&placed.inverse).unwrap();
    assert_rejected(
        &mut document,
        MixerEdit::RemoveEntry {
            target: source.clone(),
        },
        EditError::MixerAutomationReference,
    );
    assert_eq!(wire(&document.copy_effect(&source).unwrap()), snapshot);
    document.replay(&redo.inverse).unwrap();
    assert_eq!(save(&document), changed);

    // This effect has no lane reference. Its detached copy remains usable
    // while its original entry is absent, and undo restores both positions.
    let cut_snapshot = document.copy_effect(&copy).unwrap();
    let cut = submit(
        &mut document,
        MixerEdit::RemoveEntry {
            target: copy.clone(),
        },
    )
    .unwrap()
    .unwrap();
    assert!(entries(&document, &bus, MixerTap::Pre).is_empty());
    assert_eq!(wire(&cut_snapshot), copied);
    let planted = submit(
        &mut document,
        paste(&bus, MixerTap::Post, None, cut_snapshot),
    )
    .unwrap()
    .unwrap();
    let pasted = entries(&document, &bus, MixerTap::Post)[0].clone();
    assert_ne!(pasted, copy);
    let pasted_xml = wire(&document.copy_effect(&pasted).unwrap());
    let pasted_xml = pasted_xml["effectXml"].as_str().unwrap();
    assert!(!pasted_xml.contains("mixer-effect-0-parameter-1"));
    assert_rejected(
        &mut document,
        MixerEdit::RemoveEntry {
            target: copy.clone(),
        },
        EditError::MissingMixerEntryTarget,
    );
    document.replay(&planted.inverse).unwrap();
    document.replay(&cut.inverse).unwrap();
    assert_eq!(save(&document), changed);
    assert_eq!(entries(&document, &bus, MixerTap::Pre), [copy]);
}

#[test]
fn transfers_and_checked_saves_keep_small_positive_fonts() {
    let group = r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">"#;
    for input in [
        STUDY.replacen(group, &format!("{group}<font><size>0.25</size></font>"), 1),
        STUDY.replacen(
            "<label>Master Pre</label>",
            "<label>Master Pre</label><font><size>0.25</size></font>",
            1,
        ),
    ] {
        let mut document = load(&input);
        let before = save(&document);
        let font = "<size>0.25</size>";
        assert_eq!(before.matches(font).count(), 1);
        assert_eq!(save(&load(&before)), before);
        let master = channel(&document, "Master");
        let target = entries(&document, &master, MixerTap::Pre)[0].clone();
        let copy = document.copy_effect(&target).unwrap();
        assert!(wire(&copy)["effectXml"].as_str().unwrap().contains(font));
        let change = submit(&mut document, MixerEdit::DuplicateEffect { target })
            .unwrap()
            .unwrap();
        let after = save(&document);
        assert_eq!(after.matches(font).count(), 2);
        assert_eq!(save(&load(&after)), after);
        let redo = document.replay(&change.inverse).unwrap();
        assert_eq!(save(&document), before);
        document.replay(&redo.inverse).unwrap();
        assert_eq!(save(&document), after);
    }
}

#[test]
fn transfers_reject_zero_size_fonts_without_disturbing_redo() {
    let mut document = load(STUDY);
    let master = channel(&document, "Master");
    let bus = channel(&document, "Bus");
    let source = &entries(&document, &master, MixerTap::Pre)[0];
    let raw = wire(&document.copy_effect(source).unwrap());
    let added = submit(&mut document, add(&bus, MixerTap::Post, vec![]))
        .unwrap()
        .unwrap();
    let changed = save(&document);
    let redo = document.replay(&added.inverse).unwrap();
    let before = (
        save(&document),
        document.revision(),
        document.history_state(),
    );
    let normal_size = "<size>12.0</size>";
    let resource = raw["effectXml"].as_str().unwrap();
    for (offset, _) in resource.match_indices(normal_size) {
        let mut invalid = resource.to_owned();
        invalid.replace_range(offset..offset + normal_size.len(), "<size>0.0</size>");
        let mut effect = raw.clone();
        effect["effectXml"] = json!(invalid);
        let attempt = json!({
            "document": raw["document"],
            "revision": document.revision(),
            "op": { "type": "pasteEffect", "channel": bus, "tap": "post", "effect": effect }
        });
        let error = serde_json::from_value::<MixerPatch>(attempt).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("Invalid project effect transfer")
        );
    }
    assert!(resource.matches(normal_size).count() >= 2);
    assert_eq!(
        (
            save(&document),
            document.revision(),
            document.history_state()
        ),
        before
    );
    document.replay(&redo.inverse).unwrap();
    assert_eq!(save(&document), changed);
}

#[test]
fn cloning_after_reload_reserves_live_widget_and_dropdown_item_ids() {
    let xml = STUDY
        .replace("uniqueId=\"post-label\"", "uniqueId=\"mixer-effect-0-0\"")
        .replacen(
            "</bsbObject>\n            </bsbObject>",
            r#"</bsbObject>
              <bsbObject type="blue.orchestra.blueSynthBuilder.BSBDropdown" uniqueId="chooser" version="2">
                <objectName>setting</objectName>
                <bsbDropdownItemList><bsbDropdownItem uniqueId="choice"><name>Choice</name><value>2</value></bsbDropdownItem></bsbDropdownItemList>
              </bsbObject>
            </bsbObject>"#,
            1,
        );
    let keys = |document: &ProjectDocument, target: &str| {
        let widgets = document.effect_snapshot(target).unwrap().interface.widgets;
        let mut keys = Vec::new();
        for widget in widgets {
            keys.push(widget.id);
            if let BsbKind::Dropdown { items, .. } = widget.kind {
                keys.extend(items.into_iter().map(|item| item.id));
            }
        }
        keys
    };
    let mut document = load(&xml);
    let master = channel(&document, "Master");
    let source = entries(&document, &master, MixerTap::Pre)[0].clone();
    submit(&mut document, MixerEdit::DuplicateEffect { target: source })
        .unwrap()
        .unwrap();
    let first = keys(&document, &entries(&document, &master, MixerTap::Pre)[1]);
    assert_eq!(first.len(), 4);
    assert!(!first.iter().any(|key| key == "mixer-effect-0-0"));

    let mut reloaded = load(&save(&document));
    let master = channel(&reloaded, "Master");
    let source = entries(&reloaded, &master, MixerTap::Pre)[0].clone();
    submit(&mut reloaded, MixerEdit::DuplicateEffect { target: source })
        .unwrap()
        .unwrap();
    let slots = entries(&reloaded, &master, MixerTap::Pre);
    let second = keys(&reloaded, &slots[1]);
    assert_eq!(second.len(), first.len());
    assert!(second.iter().all(|key| !first.contains(key)));
    assert!(!second.iter().any(|key| key == "mixer-effect-0-0"));
    assert_eq!(keys(&reloaded, &slots[2]), first);
}

#[test]
fn detached_effect_writers_cannot_bind_to_a_recreated_return() {
    let xml = STUDY.replacen("; Master Pre gain", "ga_bluesub_Bus_0 += ain1", 1);
    let mut document = load(&xml);
    let bus = channel(&document, "Bus");
    let master = channel(&document, "Master");
    let source = channel(&document, "1");
    let effect = entries(&document, &master, MixerTap::Pre)[0].clone();
    let capture = document.copy_effect(&effect).unwrap();
    let raw = wire(&capture);
    assert_eq!(
        raw["channelTargets"],
        json!([{ "name": "Bus", "target": bus }])
    );
    let remove_bus = MixerEdit::RemoveSubchannel {
        target: bus.clone(),
    };
    assert_rejected(
        &mut document,
        remove_bus.clone(),
        EditError::MixerWriterReference,
    );

    let mut omitted = raw.clone();
    omitted["channelTargets"] = json!([]);
    let omitted = serde_json::from_value::<EffectTransfer>(omitted).unwrap();
    assert_rejected(
        &mut document,
        paste(&source, MixerTap::Pre, None, omitted),
        EditError::InvalidEffectTransfer,
    );
    let mut extra = raw.clone();
    extra["channelTargets"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name": "Master", "target": master}));
    let extra = serde_json::from_value::<EffectTransfer>(extra).unwrap();
    assert_rejected(
        &mut document,
        paste(&source, MixerTap::Pre, None, extra),
        EditError::InvalidEffectTransfer,
    );
    let paste_writer = paste(
        &source,
        MixerTap::Pre,
        None,
        serde_json::from_value(raw).unwrap(),
    );
    let pasted = submit(&mut document, paste_writer.clone())
        .unwrap()
        .unwrap();
    let attached = entries(&document, &source, MixerTap::Pre)[0].clone();
    assert_eq!(
        wire(&document.copy_effect(&attached).unwrap())["channelTargets"],
        wire(&capture)["channelTargets"]
    );
    document.replay(&pasted.inverse).unwrap();

    submit(&mut document, MixerEdit::RemoveEntry { target: effect })
        .unwrap()
        .unwrap();
    submit(&mut document, remove_bus).unwrap().unwrap();
    submit(&mut document, MixerEdit::AddSubchannel {})
        .unwrap()
        .unwrap();
    let replacement = channel(&document, "SubChannel1");
    assert_ne!(replacement, bus);
    submit(
        &mut document,
        MixerEdit::RenameSubchannel {
            target: replacement,
            name: "Bus".into(),
        },
    )
    .unwrap()
    .unwrap();
    assert_rejected(
        &mut document,
        paste_writer,
        EditError::InvalidEffectTransfer,
    );
    assert!(entries(&document, &source, MixerTap::Pre).is_empty());
}

#[test]
fn transfer_classifies_bypassed_expanded_and_opcode_writers() {
    let bus_write = "ga_bluesub_Bus_0 += ain1";
    let bypassed = STUDY.replacen("; Master Pre gain", bus_write, 1).replacen(
        "<name>Gain</name>\n          <enabled>true</enabled>",
        "<name>Gain</name>\n          <enabled>false</enabled>",
        1,
    );
    let expanded = STUDY
        .replacen("; Master Pre gain", "&lt;writer&gt;", 1)
        .replacen(
            "<bsbObject type=\"blue.orchestra.blueSynthBuilder.BSBKnob\" uniqueId=\"pre-knob\"",
            &format!("<bsbObject type=\"blue.orchestra.blueSynthBuilder.BSBTextField\" uniqueId=\"writer\"><objectName>writer</objectName><value>{bus_write}</value></bsbObject><bsbObject type=\"blue.orchestra.blueSynthBuilder.BSBKnob\" uniqueId=\"pre-knob\""),
            1,
        );
    let opcode = STUDY.replacen(
        "xout kValue * kGain",
        "blueMixerOut \"Bus\", 0, 0\nxout kValue * kGain",
        1,
    );
    for (xml, enabled) in [(bypassed, false), (expanded, true), (opcode, true)] {
        let document = load(&xml);
        let bus = channel(&document, "Bus");
        let master = document
            .mixer_snapshot()
            .channels
            .into_iter()
            .find(|item| item.name == "Master")
            .unwrap();
        assert_eq!(master.pre[0].enabled, enabled);
        let capture = document.copy_effect(&master.pre[0].id).unwrap();
        assert_eq!(
            wire(&capture)["channelTargets"],
            json!([{ "name": "Bus", "target": bus }])
        );
    }
}

#[test]
fn unclassified_effect_writers_cannot_be_detached_or_inserted() {
    let xml = STUDY.replacen("; Master Pre gain", "ga_bluesub_$BUS += ain1", 1);
    let mut document = load(&xml);
    let master = channel(&document, "Master");
    let effect = entries(&document, &master, MixerTap::Pre)[0].clone();
    assert_eq!(
        document.copy_effect(&effect).unwrap_err(),
        EditError::MixerUnresolvedWriter
    );
    assert_rejected(
        &mut document,
        MixerEdit::DuplicateEffect { target: effect },
        EditError::MixerUnresolvedWriter,
    );

    let source = channel(&document, "1");
    let safe = entries(&document, &master, MixerTap::Post)[0].clone();
    let mut forged = wire(&document.copy_effect(&safe).unwrap());
    forged["effectXml"] = json!(forged["effectXml"].as_str().unwrap().replacen(
        "; Master Post gain",
        "ga_bluesub_$BUS += ain1",
        1
    ));
    let forged = serde_json::from_value::<EffectTransfer>(forged).unwrap();
    assert_rejected(
        &mut document,
        paste(&source, MixerTap::Pre, None, forged),
        EditError::MixerUnresolvedWriter,
    );
}
