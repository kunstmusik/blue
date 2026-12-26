use blue_data::project::{ArrangementEdit, ProjectDocument, ProjectOperation};

const SINE: &str = include_str!("../../../fixtures/sine.blue");
const AUDIO: &str = include_str!("../../../fixtures/mixer-track-audio.blue");
const LEGACY_BUILDER: &str = r#"<instrument type="blue.orchestra.BlueSynthBuilder">
  <name>Track voice</name><instrumentText>aSignal init &lt;gain&gt;&#10;blueMixerOut(aSignal, aSignal)</instrumentText>
  <alwaysOnInstrumentText>aLeft, aRight blueMixerIn&#10;blueMixerOut(aLeft, aRight)</alwaysOnInstrumentText>
  <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBGroup">
    <bsbObject type="blue.orchestra.blueSynthBuilder.BSBKnob" uniqueId="track-widget">
      <objectName>gain</objectName><automationAllowed>true</automationAllowed><value>0.25</value>
    </bsbObject>
  </bsbObject></graphicInterface>
  <bsbParameterList><parameter uniqueId="track-gain" name="gain" min="0" max="1" value="0.25"/></bsbParameterList>
</instrument>"#;

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "track-instruments.blue", "track-instruments");
    assert!(report.ok, "{:?}", report.diagnostics);
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn phrase(text: &str) -> String {
    format!(
        r#"<soundObject type="blue.soundObject.GenericScore"><subjectiveDuration>2</subjectiveDuration><timeBehavior>2</timeBehavior><score>{text}</score></soundObject>"#
    )
}

fn fixture(voice: &str) -> String {
    let disabled = r#"<instrumentAssignment arrangementId="8" isEnabled="false"><instrument type="blue.orchestra.GenericInstrument"><name>Reserved</name></instrument></instrumentAssignment>"#;
    SINE.replace("</arrangement>", &format!("{disabled}</arrangement>"))
        .replace(
            "  </score>",
            &format!(
                r#"<trackLayerGroup name="Tracks" uniqueId="group"><tracks>
                  <track uniqueId="target" name="Sine">{voice}{}</track>
                  <track uniqueId="missing" name="Sine">{}</track>
                </tracks></trackLayerGroup></score>"#,
                phrase("i-1.250 0 1 330 0.25\ni named_p1 1 1 440 0.25"),
                phrase("i1 0 1 880 0.25"),
            ),
        )
}

fn legacy_x7() -> String {
    let operator_flags = "<operator>true</operator>".repeat(6);
    let envelope = r#"<envelopePoint x="80" y="90"/>"#.repeat(4);
    let operators = format!(
        "<operator><mode>0</mode><sync>0</sync><freqCoarse>1</freqCoarse>
         <freqFine>0</freqFine><detune>0</detune><breakpoint>40</breakpoint>
         <curveLeft>0</curveLeft><curveRight>0</curveRight><depthLeft>0</depthLeft>
         <depthRight>0</depthRight><keyboardRateScaling>0</keyboardRateScaling>
         <outputLevel>70</outputLevel><velocitySensitivity>0</velocitySensitivity>
         <modulationAmplitude>0</modulationAmplitude><modulationPitch>0</modulationPitch>
         {envelope}</operator>"
    )
    .repeat(6);
    format!(
        r#"<instrument type="blue.orchestra.BlueX7">
          <algorithmCommonData><algorithm>1</algorithm><feedback>0</feedback>
            <keyTranspose>24</keyTranspose>{operator_flags}
          </algorithmCommonData>
          <lfoData><speed>0</speed><delay>0</delay><PMD>0</PMD><AMD>0</AMD><wave>0</wave><sync>0</sync></lfoData>
          {operators}{envelope}<csoundPostCode>out aout</csoundPostCode>
        </instrument>"#
    )
}

