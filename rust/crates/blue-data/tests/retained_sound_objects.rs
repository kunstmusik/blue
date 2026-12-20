//! XML-only placements retain their contents without becoming active generators.
use blue_data::project::{ProjectDocument, ProjectEdit, ProjectOperation};

const SINE: &str = include_str!("../../../fixtures/sine.blue");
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
        ZAK.replace("<zakSpace>", "<timeBehavior>-1</timeBehavior><zakSpace>"),
        ZAK.replace(
            "<zakSpace>",
            "<timeBehavior>NOT_SUPPORTED</timeBehavior><zakSpace>",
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
    for (kind, input) in [
        ("ZakLineObject", ZAK.to_owned()),
        (
            "FrozenSoundObject",
            frozen(
                r#"<soundObject type="PythonObject" onLoadProcessable="true"><pythonCode>unreachable</pythonCode></soundObject>"#,
            ),
        ),
    ] {
        let doc = load(&placed(&input));
        let before = save(&doc);
        for result in [doc.to_csd(), doc.to_disk_csd()] {
            let error = result.unwrap_err();
            assert!(error.message.contains(kind), "{error:?}");
        }
        assert_eq!(save(&doc), before);
    }
}
