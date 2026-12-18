//! Direct host API checks complement byte-for-byte TypeScript comparisons.
use blue_data::project::ProjectDocument;
const SINE: &str = include_str!("../../../../skills/blue-projects/assets/example.blue");

fn loaded(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "play.blue", "test-id");
    assert!(report.ok, "{report:?}");
    doc
}

#[test]
fn playback_uses_an_isolated_authored_tempo_but_live_ignores_timeline() {
    let xml = loaded(SINE)
        .project()
        .unwrap()
        .save_xml()
        .replace(
            "<tempoMap>\n        <enabled>false",
            "<tempoMap>\n        <enabled>true",
        )
        .replace(
            "    <globalSco></globalSco>\n  </globalOrcSco>",
            "    <globalSco>t 0 95 2 110</globalSco>\n  </globalOrcSco>",
        );
    let doc = loaded(&xml);
    let playback = doc.to_realtime_playback_csd().unwrap();
    assert!(playback.csd_text.contains("t 0 95 2 110\n\ni1"));
    assert!(doc.to_csd().unwrap().contains("t 0 95 2 110\nt 0 "));
    assert!(playback.midi_instrument_targets.is_empty());
    let live = doc.to_blue_live_csd().unwrap();
    assert!(live.csd_text.contains("t 0 95 2 110\ne 36000"));
    assert!(live.csd_text.contains("turnoff2 1, 0, 1"));
    assert!(!live.csd_text.contains("i1\t0.0"));
    assert_eq!(live.midi_instrument_targets[0].assignment_id, "1");
    assert_eq!(doc.project().unwrap().save_xml(), xml);
}

#[test]
fn live_named_targets_and_invalid_replacement() {
    let mut doc = loaded(
        &SINE
            .replace("arrangementId=\"1\"", "arrangementId=\"Bell\"")
            .replace("i1 0 2 440 0.2", "i1 0"),
    );
    assert!(doc.to_realtime_playback_csd().is_err());
    let live = doc.to_blue_live_csd().unwrap();
    assert!(
        live.csd_text
            .contains("insno00 nstrnum \"Bell\"\nturnoff2 insno00, 0, 1")
    );
    assert_eq!(
        live.midi_instrument_targets[0].runtime_instrument_id,
        "Bell"
    );
    assert!(!doc.load_xml("<bad>", "bad.blue", "other").ok);
    assert!(doc.to_blue_live_csd().is_err());
    assert!(doc.to_realtime_playback_csd().is_err());
    assert!(doc.to_runtime_score_csd(true).is_err());
    assert!(doc.load_xml(SINE, "ok.blue", "reload").ok);
    assert_eq!(
        doc.to_blue_live_csd().unwrap().midi_instrument_targets[0].assignment_id,
        "1"
    );
}

#[test]
fn scheduler_owns_the_entire_timeline_and_uses_only_enabled_targets() {
    let section = r#"<instrumentAssignment arrangementId="3" isEnabled="false">
        <instrument type="blue.orchestra.GenericInstrument">
        <instrumentText>out 0</instrumentText>
        </instrument>
        </instrumentAssignment>
        </arrangement>
        <renderStartTime>1</renderStartTime>
        <renderEndTime>1.5</renderEndTime>"#;
    let xml = SINE.replace("</arrangement>", section);
    let doc = loaded(&xml);
    let scheduled = doc.to_runtime_score_csd(false).unwrap();
    let shared = doc.to_runtime_score_csd(true).unwrap();
    assert_eq!(scheduled.events, ["i1\t0.0\t2\t440\t0.2"]);
    assert_eq!(scheduled.events, shared.events);
    assert_eq!(shared.enabled_targets, [1]);
    assert_eq!(shared.startup.midi_instrument_targets.len(), 1);
    assert!(scheduled.startup.midi_instrument_targets.is_empty());
    for r in [scheduled, shared] {
        assert!(r.startup.csd_text.contains(";@blue-score-host-v1"));
        assert!(r.startup.csd_text.contains("f 0 z\n\ne\n"));
        assert!(!r.startup.csd_text.contains(&r.events[0]));
        assert!(
            !r.startup_dependency_signature
                .contains(";@blue-score-host-v1")
        );
    }
}

