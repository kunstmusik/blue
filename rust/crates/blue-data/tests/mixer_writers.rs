use blue_data::project::{EditError, MixerEdit, ProjectDocument, ProjectOperation};

const STUDY: &str = include_str!("../../../fixtures/mixer-insert-study.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "routing.blue", "writer-test");
    assert!(report.ok, "{report:?}");
    doc
}

fn voice(body: &str) -> String {
    STUDY.replace("blueMixerOut aTone, aTone", body)
}

fn reject(xml: &str, expected: EditError) {
    let mut doc = load(xml);
    let bus = doc.mixer_snapshot().channels[1].id.clone();
    let before = doc.project().unwrap().save_xml();
    let op = ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelLevel {
        target: bus.clone(),
        level: -10.,
    }));
    let undo = doc.submit(op).unwrap().unwrap();
    let redo = doc.replay(&undo.inverse).unwrap();
    let revision = doc.revision();
    for edit in [
        MixerEdit::RenameSubchannel {
            target: bus.clone(),
            name: "Hall".into(),
        },
        MixerEdit::RemoveSubchannel {
            target: bus.clone(),
        },
    ] {
        let patch = doc.mixer_patch(edit);
        assert_eq!(
            doc.submit(ProjectOperation::Mixer(patch)).unwrap_err(),
            expected
        );
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.project().unwrap().save_xml(), before);
    }
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.mixer_snapshot().channels[1].level, -10.);
}

#[test]
fn statically_named_writers_guard_removal_and_rename_without_running_user_code() {
    for body in [
        r#"blueMixerOut "Bus", aTone, aTone"#,
        r#"/*é🎵*/ blueMixerOut( /* muted */ "Bus", aTone, aTone) ; tail"#,
        r#"ga_bluesub_Bus_0 += aTone"#,
    ] {
        reject(&voice(body), EditError::MixerWriterReference);
    }
    for body in [
        r#"blueMixerOut "Bus, aTone"#,
        r#"blueMixerOut "ch$ROUTE", aTone"#,
        r#"blueMixerOut "$NAME", aTone"#,
        r#"blueMixerOut SBus, aTone"#,
        r#"#include "untrusted.orc""#,
    ] {
        reject(&voice(body), EditError::MixerUnresolvedWriter);
    }
    let script =
        voice("raise Exception('never run me')").replace("GenericInstrument", "PythonInstrument");
    reject(&script, EditError::MixerUnresolvedWriter);
    let mut doc = load(&script);
    let add = doc.mixer_patch(MixerEdit::AddSubchannel {});
    assert!(doc.submit(ProjectOperation::Mixer(add)).unwrap().is_some());
}

