use blue_data::project::{InstrumentEdit, ProjectDocument, ProjectEdit, ProjectOperation};
const TRACK: &str = include_str!("../../../fixtures/scheduled-track-piano.blue");
fn load(xml: &str, id: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let loaded = doc.load_xml(xml, "track.blue", id);
    assert!(loaded.ok, "{loaded:?}");
    doc
}
#[test]
fn track_apply_maps_each_note_to_the_track_instrument() {
    let doc = load(TRACK, "project");
    assert!(doc.midi_input_target().is_err());
    assert!(doc.prepare_scheduled_score().is_err());
    let plan = doc.prepare_live_orchestra().unwrap();
    assert_eq!(plan.target(), 1);
    assert!(!plan.score().events.is_empty());
    assert!(plan.score().events.iter().all(|e| e.pfields[0] == 1.));
}

fn set_body(doc: &mut ProjectDocument, target: &str, text: String) {
    let patch = doc.patch(
        None,
        ProjectEdit {
            instrument: Some(InstrumentEdit {
                target: target.to_owned(),
                text,
                ..Default::default()
            }),
            ..Default::default()
        },
    );
    doc.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
}

#[test]
fn failed_body_can_be_corrected_without_changing_owner_or_score() {
    let mut doc = load(TRACK, "project");
    let initial = doc.prepare_live_orchestra_with(true).unwrap();
    let id = doc.score_layer_targets()[0].id.clone();
    assert_eq!(initial.track_owner(), Some((id.as_str(), 0)));
    assert_eq!(initial.owner().to_opaque_id(), id);
    let body = initial.authored_body();
    assert_eq!(
        Some(body),
        doc.track_instrument_target(&id).unwrap().text.as_deref()
    );
    set_body(&mut doc, &id, "not_an_opcode 1".into());
    assert!(doc.prepare_live_orchestra_with(true).is_err());
    let corrected = body.replace(", p4", ", p4 * 2");
    set_body(&mut doc, &id, corrected.clone());
    let candidate = doc.prepare_live_orchestra_with(true).unwrap();
    assert_eq!(candidate.authored_body(), corrected);
    assert_ne!(candidate.source(), initial.source());
    initial
        .check_replacement(&candidate, initial.score())
        .unwrap();
    let again = doc.prepare_live_orchestra_with(true).unwrap();
    initial.check_replacement(&again, initial.score()).unwrap();
    assert!(initial.note_move_score(&doc).is_err());
    let foreign = load(TRACK, "other")
        .prepare_live_orchestra_with(true)
        .unwrap();
    assert!(
        initial
            .check_replacement(&foreign, initial.score())
            .is_err()
    );
}

#[test]
fn same_name_same_body_replacement_cannot_reuse_pass_authority() {
    use blue_data::project::LayerEdit;
    let mut doc = load(TRACK, "project");
    let initial = doc.prepare_live_orchestra().unwrap();
    let (id, mark) = initial.track_owner().unwrap();
    let clear = doc.layer_patch(id.into(), LayerEdit::ClearInstrument);
    let removed = doc.submit(ProjectOperation::Layer(clear)).unwrap().unwrap();
    assert!(doc.prepare_live_orchestra().is_err());
    let xml = TRACK[TRACK.find("<instrument ").unwrap()
        ..TRACK.find("</instrument>").unwrap() + "</instrument>".len()]
        .into();
    let replace = doc.layer_patch(id.into(), LayerEdit::SetInstrument { xml });
    let added = doc
        .submit(ProjectOperation::Layer(replace))
        .unwrap()
        .unwrap();
    let newer = doc.prepare_live_orchestra().unwrap();
    assert_ne!(newer.track_owner().unwrap().1, mark);
    assert_eq!(newer.source(), initial.source());
    assert!(initial.check_replacement(&newer, initial.score()).is_err());
    doc.replay(&added.inverse).unwrap();
    doc.replay(&removed.inverse).unwrap();
    let restored = doc.prepare_live_orchestra().unwrap();
    assert_eq!(initial.owner(), restored.owner());
    initial
        .check_replacement(&restored, initial.score())
        .unwrap();
}

#[test]
fn track_admission_rejects_extra_layers_and_dependencies() {
    for xml in [
 TRACK.replace("</tracks>",r#"<track name="Sine" uniqueId="extra"/></tracks>"#),
 TRACK.replace("</instrument>","<globalOrc>giNew init 1</globalOrc></instrument>"),
 TRACK.replace("blue.orchestra.GenericInstrument","blue.orchestra.BlueSynthBuilder"),
 TRACK.replace("<arrangement/>",r#"<arrangement><instrumentAssignment arrangementId="1" isEnabled="true"><instrument type="blue.orchestra.GenericInstrument"><name>Other</name></instrument></instrumentAssignment></arrangement>"#),
 ]{
 assert!(load(&xml,"project").prepare_live_orchestra().is_err());
 }
}

#[test]
fn track_apply_respects_the_placement_window_before_collecting_late_attacks() {
    // With NONE, attacks at beats 9 and 16 survive a short subjective duration
    // only when ordinary generation visits the placement at all.
    let short = TRACK.replace(
        "<csoundBeats>32</csoundBeats>",
        "<csoundBeats>8</csoundBeats>",
    );
    for (position, start, end, admitted) in [
        (0, 9, 18, false),
        (0, 8, 18, false),
        (0, 9, -1, false),
        (0, 7, 18, true),
        (4, 12, 18, false),
        (4, 11, 18, true),
        (4, 0, 4, false),
    ] {
        let xml = short.replace("<csoundBeats>0</csoundBeats>", &format!("<csoundBeats>{position}</csoundBeats>"))
            .replace("</blueData>", &format!("<renderStartTime>{start}</renderStartTime><renderEndTime>{end}</renderEndTime></blueData>"));
        let doc = load(&xml, "window");
        let ordinary = doc.to_csd().unwrap();
        assert_eq!(
            ordinary.lines().any(|line| line.starts_with("i1\t")),
            admitted,
            "ordinary at {position} over {start}..{end}"
        );
        assert_eq!(
            doc.prepare_live_orchestra().is_ok(),
            admitted,
            "scheduled at {position} over {start}..{end}"
        );
    }
}
