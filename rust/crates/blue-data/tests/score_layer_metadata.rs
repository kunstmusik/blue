use blue_data::project::{ProjectDocument, ScoreLayerInspectionError};

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "score-layer.blue", "inspection");
    assert!(report.ok, "{report:?}");
    document
}

#[test]
fn selects_one_nested_layer_without_recursing_into_sibling_placements() {
    let document = load(include_str!("../../../fixtures/targets.blue"));
    let root = document.score_layer_entries(&[0], 0, 2).unwrap();
    assert_eq!(root[1].name, "Nested");
    assert_eq!(root[1].start_beat, 2.);
    let children = document.score_layer_entries(&[0, 0, 1], 0, 1).unwrap();
    assert_eq!(children.len(), 1);
    assert_eq!(children[0].name, "Sine Phrase");
    assert_eq!(children[0].object_index, 0);
    assert_eq!(
        (children[0].start_beat, children[0].duration_beats),
        (0., 2.)
    );
    for path in [&[0, 0, 0][..], &[0, 99, 0], &[], &[0, 0]] {
        assert_eq!(
            document.score_layer_entries(path, 0, 1),
            Err(ScoreLayerInspectionError::MissingLayer)
        );
    }
    assert_eq!(
        document.score_layer_entries(&[0], 0, 1),
        Err(ScoreLayerInspectionError::TooManyObjects)
    );
}

#[test]
fn track_indices_match_authored_interleaving_and_clip_timing_uses_score_tempo() {
    let document = load(include_str!(
        "../../../fixtures/mixer-track-audio-interleaved.blue"
    ));
    let mut entries = document.score_layer_entries(&[0], 0, 4).unwrap();
    entries.sort_unstable_by_key(|entry| entry.object_index);
    let names_and_indices = entries
        .iter()
        .map(|entry| (entry.name, entry.object_index))
        .collect::<Vec<_>>();
    assert_eq!(
        names_and_indices,
        [
            ("Mono clip", 0),
            ("First", 1),
            ("Second Mono clip", 2),
            ("Second", 3)
        ]
    );
    assert_eq!(entries[0].kind, "blue.soundObject.AudioClip");
    assert_eq!((entries[0].start_beat, entries[0].duration_beats), (2., 1.));
    assert_eq!(
        document.score_layer_entries(&[0, 0, 0], 0, 4),
        Err(ScoreLayerInspectionError::MissingLayer)
    );
}
