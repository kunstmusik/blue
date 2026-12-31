use blue_data::project::{MixerEdit, ProjectDocument, ProjectOperation};

const STUDY: &str = include_str!("../../../fixtures/mixer-insert-study.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "mixer.blue", "gate-study");
    assert!(report.ok, "{report:?}");
    document
}

fn gates(document: &ProjectDocument) -> Vec<u8> {
    document
        .to_realtime_playback_csd()
        .unwrap()
        .mixer_gate_bindings
        .unwrap()
        .gates
        .into_iter()
        .map(|gate| gate.initial)
        .collect()
}

#[test]
fn solo_output_selection_uses_authored_names_and_preserves_csound_aliases() {
    for (destination, source_included) in [("Aux 1", true), ("Aux_1", false)] {
        let xml = STUDY
            .replace("<name>Bus</name>", "<name>Aux 1</name>")
            .replacen(
                "<outChannel>Master</outChannel>",
                &format!("<outChannel>{destination}</outChannel>"),
                1,
            );
        let mut document = load(&xml);
        assert_eq!(gates(&document), [1, 1, 1]);
        let target = document.mixer_snapshot().channels[1].id.clone();
        let edit = document.mixer_patch(MixerEdit::SetChannelGates {
            target,
            solo: Some(true),
            muted: None,
        });
        let change = document
            .submit(ProjectOperation::Mixer(edit))
            .unwrap()
            .unwrap();

        let mixer = document.mixer_snapshot();
        let source = &mixer.channels[0];
        assert_eq!(source.output, destination);
        assert_eq!(source.output_included, source_included);
        assert_eq!(source.output_excluded_by_solo, !source_included);
        assert_eq!(source.reaches_audible_output, source_included);
        assert_eq!(gates(&document), [u8::from(source_included), 1, 1]);
        let disk = document.to_disk_csd().unwrap();
        assert!(disk.contains("ga_bluesub_Aux_1_0\t+=\tga_bluemix_0_0"));
        assert_eq!(
            disk.contains("ga_bluemix_0_0 = ga_bluemix_0_0 * 0"),
            !source_included
        );

        let xml = document.project().unwrap().save_xml();
        let reloaded = load(&xml);
        assert_eq!(gates(&reloaded), gates(&document));
        assert_eq!(reloaded.to_disk_csd().unwrap(), disk);
        let redo = document.replay(&change.inverse).unwrap();
        assert_eq!(gates(&document), [1, 1, 1]);
        document.replay(&redo.inverse).unwrap();
        assert_eq!(document.project().unwrap().save_xml(), xml);
        assert_eq!(gates(&document), [u8::from(source_included), 1, 1]);
    }
}

#[test]
fn solo_policy_resolves_source_names_with_a_different_physical_bus() {
    let xml = STUDY
        .replace("<name>Bus</name>", "<name>Aux 1</name>")
        .replacen("<outChannel>Master</outChannel>", "<outChannel>Aux_1</outChannel>", 1)
        .replace(
            r#"<channelList list="channels">"#,
            r#"<channelList list="channels"><channel><name>Aux_1</name><solo>true</solo></channel>"#,
        );
    let document = load(&xml);
    assert_eq!(gates(&document), [1, 1, 0, 1]);
    let snapshot = document.mixer_snapshot();
    assert!(snapshot.channels[1].output_included);
    assert!(snapshot.channels[1].reaches_audible_output);
    assert!(snapshot.channels[2].output_excluded_by_solo);
    let disk = document.to_disk_csd().unwrap();
    assert!(disk.contains("ga_bluesub_Aux_1_0\t+=\tga_bluemix_1_0"));

    let invalid_send = xml.replacen(
        r#"<effectsChain bin="pre"/>"#,
        r#"<effectsChain bin="pre"><send><sendChannel>Aux_1</sendChannel></send></effectsChain>"#,
        1,
    );
    assert_eq!(
        load(&invalid_send).to_disk_csd().unwrap_err().message,
        "Missing send target."
    );
}

#[test]
fn solo_policy_includes_the_authored_master_edge() {
    let xml = STUDY
        .replace(
            "<name>Master</name><outChannel>Master</outChannel>",
            "<name>Master</name><outChannel>Bus</outChannel>",
        )
        .replace(
            "<name>Bus</name><outChannel>Master</outChannel><level>0</level><muted>false</muted><solo>false</solo>",
            "<name>Bus</name><outChannel>Master</outChannel><level>0</level><muted>true</muted><solo>true</solo>",
        );
    let document = load(&xml);
    assert_eq!(gates(&document), [1, 0, 1]);
    let snapshot = document.mixer_snapshot();
    assert!(snapshot.channels[0].reaches_audible_output);
    assert!(!snapshot.channels[1].reaches_audible_output);
    assert!(snapshot.channels[2].reaches_audible_output);
    let disk = document.to_disk_csd().unwrap();
    assert!(disk.contains("outc ga_bluesub_Master_0, ga_bluesub_Master_1"));
    assert!(!disk.contains("ga_bluesub_Bus_0\t+=\tga_bluesub_Master_0"));
}
