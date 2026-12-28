//! Public Rust entry points, independent of the Node/TypeScript parity harness.
use blue_data::project::{ProjectDocument, ProjectEdit};

const SINE: &str = include_str!("../../../fixtures/sine.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "sine.blue", "native");
    assert!(report.ok, "{report:?}");
    doc
}

#[test]
fn sine_profiles_follow_edits_without_mutating_xml() {
    let mut doc = load(SINE);
    let original = doc.to_csd().unwrap();
    assert!(original.contains("\tinstr 1\t;Sine\nifreq = p4"));
    assert!(original.contains("\ni1\t0.0\t2\t440\t0.2\ne\n"));
    let undo = doc
        .edit(ProjectEdit {
            instrument: None,
            title: Some("Rust & Blue".into()),
            score_text: Some("i1 0 2 660 0.25".into()),
        })
        .unwrap();
    let xml = doc.project().unwrap().save_xml();
    let realtime = doc.to_csd().unwrap();
    let disk = doc.to_disk_csd().unwrap();
    assert!(realtime.contains("; \"Rust & Blue\"\n"));
    assert!(realtime.contains("sr=44100\nksmps=64\nnchnls=2\n0dbfs=1\n"));
    assert!(realtime.contains("\ni1\t0.0\t2\t660\t0.25\ne\n"));
    assert_eq!(realtime.replace("ksmps=64", "ksmps=1"), disk);
    assert_eq!(doc.to_csd().unwrap(), realtime);
    assert_eq!(doc.project().unwrap().save_xml(), xml);
    let saved = load(&xml);
    assert_eq!(saved.to_csd().unwrap(), realtime);
    assert_eq!(saved.to_disk_csd().unwrap(), disk);
    doc.edit(undo).unwrap();
    assert_eq!(doc.to_csd().unwrap(), original);
}

#[test]
fn failed_replacement_blocks_compilation_until_successful_reload() {
    let mut doc = ProjectDocument::default();
    assert!(doc.to_csd().is_err() && doc.to_disk_csd().is_err());
    assert!(doc.load_xml(SINE, "ok.blue", "first").ok);
    let original = doc.to_csd().unwrap();
    let xml = doc.project().unwrap().save_xml();
    assert!(!doc.load_xml("<broken>", "bad.blue", "bad").ok);
    assert_eq!(doc.project().unwrap().save_xml(), xml);
    assert!(doc.to_csd().is_err() && doc.to_disk_csd().is_err());
    assert!(doc.load_xml(&xml, "recovered.blue", "second").ok);
    assert_eq!(doc.to_csd().unwrap(), original);
    let undo = doc
        .edit(ProjectEdit {
            instrument: None,
            title: None,
            score_text: Some("i1 0 1 440 0.2\ni1 0".into()),
        })
        .unwrap();
    let error = doc.to_csd().unwrap_err();
    assert!(error.path.ends_with("/score"));
    assert!(error.message.contains("line 2"));
    assert!(doc.to_disk_csd().is_err());
    doc.edit(undo).unwrap();
    assert_eq!(doc.to_csd().unwrap(), original);
}

#[test]
fn only_the_chosen_profiles_audio_settings_must_be_valid() {
    let disk_error = load(&SINE.replace("<diskKsmps>1", "<diskKsmps>0"));
    assert_eq!(disk_error.to_csd(), load(SINE).to_csd());
    assert!(
        disk_error
            .to_disk_csd()
            .unwrap_err()
            .message
            .contains("ksmps")
    );
    for (field, invalid) in [
        ("<sampleRate>44100", "<sampleRate>NaN"),
        ("<channels>2", "<channels>257"),
        ("<ksmps>64", "<ksmps>2147483647"),
        ("<zeroDbFS>1", "<zeroDbFS>bad"),
    ] {
        let doc = load(&SINE.replace(field, invalid));
        assert!(doc.to_csd().is_err());
        assert_eq!(doc.to_disk_csd(), load(SINE).to_disk_csd());
    }
}

#[test]
fn selected_end_is_temporary_and_disk_can_render_the_whole_project() {
    let xml = SINE
        .replace("arrangementId=\"1\"", "arrangementId=\"7\"")
        .replace("i1 0 2", "i7 0 2")
        .replace("</projectProperties>", "<diskAlwaysRenderEntireProject>true</diskAlwaysRenderEntireProject></projectProperties>")
        .replace("</blueData>", "<renderStartTime>0.5</renderStartTime><renderEndTime>1.5</renderEndTime></blueData>");
    let doc = load(&xml);
    let saved = doc.project().unwrap().save_xml();
    let selected = doc.to_csd().unwrap();
    assert!(selected.contains("\tinstr 8\t;untitled\nevent \"e\", 0, 0, 0.1"));
    assert!(selected.contains("\ni8\t1.0\t0.1\ne\n"));
    assert!(!selected.contains("\ni7\t"));
    let disk = doc.to_disk_csd().unwrap();
    assert!(!disk.contains("instr 8"));
    assert!(disk.contains("\ni7\t0.0\t2\t440\t0.2\ne\n"));
    assert_eq!(doc.project().unwrap().save_xml(), saved);
}

#[test]
fn unsupported_orchestra_constructs_do_not_emit_partial_csd() {
    for (field, replacement) in [
        ("arrangementId=\"1\"", "arrangementId=\"1&#10;bad\""),
        ("outs aout, aout", "aL, aR blueMixerIn"),
        (
            "<name>Sine</name>",
            "<globalOrc>;[once]{&#10;abc</globalOrc>",
        ),
    ] {
        let doc = load(&SINE.replace(field, replacement));
        assert!(doc.to_csd().is_err() && doc.to_disk_csd().is_err());
    }
}

#[test]
fn a_saved_selector_compares_a_literal_without_creating_a_live_binding() {
    let xml = include_str!("../../../fixtures/live-selector.blue");
    for label in ["old.wav", "new.wav"] {
        let doc = load(&xml.replace("old.wav", label));
        let saved = doc.project().unwrap().save_xml();
        let reopened = load(&saved);
        let comparison = format!(r#"kDiff strcmpk "{label}", "new.wav""#);
        for current in [&doc, &reopened] {
            let plan = current.to_realtime_engine_plan().unwrap();
            assert!(plan.playback.string_channels.is_empty());
            assert!(current.prepare_cold_mixer_routing(&plan).is_err());
            for csd in [
                current.to_csd().unwrap(),
                current.to_disk_csd().unwrap(),
                plan.playback.csd_text,
            ] {
                assert_eq!(csd.matches(&comparison).count(), 1);
                assert!(csd.contains("aout1 = ain2 * gk_blue_auto2 * kFile"));
            }
            assert_eq!(current.project().unwrap().save_xml(), saved);
        }
    }
    for rejected in [
        xml.replace("old.wav", "../old.wav"),
        xml.replace("old.wav", "old.wav&quot;"),
        xml.replace("kDiff strcmpk", "kDiff strcmp"),
    ] {
        let doc = load(&rejected);
        for failure in [
            doc.to_csd().unwrap_err(),
            doc.to_disk_csd().unwrap_err(),
            doc.to_realtime_engine_plan().unwrap_err(),
        ] {
            assert_eq!(
                failure.message,
                "Effect file selector requires a string channel."
            );
        }
    }
}