#[test]
fn synthesized_track_parameters_cannot_capture_retained_ids() {
    let missing_id = LEGACY_BUILDER.replace(r#" uniqueId="track-gain""#, "");
    let missing_list = LEGACY_BUILDER.replace(
        r#"<bsbParameterList><parameter uniqueId="track-gain" name="gain" min="0" max="1" value="0.25"/></bsbParameterList>"#,
        "",
    );
    for (voice, suffix) in [
        (missing_id, "parameter-0"),
        (missing_list, "parameter-0"),
        (legacy_x7(), "x7-0"),
    ] {
        let old = format!("track-track-instrument-{suffix}");
        let dangling = format!("track-instruments-track-0-track-instrument-{suffix}");
        let explicit = format!("track-instruments-track-1-track-instrument-{suffix}");
        let arranged = LEGACY_BUILDER.replace("track-gain", &explicit);
        let xml = fixture(&voice)
            .replace(r#"uniqueId="target""#, r#"uniqueId="track""#)
            .replace(
                r#"<soundLayer name="Layer 1">"#,
                &format!(
                    r#"<soundLayer name="Layer 1"><parameterId>{dangling}</parameterId>"#
                ),
            )
            .replacen("</track>", &format!("<parameterId>{old}</parameterId></track>"), 1)
            .replace(
                "</arrangement>",
                &format!(
                    r#"<instrumentAssignment arrangementId="2" isEnabled="true">{arranged}</instrumentAssignment></arrangement>"#
                ),
            );
        let mut doc = load(&xml);
        let snapshot = doc.automation_snapshot();
        let track_ids: Vec<_> = snapshot
            .parameters
            .iter()
            .filter(|parameter| parameter.kind == "track")
            .map(|parameter| parameter.id.as_str())
            .collect();
        assert!(
            track_ids
                .contains(&format!("track-instruments-track-2-track-instrument-{suffix}").as_str())
        );
        assert!(
            snapshot
                .layers
                .iter()
                .any(|layer| layer.track && layer.ids == [old.clone()])
        );
        assert!(
            snapshot
                .layers
                .iter()
                .any(|layer| !layer.track && layer.ids == [dangling.clone()])
        );
        assert!(
            !snapshot
                .parameters
                .iter()
                .any(|parameter| parameter.id == old || parameter.id == dangling)
        );
        assert_eq!(
            snapshot
                .parameters
                .iter()
                .filter(|parameter| parameter.id == explicit)
                .count(),
            1
        );

        let saved = save(&doc);
        let report = doc.load_xml(&saved, "track-instruments.blue", "canonical-reload");
        assert!(report.ok, "{:?}", report.diagnostics);
        assert_eq!(save(&doc), saved);

        let report = doc.load_xml(&xml, "track-instruments.blue", "different-load");
        assert!(report.ok, "{:?}", report.diagnostics);
        assert!(
            doc.automation_snapshot()
                .parameters
                .iter()
                .any(|parameter| {
                    parameter.kind == "track"
                        && parameter.id
                            == format!("different-load-track-0-track-instrument-{suffix}")
                })
        );
    }
}

#[test]
fn track_voices_are_render_local_and_keep_authored_targets_independent() {
    let voice = LEGACY_BUILDER.replace(
        "<alwaysOnInstrumentText>aLeft, aRight blueMixerIn&#10;blueMixerOut(aLeft, aRight)</alwaysOnInstrumentText>",
        "",
    );
    let mut doc = load(&fixture(&voice));
    let saved = save(&doc);
    assert!(saved.contains("uniqueId=\"track-gain\""));
    assert!(!saved.contains("bsbParameterList"));
    let playback = doc.to_realtime_playback_csd().unwrap();
    assert_eq!(playback.parameters[0].unique_id, "track-gain");
    let live = doc.to_blue_live_csd().unwrap();
    assert_eq!(
        live.midi_instrument_targets[1].track_id.as_deref(),
        Some("target")
    );
    assert_eq!(live.midi_instrument_targets[1].runtime_instrument_id, "9");
    assert!(live.csd_text.contains("turnoff2 9, 0, 1"));
    for csd in [doc.to_csd().unwrap(), doc.to_disk_csd().unwrap()] {
        assert!(csd.contains("\tinstr 9\t;Track voice"));
        assert!(csd.contains("i-9.250\t0.0\t1\t330\t0.25"));
        assert!(csd.contains("i9\t1.0\t1\t440\t0.25"));
        assert!(csd.contains("i1\t0.0\t1\t880\t0.25"));
    }
    assert_eq!(save(&doc), saved);
    assert_eq!(save(&load(&saved)), saved);

    let target = doc.instrument_targets()[0].id.clone();
    let edit = doc.arrangement_patch(ArrangementEdit::Renumber {
        target: target.clone(),
        id: "20".into(),
    });
    let changed = doc
        .submit(ProjectOperation::Arrangement(edit))
        .unwrap()
        .unwrap();
    let changed_xml = save(&doc);
    assert!(doc.to_csd().unwrap().contains("\tinstr 21\t;Track voice"));
    let redo = doc.replay(&changed.inverse).unwrap();
    assert_eq!(save(&doc), saved);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(save(&doc), changed_xml);

    let clipboard = doc.copy_instrument(&target).unwrap();
    let mut copy = doc.clone();
    let paste = copy.arrangement_patch(ArrangementEdit::Paste {
        insert_after: Some(target),
        clipboard,
    });
    copy.submit(ProjectOperation::Arrangement(paste))
        .unwrap()
        .unwrap();
    assert_eq!(
        doc.instrument_targets().len() + 1,
        copy.instrument_targets().len()
    );
    assert_eq!(save(&doc), changed_xml);
    assert_eq!(save(&copy).matches("uniqueId=\"track-gain\"").count(), 1);
}

#[test]
fn disabled_track_voice_and_mixed_order_survive_reload_and_bad_instrument_is_atomic() {
    let disabled =
        LEGACY_BUILDER.replacen("<instrument type", "<instrument enabled=\"false\" type", 1);
    let xml = AUDIO
        .replace(
            "<track name=\"Mono\" uniqueId=\"mono-track\">",
            &format!(
                "<track name=\"Mono\" uniqueId=\"mono-track\">{disabled}{}",
                phrase("i1 0 1"),
            ),
        )
        .replace(
            "</audioClip>\n        </track>",
            &format!("</audioClip>{}\n        </track>", phrase("i2 0 1")),
        );
    let mut doc = load(&xml);
    let saved = save(&doc);
    let track = saved
        .split_once("uniqueId=\"mono-track\"")
        .unwrap()
        .1
        .split_once("</track>")
        .unwrap()
        .0;
    assert!(track.contains("enabled=\"false\""));
    let first = track.find("<score>i1 0 1").unwrap();
    let audio = track.find("<audioClip>").unwrap();
    let last = track.find("<score>i2 0 1").unwrap();
    assert!(first < audio && audio < last);
    assert_eq!(save(&load(&saved)), saved);
    assert!(
        !doc.to_blue_live_csd()
            .unwrap()
            .csd_text
            .contains("Track voice")
    );

    let malformed = xml.replace("blue.orchestra.BlueSynthBuilder", "blue.orchestra.Unknown");
    let revision = doc.revision();
    let report = doc.load_xml(&malformed, "track-instruments.blue", "replacement");
    assert!(!report.ok);
    assert!(
        report.diagnostics[0]
            .issue
            .path
            .contains("/track[1]/instrument[1]")
    );
    assert_eq!(doc.revision(), revision);
    assert_eq!(save(&doc), saved);
}

#[test]
fn owned_body_and_always_on_helper_route_to_the_track_uid() {
    let xml = AUDIO
        .replace(
            "<track name=\"Mono\" uniqueId=\"mono-track\">",
            &format!(
                "<track name=\"Mono\" uniqueId=\"mono-track\">{LEGACY_BUILDER}{}",
                phrase("i7 0 1")
            ),
        )
        .lines()
        .filter(|line| !line.contains("<audioClip>"))
        .collect::<Vec<_>>()
        .join("\n");
    let doc = load(&xml);
    for csd in [doc.to_csd().unwrap(), doc.to_disk_csd().unwrap()] {
        assert!(csd.contains("ga_bluemix_0_0 += aSignal"));
        assert!(csd.contains("aLeft = ga_bluemix_0_0"));
        assert!(csd.contains("ga_bluemix_0_0 = aLeft"));
        assert!(csd.contains("i1\t0.0\t1"));
    }
}

#[test]
fn machine_self_targets_remain_distinct_from_the_track_voice() {
    let voice = r#"<instrument type="blue.orchestra.GenericInstrument"><name>Track voice</name>
        <instrumentText>aSignal init p4</instrumentText></instrument>"#;
    let machine = r#"<soundObject type="Machine">
        <subjectiveDuration>2</subjectiveDuration><timeBehavior>2</timeBehavior><outputMode>BOTH</outputMode>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>Machine private voice</name>
          <instrumentText>aSignal init p4</instrumentText></instrument>
        <scoreGeneration mode="CSOUND_SCORE" languageType="JAVASCRIPT">
          <code/><noteText>i&lt;MACHINE_ID&gt;.25 0 1 0.4&#10;i1.5 1 1 0.5</noteText><commandLine/>
        </scoreGeneration><comment/>
    </soundObject>"#;
    let doc = load(&fixture(&format!("{voice}{machine}")));
    let csd = doc.to_csd().unwrap();
    assert!(csd.contains("\tinstr 9\t;Track voice"));
    assert!(csd.contains("\tinstr 10\t;Machine private voice"));
    assert!(csd.contains("i10.25\t0.0\t1\t0.4"));
    assert!(csd.contains("i9.5\t1.0\t1\t0.5"));
}

#[test]
fn track_blue_x7_values_are_writable() {
    use blue_data::project::EngineControlPolicy;

    let document = load(&fixture(&legacy_x7()));
    let plan = document.to_realtime_engine_plan().unwrap();
    for policy in [
        EngineControlPolicy::ActiveNote,
        EngineControlPolicy::NextNote,
    ] {
        let control = plan
            .controls
            .iter()
            .find(|control| control.policy == policy)
            .unwrap();
        plan.manual_preview(
            &document,
            &control.owner,
            &control.parameter_id,
            control.value,
        )
        .unwrap();
    }
}

#[test]
fn generated_arrangement_parameters_cannot_capture_layer_or_other_owner_ids() {
    let missing_id = LEGACY_BUILDER.replace(r#" uniqueId="track-gain""#, "");
    let (without_list, _) = LEGACY_BUILDER.split_once("<bsbParameterList>").unwrap();
    for (voice, suffix) in [
        (missing_id, "parameter-0"),
        (format!("{without_list}</instrument>"), "parameter-0"),
        (legacy_x7(), "x7-0"),
    ] {
        let prefix = "track-instruments-instrument-1";
        let dangling = format!("{prefix}-{suffix}");
        let explicit = format!("{prefix}-0-{suffix}");
        let linked = LEGACY_BUILDER.replace("track-gain", &explicit);
        let xml = SINE.replace("</arrangement>", &format!(
            r#"<instrumentAssignment arrangementId="2" isEnabled="true">{voice}</instrumentAssignment>
               <instrumentAssignment arrangementId="3" isEnabled="true">{linked}</instrumentAssignment>
               </arrangement>"#
        )).replace(
            r#"<soundLayer name="Layer 1">"#,
            &format!(r#"<soundLayer name="Layer 1"><parameterId>{dangling}</parameterId><parameterId>{explicit}</parameterId>"#),
        );
        let doc = load(&xml);
        let snapshot = doc.automation_snapshot();
        let count = |id: &str| snapshot.parameters.iter().filter(|p| p.id == id).count();
        assert_eq!(count(&dangling), 0);
        assert_eq!(count(&explicit), 1);
        assert_eq!(count(&format!("{prefix}-1-{suffix}")), 1);
        assert!(snapshot.layers[0].ids.contains(&dangling));
        assert!(snapshot.layers[0].ids.contains(&explicit));
        let saved = save(&doc);
        assert_eq!(save(&load(&saved)), saved);
    }
}
