//! Embedded CSD, named and Zak lines, and hidden frozen sources retain their authored XML.
use blue_data::project::{ProjectDocument, ProjectEdit, ProjectOperation};

const SINE: &str = include_str!("../../../fixtures/sine.blue");
const LINE: &str = r#"<soundObject type="LineObject">
    <line name="gain" version="2" min="0" max="1">
      <linePoint x="0" y="0"/><linePoint x="1" y="1"/>
    </line></soundObject>"#;
const ZAK: &str = r#"<soundObject type="ZakLineObject"><zakSpace>9</zakSpace>
    <zakline channel="7" min="-4" max="4"><points>0,0 0.5,0.75 1,1</points></zakline>
    <zakline channel="0" min="0" max="1" version="2" bdresolution="0.0250">
      <linePoint x="0" y="0"/><linePoint x="0" y="1"/>
    </zakline></soundObject>"#;

fn placed(object: &str) -> String {
    SINE.replace("</soundLayer>", &format!("{object}</soundLayer>"))
}

fn frozen(original: &str) -> String {
    format!(
        r#"<soundObject type="FrozenSoundObject"><numChannels>2</numChannels>
        <frozenWaveFileName>  Freeze &amp; mix.wav  </frozenWaveFileName>{original}</soundObject>"#
    )
}

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "study.blue", "study");
    assert!(report.ok, "{report:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

#[test]
fn channels_keep_order_and_discontinuities_and_convert_relative_points_once() {
    let saved = save(&load(&placed(ZAK)));
    let zak = saved
        .split_once("<zakSpace>9</zakSpace>")
        .unwrap()
        .1
        .split_once("</soundObject>")
        .unwrap()
        .0;
    assert!(zak.find("channel=\"7\"").unwrap() < zak.find("channel=\"0\"").unwrap());
    assert!(!zak.contains("name="));
    assert!(zak.contains(r#"<linePoint x="0.5" y="2"/>"#));
    assert_eq!(zak.matches(r#"<linePoint x="0""#).count(), 3);
    assert_eq!(save(&load(&saved)), saved);
}

#[test]
fn hidden_score_is_not_an_editable_target_even_during_history_replay() {
    let original =
        r#"<soundObject type="GenericScore"><score>  ; &lt;original&gt;  </score></soundObject>"#;
    let mut doc = load(&placed(&frozen(original)));
    let before = save(&doc);
    let snapshot = doc.clone();
    let targets = doc.score_targets();
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].name, "Sine Phrase");
    let patch = doc.patch(
        Some(targets[0].id.clone()),
        ProjectEdit {
            score_text: Some("i1 0 1 220 0.1".into()),
            ..Default::default()
        },
    );
    let change = doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
    let after = save(&doc);
    assert_ne!(after, before);
    assert!(after.contains("<score>  ; &lt;original&gt;  </score>"));
    assert!(after.contains("<frozenWaveFileName>  Freeze &amp; mix.wav  </frozenWaveFileName>"));
    assert_eq!(save(&load(&after)), after);
    assert_eq!(save(&snapshot), before);
    let undo = doc.replay(&change.inverse).unwrap();
    assert_eq!(save(&doc), before);
    assert_eq!(doc.score_targets(), targets);
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(save(&doc), after);
}

#[test]
fn frozen_references_follow_historical_ids_and_reject_cycles_and_missing_targets() {
    let instance = r#"<soundObject type="Instance"><soundObjectReference soundObjectLibraryID="0"/></soundObject>"#;
    let with_library = |xml: &str, item: &str| {
        xml.replacen(
            "<score>",
            &format!("<soundObjectLibrary>{item}</soundObjectLibrary><score>"),
            1,
        )
    };
    let xml = with_library(&placed(&frozen(instance)), ZAK);
    let saved = save(&load(&xml));
    let id = saved
        .split_once("objRefId=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap();
    assert_ne!(id, "0");
    assert!(saved.contains(&format!("soundObjectLibraryID=\"{id}\"")));
    assert_eq!(save(&load(&saved)), saved);
    for bad in [
        placed(&frozen(instance)),
        with_library(SINE, &frozen(instance)),
    ] {
        let report = ProjectDocument::default().load_xml(&bad, "bad.blue", "bad");
        assert!(!report.ok);
    }
}

#[test]
fn malformed_nested_data_cannot_replace_a_loaded_document() {
    let mut doc = load(&placed(ZAK));
    let before = save(&doc);
    let revision = doc.revision();
    let state = doc.history_state();
    let timeline = doc.keyed_score_timeline();
    for bad in [
        ZAK.replace("channel=\"0\"", "channel=\"7\""),
        ZAK.replace("channel=\"0\"", "channel=\"-1\""),
        ZAK.replace("channel=\"0\"", "channel=\"0\" name=\"line\""),
        ZAK.replace("0.5,0.75", "0.5,2"),
        ZAK.replace("<zakSpace>", "<timeBehavior>-2</timeBehavior><zakSpace>"),
        ZAK.replace(
            "<zakSpace>",
            "<timeBehavior>UNKNOWN</timeBehavior><zakSpace>",
        ),
        ZAK.replace("1,1", "0.1,1"),
        frozen(ZAK).replace("<numChannels>2", "<numChannels>0"),
        frozen(&format!("{ZAK}{ZAK}")),
    ] {
        let report = doc.load_xml(&placed(&frozen(&bad)), "broken.blue", "broken");
        assert!(!report.ok, "{bad}");
        let error = report.diagnostics.last().unwrap();
        assert_eq!(error.source.label, "broken.blue");
        assert!(error.issue.path.contains("/soundObject"), "{error:?}");
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.history_state(), state);
        assert_eq!(doc.keyed_score_timeline(), timeline);
        assert_eq!(save(&doc), before);
    }
}

#[test]
fn canonical_timing_must_fit_inside_nested_frozen_originals() {
    use blue_data::project::{ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml};
    let chain = |count| (0..count).fold(String::new(), |inner, _| frozen(&inner));
    let mut doc = load(&placed(&chain(59)));
    let before = save(&doc);
    assert!(!doc.load_xml(&placed(&chain(60)), "deep.blue", "deep").ok);
    assert_eq!(save(&doc), before);
    let source = ResourceSource {
        kind: ResourceKind::SoundObject,
        origin: ResourceOrigin::Disk,
        label: "test".into(),
        id_prefix: "test".into(),
    };
    let xml = read_resource_xml(&chain(63), &source)
        .value
        .unwrap()
        .save_xml();
    assert!(read_resource_xml(&xml, &source).report.ok);
    assert!(!read_resource_xml(&chain(64), &source).report.ok);
}

#[test]
fn frozen_original_still_protects_mixer_automation_links() {
    use blue_data::project::{EditError, MixerEdit};
    let poly = frozen(&frozen(
        r#"<soundObject type="blue.soundObject.PolyObject">
        <soundLayer name="Hidden"><parameterId>master-pre-gain</parameterId></soundLayer>
        </soundObject>"#,
    ));
    let xml = include_str!("../../../fixtures/mixer-insert-study.blue")
        .replace("</soundLayer>", &format!("{poly}</soundLayer>"));
    let mut doc = load(&xml);
    let before = save(&doc);
    use blue_data::project::StructureEdit;
    let group = &doc.keyed_score_timeline()[0];
    for edit in [
        StructureEdit::RemoveLayer {
            layer: group.layers[0].key.to_opaque_id(),
        },
        StructureEdit::RemoveGroup {
            group: group.key.to_opaque_id(),
        },
    ] {
        let patch = doc.structure_patch(edit);
        assert_eq!(
            doc.submit(ProjectOperation::Structure(patch)).unwrap_err(),
            EditError::LinkedScoreStructure
        );
    }
    let target = doc.mixer_snapshot().channels[2].pre[0].id.clone();
    let patch = doc.mixer_patch(MixerEdit::RemoveEntry { target });
    assert_eq!(
        doc.submit(ProjectOperation::Mixer(patch)).unwrap_err(),
        EditError::MixerAutomationReference
    );
    assert_eq!(save(&doc), before);
    assert_eq!(doc.revision(), 0);
}

#[test]
fn post_code_inside_a_frozen_original_protects_its_udo() {
    use blue_data::project::{EditError, ProjectOpcodeDefinitionPatch, ProjectOpcodeEdit};
    let audio = frozen(
        r#"<soundObject type="blue.soundObject.AudioFile">
        <csoundPostCode>aResult AdjustLevel aSignal, kGain</csoundPostCode>
        </soundObject>"#,
    );
    let xml = include_str!("../../../fixtures/project-udos.blue").replace(
        "<soundLayer name=\"Layer 1\"/>",
        &format!("<soundLayer>{audio}</soundLayer>"),
    );
    let mut doc = load(&xml);
    let before = save(&doc);
    let state = doc.project_opcode_state().unwrap();
    let patch = ProjectOpcodeDefinitionPatch {
        document: state.document,
        revision: state.revision,
        edit: ProjectOpcodeEdit::Remove {
            id: state.opcodes[0].id.clone(),
        },
    };
    assert_eq!(
        doc.submit(ProjectOperation::ProjectOpcodeDefinition(patch))
            .unwrap_err(),
        EditError::ProjectOpcodeReferenced
    );
    assert_eq!(save(&doc), before);
    assert_eq!(doc.revision(), 0);
}

#[test]
fn active_wrappers_block_rendering_instead_of_playing_the_hidden_source() {
    let input = frozen(
        r#"<soundObject type="PythonObject" onLoadProcessable="true"><pythonCode>unreachable</pythonCode></soundObject>"#,
    );
    let doc = load(&placed(&input));
    let before = save(&doc);
    for result in [doc.to_csd(), doc.to_disk_csd()] {
        let error = result.unwrap_err();
        assert!(error.message.contains("FrozenSoundObject"), "{error:?}");
    }
    assert_eq!(save(&doc), before);
}

const EMBEDDED: &str = r#"<soundObject type="blue.soundObject.CSDSoundObject"><name>Document</name>
    <startTime>1</startTime><subjectiveDuration>2</subjectiveDuration>
    <csdText>  &lt;CsoundSynthesizer&gt;
    ; stored &amp; inert
&lt;/CsoundSynthesizer&gt;  </csdText></soundObject>"#;

#[test]
fn embedded_csd_is_inert_until_an_active_placement_requests_generation() {
    let definition = EMBEDDED.replace("<soundObject ", r#"<soundObject objRefId="doc" "#);
    let library = SINE.replacen(
        "<score>",
        &format!("<soundObjectLibrary>{definition}</soundObjectLibrary><score>"),
        1,
    );
    let inactive = load(&library);
    let original = load(SINE);
    assert_eq!(inactive.to_csd().unwrap(), original.to_csd().unwrap());
    assert_eq!(
        inactive.to_disk_csd().unwrap(),
        original.to_disk_csd().unwrap()
    );
    let instance = r#"<soundObject type="Instance"><soundObjectReference soundObjectLibraryID="doc"/></soundObject>"#;
    let linked = library.replace(
        "</soundLayer>",
        &format!("{instance}{instance}</soundLayer>"),
    );
    let doc = load(&linked);
    let objects = doc.project_sound_objects();
    assert_eq!(objects.len(), 1);
    assert_eq!(objects[0].id, "doc");
    assert_eq!(objects[0].kind, "CSDSoundObject");
    assert_eq!(objects[0].linked_instance_count, 2);
    let saved = save(&doc);
    assert!(saved.contains(r#"<soundObject type="CSDSoundObject" objRefId="doc">"#));
    assert!(saved.contains("<csdText>  &lt;CsoundSynthesizer&gt;\n    ; stored &amp; inert\n&lt;/CsoundSynthesizer&gt;  </csdText>"));
    let reopened = load(&saved);
    assert_eq!(reopened.project_sound_objects(), objects);
    assert_eq!(save(&reopened), saved);
    for active in [reopened, load(&placed(EMBEDDED))] {
        assert_eq!(active.score_targets().len(), 1);
        for result in [active.to_csd(), active.to_disk_csd()] {
            let error = result.unwrap_err();
            assert!(error.path.ends_with("/csdText"));
            assert!(error.message.contains("CSDSoundObject"), "{error:?}");
            assert!(!error.message.contains("CsoundSynthesizer"));
        }
    }
}

#[test]
fn embedded_csd_retains_its_chain_without_offering_processor_edits() {
    use blue_data::project::{EditError, NoteProcessorTarget};

    let object = EMBEDDED.replace(
        "<csdText>",
        r#"<noteProcessorChain><noteProcessor type="blue.noteProcessor.EqualsProcessor"><pfield>5</pfield><value>  2.00  </value></noteProcessor></noteProcessorChain><csdText>"#,
    );
    let saved = save(&load(&placed(&object)));
    assert!(saved.contains("<value>  2.00  </value>"));
    let reopened = load(&saved);
    let target = NoteProcessorTarget::Placement {
        target: reopened.keyed_score_timeline()[0].layers[0].objects[1]
            .key
            .to_opaque_id(),
    };
    assert_eq!(
        reopened.note_processor_count(&target).unwrap_err(),
        EditError::UnsupportedNoteProcessorTarget
    );
    assert_eq!(save(&reopened), saved);
}

#[test]
fn clipped_repeat_cannot_skip_a_reachable_embedded_csd() {
    let selected = |object: &str| {
        placed(object).replace(
            "</blueData>",
            "<renderStartTime>4</renderStartTime><renderEndTime>6</renderEndTime></blueData>",
        )
    };
    let early = r#"<soundObject type="CSDSoundObject"><startTime>0</startTime>
        <subjectiveDuration>1</subjectiveDuration><csdText>; inert</csdText></soundObject>"#;
    let group = format!(
        r#"<soundObject type="PolyObject"><subjectiveDuration>8</subjectiveDuration>
        <timeBehavior>3</timeBehavior><repeatPoint>2</repeatPoint>
        <soundLayer>{early}</soundLayer></soundObject>"#
    );
    let reference = load(&selected("")).to_csd().unwrap();
    assert_eq!(load(&selected(early)).to_csd().unwrap(), reference);
    let muted = group.replace("<soundLayer>", r#"<soundLayer muted="true">"#);
    assert_eq!(load(&selected(&muted)).to_csd().unwrap(), reference);
    let doc = load(&selected(&group));
    for result in [doc.to_csd(), doc.to_disk_csd()] {
        assert!(matches!(result, Err(error) if error.path.ends_with("/csdText")));
    }
}

#[test]
fn historical_timing_survives_movement_and_replay_without_changing_generation() {
    use blue_data::project::{SelectionEdit, SelectionMove};
    for (kind, original) in [
        ("LineObject", LINE),
        ("ZakLineObject", ZAK),
        ("CSDSoundObject", EMBEDDED),
    ] {
        let baseline = load(&placed(original));
        let saved = save(&baseline);
        let (_, body) = saved.split_once(&format!("{kind}\"")).unwrap();
        let (fields, _) = body.split_once("</soundObject>").unwrap();
        assert!(fields.contains("<timeBehavior>0</timeBehavior>"));
        for mode in ["-1", "NOT_SUPPORTED"] {
            let xml = original.replacen(
                '>',
                &format!(
                    r#"><timeBehavior>{mode}</timeBehavior><repeatPoint type="FRAME"><frameCount>240</frameCount></repeatPoint>"#
                ),
                1,
            );
            let mut doc = load(&placed(&xml));
            let before = save(&doc);
            assert!(before.contains("<timeBehavior>-1</timeBehavior>"));
            assert!(before.contains("<frameCount>240</frameCount>"));
            let reopened = load(&before);
            assert_eq!(save(&reopened), before);
            if original != EMBEDDED {
                for loaded in [&doc, &reopened] {
                    assert_eq!(loaded.to_csd().unwrap(), baseline.to_csd().unwrap());
                    assert_eq!(
                        loaded.to_disk_csd().unwrap(),
                        baseline.to_disk_csd().unwrap()
                    );
                }
            } else {
                for result in [doc.to_csd(), doc.to_disk_csd()] {
                    assert!(result.unwrap_err().path.ends_with("/csdText"));
                }
            }
            let timeline = doc.keyed_score_timeline();
            let layer = &timeline[0].layers[0];
            let movement = doc.selection_patch(SelectionEdit::Move {
                moves: vec![SelectionMove {
                    target: layer.objects[1].key.to_opaque_id(),
                    layer: layer.key.to_opaque_id(),
                }],
                delta: 1.,
            });
            let change = doc
                .submit(ProjectOperation::Selection(movement))
                .unwrap()
                .unwrap();
            let after = save(&doc);
            assert_ne!(after, before);
            assert!(after.contains("<timeBehavior>-1</timeBehavior>"));
            assert!(after.contains("<frameCount>240</frameCount>"));
            assert_eq!(save(&load(&after)), after);
            let undo = doc.replay(&change.inverse).unwrap();
            assert_eq!(save(&doc), before);
            assert_eq!(doc.keyed_score_timeline(), timeline);
            doc.replay(&undo.inverse).unwrap();
            assert_eq!(save(&doc), after);
        }
    }
}

#[test]
fn line_history_can_restore_but_public_edits_cannot_introduce_the_sentinel() {
    for original in [LINE, ZAK] {
        check_timing_history(original);
    }
}

fn check_timing_history(original: &str) {
    use blue_data::project::{EditError, ObjectPropertyEdit, TimeBehavior};
    let input = original.replacen(
        '>',
        "><timeBehavior>-1</timeBehavior><repeatPoint>1</repeatPoint>",
        1,
    );
    let mut doc = load(&placed(&input));
    let before = save(&doc);
    let target = doc.object_properties_targets().pop().unwrap();
    assert_eq!(target.time_behavior, TimeBehavior::NotSupported);
    let patch = |doc: &ProjectDocument, behavior| {
        ProjectOperation::ObjectProperties(doc.object_properties_patch(
            target.id.clone(),
            ObjectPropertyEdit::SetTimeBehavior { behavior },
        ))
    };
    let change = doc
        .submit(patch(&doc, TimeBehavior::Repeat))
        .unwrap()
        .unwrap();
    let after = save(&doc);
    assert_eq!(
        doc.object_properties(&target.id).unwrap().repeat_point,
        target.repeat_point
    );
    assert_eq!(
        doc.submit(patch(&doc, TimeBehavior::NotSupported))
            .unwrap_err(),
        EditError::ObjectTimeBehaviorUnavailable
    );
    assert_eq!(save(&doc), after);
    let undo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.object_properties(&target.id).unwrap(), target);
    assert_eq!(save(&doc), before);
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(save(&doc), after);
}

#[test]
fn malformed_embedded_csd_reports_the_original_path_without_replacing_the_document() {
    let mut doc = load(&placed(EMBEDDED));
    let before = save(&doc);
    let state = doc.history_state();
    let revision = doc.revision();
    let timeline = doc.keyed_score_timeline();
    for (bad, suffix) in [
        (
            "<timeBehavior>-2</timeBehavior><repeatPoint>1</repeatPoint>",
            "timeBehavior[1]",
        ),
        (
            "<timeBehavior>NOT_SUPPORTED</timeBehavior><timeBehavior>0</timeBehavior>",
            "timeBehavior[2]",
        ),
        ("<csdText/><csdText/>", "csdText[2]"),
        ("<csdText><nested/></csdText>", "csdText[1]/nested[1]"),
        ("<score/>", "score[1]"),
    ] {
        let object = format!(r#"<soundObject type="CSDSoundObject">{bad}</soundObject>"#);
        let report = doc.load_xml(&placed(&frozen(&object)), "broken.blue", "broken");
        assert!(!report.ok);
        let error = report.diagnostics.last().unwrap();
        assert_eq!(error.source.label, "broken.blue");
        assert_eq!(
            error.issue.path,
            format!(
                "/blueData/score[1]/soundObject[1]/soundLayer[1]/soundObject[2]/soundObject[1]/{suffix}"
            )
        );
        assert_eq!(doc.history_state(), state);
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.keyed_score_timeline(), timeline);
        assert_eq!(save(&doc), before);
    }
}
