use blue_data::project::{
    ChangeKind, CsdOptions, EditError, MixerEdit, ProjectDocument, ProjectOperation,
};

const STUDY: &str = include_str!("../../../fixtures/mixer-insert-study.blue");
const LINEAR: &str = "peak-rms-linear-plus-6";
const MIXING: &str = "peak-rms-mixing-plus-6";

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "meters.blue", "meter-prefs");
    assert!(report.ok, "{report:?}");
    doc
}

fn profile(profile: &str) -> MixerEdit {
    MixerEdit::SetMeterProfile {
        profile: profile.into(),
    }
}

#[test]
fn authored_meter_preferences_round_trip_independently_of_realtime_output_lanes() {
    let legacy = load(STUDY).mixer_snapshot();
    assert!(!legacy.meters_enabled);
    assert_eq!(legacy.meter_profile, LINEAR);
    assert_eq!(legacy.output_channels, Some(2));
    let (before_mixer, rest) = STUDY.split_once("<mixer>").unwrap();
    let (_, after_mixer) = rest.split_once("</mixer>").unwrap();
    let missing_mixer = load(&format!("{before_mixer}{after_mixer}")).mixer_snapshot();
    assert!(!missing_mixer.meters_enabled);
    assert_eq!(missing_mixer.meter_profile, LINEAR);

    let base = STUDY.replace("<channels>2</channels>", "<channels>4</channels>");
    for key in [
        MIXING,
        LINEAR,
        "k20-rms-peak",
        "k14-rms-peak",
        "k12-rms-peak",
    ] {
        let xml = base.replace(
            "<mixer>",
            &format!("<mixer><enableMeters>true</enableMeters><meterProfile>\n \u{feff}{key}\t </meterProfile>"),
        );
        let mut doc = load(&xml);
        let snapshot = doc.mixer_snapshot();
        assert!(snapshot.meters_enabled);
        assert_eq!(snapshot.meter_profile, key);
        assert_eq!(snapshot.output_channels, Some(4));
        assert_eq!(doc.realtime_meter_dimensions(), Some((3, 4)));
        let disabled = MixerEdit::SetMetersEnabled { enabled: false };
        assert_eq!(disabled.label(), "Disable Mixer Meters");
        let change = doc
            .submit(ProjectOperation::Mixer(doc.mixer_patch(disabled)))
            .unwrap()
            .unwrap();
        assert_eq!(doc.realtime_meter_dimensions(), None);
        let saved = doc.project().unwrap().save_xml();
        assert!(saved.contains("<enableMeters>false</enableMeters>"));
        assert!(saved.contains(&format!("<meterProfile>{key}</meterProfile>")));
        let reopening = load(&saved);
        assert_eq!(reopening.project().unwrap().save_xml(), saved);
        let restored = reopening.mixer_snapshot();
        assert!(!restored.meters_enabled);
        assert_eq!(restored.meter_profile, key);
        assert_eq!(restored.output_channels, Some(4));

        let saved_state = doc.history_state();
        let redo = doc.replay(&change.inverse).unwrap();
        assert_eq!(doc.mixer_snapshot(), snapshot);
        assert_ne!(doc.history_state(), saved_state);
        doc.replay(&redo.inverse).unwrap();
        assert_eq!(doc.project().unwrap().save_xml(), saved);
        assert_eq!(doc.history_state(), saved_state);
    }

    for count in ["0", "257", "array", "2.5"] {
        let invalid = STUDY.replace(
            "<channels>2</channels>",
            &format!("<channels>{count}</channels>"),
        );
        let doc = load(&invalid);
        assert_eq!(doc.mixer_snapshot().output_channels, None);
        assert!(doc.to_csd().is_err());
    }
}

