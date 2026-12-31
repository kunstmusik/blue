use super::{CUSTOM, append_to_nested_layer, load, xml};
use blue_data::project::{PianoAuditionField::*, PianoAuditionPitch};

fn pitch(note_index: Option<usize>) -> PianoAuditionPitch {
    PianoAuditionPitch {
        octave: 8,
        scale_degree: 0,
        note_index,
    }
}

#[test]
fn held_batch_expands_default_and_overridden_tuning_and_fields_without_editing() {
    let object = CUSTOM.replace("i2 &lt;", "i1.25 &lt;").replace(
        "&lt;AMP&gt;</noteTemplate>\n    <field",
        "&lt;AMP&gt; &quot;a; b // c&quot;</noteTemplate>\n    <field",
    );
    let project = load(&append_to_nested_layer(&object));
    let original = xml(&project);
    let before = project.history_state();
    let target = &project.piano_roll_targets()[0].id;
    let notes = project
        .prepare_piano_audition(target, &[pitch(None), pitch(Some(0))])
        .unwrap();
    assert_eq!(notes[0].instrument, Number(1.));
    assert_eq!(notes[0].pfields, [Number(261.625565), Number(0.5)]);
    assert_eq!(notes[1].instrument, Number(1.25));
    assert_eq!(
        notes[1].pfields,
        [Number(261.625565), Number(0.25), Text("a; b // c".into())]
    );
    assert_eq!(xml(&project), original);
    assert_eq!(project.history_state(), before);
}

#[test]
fn one_stale_note_or_unavailable_target_rejects_the_whole_held_batch() {
    let project = load(&append_to_nested_layer(CUSTOM));
    let target = &project.piano_roll_targets()[0].id;
    let error = project
        .prepare_piano_audition(target, &[pitch(None), pitch(Some(9))])
        .unwrap_err();
    assert!(error.to_string().contains("note changed"));
    let error = project
        .prepare_piano_audition(target, &[pitch(None), pitch(Some(0))])
        .unwrap_err();
    assert!(error.to_string().contains("instrument is unavailable"));
    assert!(
        project
            .prepare_piano_audition("stale-placement", &[pitch(None)])
            .is_err()
    );
}
#[test]
fn oversized_second_note_rejects_an_otherwise_valid_chord() {
    for (field, limit) in [
        (format!("&quot;{}&quot;", "a".repeat(1025)), "1024 bytes"),
        (" 1".repeat(65), "64 p-fields"),
    ] {
        let object = CUSTOM.replace("i2 &lt;", "i1 &lt;").replace(
            "&lt;AMP&gt;</noteTemplate>\n    <field",
            &format!("&lt;AMP&gt; {field}</noteTemplate>\n    <field"),
        );
        let project = load(&append_to_nested_layer(&object));
        let target = &project.piano_roll_targets()[0].id;
        assert!(
            project
                .prepare_piano_audition(target, &[pitch(None)])
                .is_ok()
        );
        let error = project
            .prepare_piano_audition(target, &[pitch(None), pitch(Some(0))])
            .unwrap_err();
        assert!(error.to_string().contains(limit), "{error}");
    }
}