#[test]
fn dormant_helpers_effect_code_and_machine_templates_are_checked() {
    let helper = STUDY.replace("GenericInstrument","BlueSynthBuilder").replacen(
        "</instrument>",
        r#"<alwaysOnInstrumentText>blueMixerOut "Bus", aTone</alwaysOnInstrumentText></instrument>"#, 1
    ).replace(r#"isEnabled="true""#, r#"isEnabled="false""#);
    reject(&helper, EditError::MixerWriterReference);
    let named = STUDY.replace("GenericInstrument","BlueSynthBuilder")
        .replace(r#"arrangementId="1""#, r#"arrangementId="Bus""#)
        .replace("<name>Bus</name>", "<name>Bus_alwaysOn</name>")
        .replacen("</instrument>", "<alwaysOnInstrumentText>ga_bluesub_&lt;INSTR_NAME&gt;_0 += 0</alwaysOnInstrumentText></instrument>", 1);
    assert!(
        load(&named)
            .to_disk_csd()
            .unwrap()
            .contains("ga_bluesub_Bus_alwaysOn_0 += 0")
    );
    reject(&named, EditError::MixerUnresolvedWriter);
    let effect = STUDY.replacen("; Master Pre gain", r#"blueMixerOut "Bus", ain1"#, 1);
    reject(&effect, EditError::MixerWriterReference);
    let private = STUDY.replace("</soundLayer>", r#"
        <soundObject type="Machine"><outputMode>AUDIO</outputMode>
          <startTime>0</startTime><subjectiveDuration>1</subjectiveDuration>
          <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name>
            <instrumentText>blueMixerOut "Bus", aPrivate</instrumentText>
          </instrument>
          <scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT"><code/><noteText/><commandLine/></scoreGeneration>
          <comment/>
        </soundObject></soundLayer>"#);
    reject(&private, EditError::MixerWriterReference);
}

#[test]
fn expanded_builder_writer_and_literal_target_capture_are_rejected() {
    let builder = voice(r#"blueMixerOut "&lt;returnName&gt;", aTone, aTone"#)
        .replace("GenericInstrument", "BlueSynthBuilder")
        .replacen("</instrument>", r#"
        <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBTextField" uniqueId="destination">
                <objectName>returnName</objectName><textFieldWidth>96</textFieldWidth><value>Bus</value>
            </bsbObject>
        </bsbObject></graphicInterface></instrument>"#, 1);
    assert!(
        load(&builder)
            .to_disk_csd()
            .unwrap()
            .contains("ga_bluesub_Bus_0 +=")
    );
    reject(&builder, EditError::MixerWriterReference);

    let mut doc = load(&voice(r#"blueMixerOut "Hall", aTone"#));
    let rename = doc.mixer_patch(MixerEdit::RenameSubchannel {
        target: doc.mixer_snapshot().channels[1].id.clone(),
        name: "Hall".into(),
    });
    assert_eq!(
        doc.submit(ProjectOperation::Mixer(rename)).unwrap_err(),
        EditError::MixerWriterReference
    );
}

#[test]
fn default_name_skips_direct_writers_and_later_builder_control_offsets_are_protected() {
    let mut doc = load(&voice(r#"blueMixerOut "SubChannel2", aTone"#));
    let add = doc.mixer_patch(MixerEdit::AddSubchannel {});
    doc.submit(ProjectOperation::Mixer(add)).unwrap().unwrap();
    assert_eq!(doc.mixer_snapshot().channels[2].name, "SubChannel3");

    let interface = STUDY
        .split_once("<graphicInterface")
        .unwrap()
        .1
        .split_once("</parameterList>")
        .unwrap()
        .0;
    let builder = |id| {
        format!(
            r#"<instrumentAssignment arrangementId="{id}" isEnabled="true">
      <instrument type="blue.orchestra.BlueSynthBuilder" enabled="true"><name>Builder {id}</name>
      <instrumentText>blueMixerOut "&lt;gain&gt;", aTone</instrumentText>
      <graphicInterface>{}</parameterList></instrument></instrumentAssignment>"#,
            interface
                .split_once('>')
                .unwrap()
                .1
                .replace("master-pre-gain", &format!("gain-{id}"))
        )
    };
    let (head, rest) = STUDY.split_once("<arrangement>").unwrap();
    let (_, tail) = rest.split_once("</arrangement>").unwrap();
    let xml = format!(
        "{head}<arrangement>{}{}</arrangement>{tail}",
        builder(1),
        builder(2)
    )
    .replace("<name>Bus</name>", "<name>gk_blue_auto1</name>")
    .replacen(
        r#"blueMixerOut "&lt;gain&gt;", aTone"#,
        "blueMixerOut aTone",
        1,
    );
    let csd = load(&xml).to_disk_csd().unwrap();
    assert!(
        csd.lines()
            .any(|line| line.contains("ga_bluesub_gk_blue_auto1_0 +=") && line.ends_with("aTone")),
        "{csd}"
    );
    reject(&xml, EditError::MixerWriterReference);
}

#[test]
fn a_comment_string_or_unrelated_identifier_does_not_lock_a_return() {
    let mut doc = load(&voice(
        r#"; blueMixerOut "Bus", aTone
/* header
blueMixerOut "Bus", aTone
*/
Sinfo = {{blueMixerOut "Bus", aTone}}
Stext = "ga_bluesub_Bus_0"
ga_bluesub_Bus_longer_0 += aTone
blueMixerOutput "Bus"
blueMixerOut (aTone + (aTone * 0.5)), aTone // blueMixerOut "Bus", aTone"#,
    ));
    let remove = doc.mixer_patch(MixerEdit::RemoveSubchannel {
        target: doc.mixer_snapshot().channels[1].id.clone(),
    });
    let before = doc.project().unwrap().save_xml();
    let applied = doc
        .submit(ProjectOperation::Mixer(remove))
        .unwrap()
        .unwrap();
    doc.replay(&applied.inverse).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), before);
}