#[test]
fn live_sets_retain_missing_references_and_reject_duplicate_ids_atomically() {
    let section = r#"<liveData>
        <liveObjectBins columns="1" rows="2">
        <bin>
        <liveObject uniqueId="A"/>
        <null/>
        </bin>
        </liveObjectBins>
        <liveObjectSetList>
        <liveObjectSet name="set">
        <liveObjectRef>absent</liveObjectRef>
        </liveObjectSet>
        </liveObjectSetList>
        </liveData>
        <score>"#;
    let xml = SINE.replacen("<score>", section, 1);
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "live.blue", "test");
    assert!(report.ok);
    assert_eq!(report.diagnostics[0].issue.code, "P-LIVE-UNRESOLVED-REF");
    let saved = doc.project().unwrap().save_xml();
    assert!(saved.contains("<liveObjectRef>absent</liveObjectRef>"));
    let duplicate = xml.replace("<null/>", "<liveObject uniqueId=\"A\"/>");
    assert!(!doc.load_xml(&duplicate, "duplicate.blue", "other").ok);
    assert_eq!(doc.project().unwrap().save_xml(), saved);
}

#[test]
fn mixer_parameter_identity_survives_reload_and_is_never_replaced_by_a_compilation_name() {
    let xml =
        loaded(SINE)
            .project()
            .unwrap()
            .save_xml()
            .replacen("<enabled>false", "<enabled>true", 1);
    let doc = loaded(&xml);
    let p = doc.to_realtime_playback_csd().unwrap();
    assert_eq!(p.parameters[0].unique_id, "test-id-0");
    assert_eq!(p.parameters[0].compilation_var_name, "gk_blue_auto0");
    let reloaded = loaded(&doc.project().unwrap().save_xml())
        .to_blue_live_csd()
        .unwrap();
    assert_eq!(
        p.mixer_gate_bindings.unwrap().signature,
        reloaded.mixer_gate_bindings.unwrap().signature
    );
    assert!(!doc.project().unwrap().save_xml().contains("gk_blue_auto"));
}

fn machine(output: &str, mode: &str, notes: &str) -> String {
    SINE.replace("</soundLayer>",&format!(r#"<soundObject type="Machine"><outputMode>{output}</outputMode>
      <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name><instrumentText>outs 0, 0</instrumentText></instrument>
      <scoreGeneration mode="{mode}" languageType="JAVASCRIPT"><code> retained </code><noteText>{notes}</noteText><commandLine/></scoreGeneration>
      <comment>machine</comment></soundObject></soundLayer>"#))
}

#[test]
fn machine_script_is_preserved_but_never_executed() {
    let doc = loaded(&machine("SCORE", "SCRIPT", ""));
    let saved = doc.project().unwrap().save_xml();
    assert!(saved.contains("<code> retained </code>"));
    assert!(
        doc.to_realtime_playback_csd()
            .unwrap_err()
            .message
            .contains("JAVASCRIPT")
    );
    assert!(doc.to_disk_csd().is_err());
    assert!(doc.to_runtime_score_csd(true).is_err());
    assert!(doc.to_blue_live_csd().is_ok());
    assert_eq!(loaded(&saved).project().unwrap().save_xml(), saved);
}

#[test]
fn private_machine_voice_is_not_a_live_or_shared_input_target() {
    let doc = loaded(&machine(
        "BOTH",
        "CSOUND_SCORE",
        "i&lt;MACHINE_ID&gt; 0 1 420",
    ));
    let saved = doc.project().unwrap().save_xml();
    let rendered = doc.to_realtime_playback_csd().unwrap();
    assert!(rendered.csd_text.contains("\tinstr 2\t;Private"));
    assert!(rendered.csd_text.contains("i2\t0.0\t4\t420"));
    assert!(doc.to_runtime_score_csd(true).is_err());
    let live = doc.to_blue_live_csd().unwrap();
    assert_eq!(live.midi_instrument_targets.len(), 1);
    assert!(!live.csd_text.contains(";Private"));
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    assert_eq!(loaded(&saved).to_csd().unwrap(), rendered.csd_text);
}

#[test]
fn shared_named_targets_reserve_but_do_not_schedule_the_disk_end() {
    let xml = SINE
        .replace("arrangementId=\"1\"", "arrangementId=\"Bell\"")
        .replace(
            "</blueData>",
            "<renderEndTime>1.25</renderEndTime></blueData>",
        );
    let shared = loaded(&xml).to_runtime_score_csd(true).unwrap();
    assert!(shared.enabled_targets.is_empty());
    assert_eq!(
        shared.startup.midi_instrument_targets[0].assignment_id,
        "Bell"
    );
    assert!(
        shared
            .startup
            .csd_text
            .contains(";@blue-project-performance-targets Bell")
    );
    assert!(
        shared
            .startup
            .csd_text
            .contains("instr 1 ; reserved disk render end")
    );
    assert!(!shared.startup.csd_text.contains("event \"e\""));
}