#[test]
fn meter_edit_history_restores_settings_without_altering_channels_or_default_generation() {
    let mut doc = load(STUDY);
    let original = doc.mixer_snapshot();
    let original_xml = doc.project().unwrap().save_xml();
    let initial = doc.history_state();
    let csd = doc.to_csd().unwrap();
    let disk = doc.to_disk_csd().unwrap();
    let with_meters = CsdOptions {
        emit_metering: true,
    };
    let opt_in = doc.to_csd_with_options(with_meters).unwrap();
    assert!(opt_in.meter_binding_map.is_some());

    let enable = MixerEdit::SetMetersEnabled { enabled: true };
    assert_eq!(enable.label(), "Enable Mixer Meters");
    let enable_patch = ProjectOperation::Mixer(doc.mixer_patch(enable));
    let enabled = doc.submit(enable_patch.clone()).unwrap().unwrap();
    assert_eq!(enabled.kind, ChangeKind::Mixer);
    let enabled_state = doc.history_state();

    let select = profile("k14-rms-peak");
    assert_eq!(select.label(), "Set Mixer Meter Profile");
    let mixed = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(select)))
        .unwrap()
        .unwrap();
    assert_eq!(mixed.kind, ChangeKind::Mixer);
    let saved_state = doc.history_state();
    let saved = doc.project().unwrap().save_xml();
    let committed = doc.mixer_snapshot();
    assert_eq!(committed.channels, original.channels);
    assert_eq!(load(&saved).mixer_snapshot().meter_profile, "k14-rms-peak");
    assert_eq!(doc.to_csd().unwrap(), csd);
    assert_eq!(doc.to_disk_csd().unwrap(), disk);
    assert_eq!(
        doc.to_disk_csd_with_options(with_meters).unwrap().csd_text,
        disk
    );
    let replay_render = doc.to_csd_with_options(with_meters).unwrap();
    assert_eq!(replay_render.csd_text, opt_in.csd_text);
    assert_eq!(replay_render.meter_binding_map, opt_in.meter_binding_map);

    let redo_profile = doc.replay(&mixed.inverse).unwrap();
    assert_eq!(redo_profile.kind, ChangeKind::Mixer);
    assert_eq!(doc.history_state(), enabled_state);
    assert_eq!(doc.mixer_snapshot().meter_profile, LINEAR);
    let redo_enabled = doc.replay(&enabled.inverse).unwrap();
    assert_eq!(redo_enabled.kind, ChangeKind::Mixer);
    assert_eq!(doc.history_state(), initial);
    assert_eq!(doc.mixer_snapshot(), original);

    let unchanged_revision = doc.revision();
    let no_op = ProjectOperation::Mixer(doc.mixer_patch(profile(LINEAR)));
    assert!(doc.submit(no_op).unwrap().is_none());
    assert_eq!(
        doc.submit(enable_patch).unwrap_err(),
        EditError::StaleRevision
    );
    for key in ["other", "", "K14-rms-peak", " k14-rms-peak"] {
        let invalid = ProjectOperation::Mixer(doc.mixer_patch(profile(key)));
        assert_eq!(
            doc.submit(invalid).unwrap_err(),
            EditError::InvalidMixerMeterProfile
        );
    }
    assert_eq!(doc.revision(), unchanged_revision);
    assert_eq!(doc.project().unwrap().save_xml(), original_xml);
    doc.replay(&redo_enabled.inverse).unwrap();
    let undo_selected = doc.replay(&redo_profile.inverse).unwrap();
    assert_eq!(doc.history_state(), saved_state);
    assert_eq!(doc.mixer_snapshot(), committed);
    assert_eq!(doc.project().unwrap().save_xml(), saved);

    let abandoned = doc.replay(&undo_selected.inverse).unwrap();
    let branch = doc
        .submit(ProjectOperation::Mixer(doc.mixer_patch(profile(MIXING))))
        .unwrap()
        .unwrap();
    assert_eq!(
        doc.replay(&abandoned.inverse).unwrap_err(),
        EditError::HistoryStateMismatch
    );
    assert_ne!(doc.history_state(), saved_state);
    assert_eq!(doc.mixer_snapshot().meter_profile, MIXING);
    assert_eq!(doc.mixer_snapshot().channels, original.channels);
    doc.replay(&branch.inverse).unwrap();
    assert_eq!(doc.history_state(), enabled_state);
    assert_eq!(
        doc.replay(&abandoned.inverse).unwrap_err(),
        EditError::RedoUnavailable
    );
}

#[test]
fn malformed_meter_xml_keeps_the_previous_document() {
    let mut doc = load(&STUDY.replace("<mixer>", "<mixer><enableMeters>true</enableMeters>"));
    assert_eq!(doc.realtime_meter_dimensions(), Some((3, 2)));
    let initial = doc.mixer_snapshot();
    let before = doc.project().unwrap().save_xml();
    for malformed in [
        "<enableMeters>yes</enableMeters>",
        "<meterProfile/>",
        "<meterProfile>unsupported</meterProfile>",
        "<meterProfile>k14-rms-peak</meterProfile><meterProfile>k12-rms-peak</meterProfile>",
    ] {
        let invalid = STUDY.replace("<mixer>", &format!("<mixer>{malformed}"));
        let report = doc.load_xml(&invalid, "invalid.blue", "invalid");
        assert!(!report.ok, "{malformed}: {report:?}");
        assert_eq!(doc.mixer_snapshot(), initial);
        assert_eq!(doc.project().unwrap().save_xml(), before);
        assert!(doc.realtime_meter_dimensions().is_none());
    }
}
