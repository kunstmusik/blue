use blue_data::project::{
    ChangeKind, EditError, MidiInputEdit, MidiInputScale, MidiKeyMapping, MidiVelocityMapping,
    ProjectDocument, ProjectOperation,
};

const FIXTURE: &str = include_str!("../../../fixtures/scheduled-piano-roll.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "midi-input.blue", "midi-input");
    assert!(report.ok, "{report:?}");
    document
}

#[test]
fn mapping_edit_round_trips_and_history_travel_preserves_the_document() {
    let mut document = load(FIXTURE);
    let before = document.midi_input().unwrap();
    let target = document.instrument_targets()[0].id.clone();
    let xml = document.project().unwrap().save_xml();
    let csd = document.to_csd().unwrap();
    let saved = document.history_state();
    let revision = document.revision();
    let edit = MidiInputEdit {
        key_mapping: Some(MidiKeyMapping::Constant),
        velocity_mapping: Some(MidiVelocityMapping::Constant),
        pitch_constant: Some("legacý & retained".into()),
        amp_constant: Some(" 0x10 ".into()),
        scale: Some(MidiInputScale {
            name: "Just & odd".into(),
            base_frequency: 430.25,
            octave: 3.,
            ratios: vec![1., 1.25, 1.5],
        }),
    };
    let intent = ProjectOperation::MidiInput(document.midi_input_patch(edit.clone()));
    let change = document.submit(intent.clone()).unwrap().unwrap();
    assert_eq!(change.kind, ChangeKind::MidiInput);
    assert_eq!(document.revision(), revision + 1);
    assert_ne!(document.history_state(), saved);
    assert_eq!(document.instrument_targets()[0].id, target);
    assert_eq!(document.to_csd().unwrap(), csd);
    assert_eq!(document.map_midi_input(60, 127).unwrap(), (430.25, 16.));
    assert_eq!(document.map_midi_input(59, 0).unwrap(), (215.125, 16.));
    let after = document.midi_input().unwrap();
    let edited = document.project().unwrap().save_xml();
    assert_eq!(load(&edited).midi_input().unwrap(), after);
    assert_eq!(
        document.submit(intent).unwrap_err(),
        EditError::StaleRevision
    );

    let undone = document.replay(&change.inverse).unwrap();
    assert_eq!(undone.kind, ChangeKind::MidiInput);
    assert_eq!(document.midi_input().unwrap(), before);
    assert_eq!(document.history_state(), saved);
    assert_eq!(document.project().unwrap().save_xml(), xml);
    assert_eq!(document.instrument_targets()[0].id, target);
    let invalid = MidiInputEdit {
        key_mapping: Some(MidiKeyMapping::Midi),
        scale: edit.scale.map(|scale| MidiInputScale {
            ratios: vec![],
            ..scale
        }),
        ..Default::default()
    };
    let invalid = ProjectOperation::MidiInput(document.midi_input_patch(invalid));
    assert_eq!(
        document.submit(invalid).unwrap_err(),
        EditError::InvalidMidiInputScale
    );
    let noop = ProjectOperation::MidiInput(document.midi_input_patch(MidiInputEdit {
        key_mapping: Some(before.key_mapping),
        ..Default::default()
    }));
    assert!(document.submit(noop).unwrap().is_none());
    assert_eq!(document.revision(), revision + 2);
    assert_eq!(document.history_state(), saved);
    assert_eq!(document.midi_input().unwrap(), before);
    assert_eq!(
        document.replay(&undone.inverse).unwrap().kind,
        ChangeKind::MidiInput
    );
    assert_eq!(document.midi_input().unwrap(), after);
    assert_eq!(document.project().unwrap().save_xml(), edited);
    assert_eq!(document.revision(), revision + 3);
}

#[test]
fn refuses_non_numeric_legacy_constant_and_targets_needing_extra_fields() {
    let mut document = load(FIXTURE);
    assert_eq!(document.midi_input_target(), Ok(1));
    let extra = load(&FIXTURE.replace("aEnv * p5, p4", "aEnv * p6, p4"));
    assert!(
        extra
            .midi_input_target()
            .unwrap_err()
            .message
            .contains("additional p-fields")
    );
    let edit = document.midi_input_patch(MidiInputEdit {
        velocity_mapping: Some(MidiVelocityMapping::Constant),
        amp_constant: Some("ampdb(-12)".into()),
        ..Default::default()
    });
    document.submit(ProjectOperation::MidiInput(edit)).unwrap();
    assert_eq!(
        document.map_midi_input(60, 127),
        Err(EditError::InvalidMidiInputAmplitude)
    );
    assert_eq!(
        load(&document.project().unwrap().save_xml())
            .midi_input()
            .unwrap()
            .amp_constant,
        "ampdb(-12)"
    );
}
