use blue_data::project::ProjectDocument;

const SINE: &str = include_str!("../../../fixtures/sine.blue");
const PIANO: &str = include_str!("../../../../examples/soundObjects/pianoRoll.blue");
const PATTERN: &str = include_str!("../../../../examples/soundObjects/patternObject.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let loaded = document.load_xml(xml, "score-test.blue", "score-test");
    assert!(loaded.ok, "{:?}", loaded.diagnostics);
    document
}

#[test]
fn generic_test_uses_local_timing_even_when_the_enclosing_layer_is_muted() {
    let xml = SINE
        .replace(
            "<soundLayer name=\"Layer 1\">",
            "<soundLayer name=\"Layer 1\" muted=\"true\">",
        )
        .replace(
            "<score>i1 0 2 440 0.2</score>",
            "<score>i1 0 -1 440 0.20\ni1.01 + 3 220</score>",
        );
    assert_ne!(xml, SINE);
    let document = load(&xml);
    let target = &document.score_targets()[0].id;
    let before = document.project().unwrap().save_xml();
    assert_eq!(
        document.test_score_object(target).unwrap(),
        "i1\t0.0\t-0.5\t440\t0.20\ni1.01\t0.5\t1.5\t220\t0.20"
    );
    assert_eq!(document.project().unwrap().save_xml(), before);
    assert_eq!(document.revision(), 0);
    assert!(load(&xml).test_score_object(target).is_err());
}

#[test]
fn pattern_and_piano_tests_generate_their_placed_notes() {
    let pattern = load(PATTERN);
    let id = &pattern.pattern_grid_targets()[0].id;
    let text = pattern.test_score_object(id).unwrap();
    assert!(text.lines().any(|line| line == "i1\t29.0\t0.25\t90"));
    assert!(!text.ends_with('\n'));

    let piano = load(PIANO);
    let id = &piano.piano_roll_targets()[0].id;
    let text = piano.test_score_object(id).unwrap();
    assert!(!text.is_empty());
    assert!(text.lines().all(|line| {
        let fields: Vec<_> = line.split('\t').collect();
        fields[0].starts_with('i')
            && fields[1].parse::<f64>().is_ok()
            && fields[2].parse::<f64>().is_ok()
    }));
}

#[test]
fn empty_output_and_invalid_score_are_different_results() {
    for (source, success) in [("; no score", true), ("i1 0 1 440\ni1 0", false)] {
        let xml = SINE.replace(
            "<score>i1 0 2 440 0.2</score>",
            &format!("<score>{source}</score>"),
        );
        assert_ne!(xml, SINE);
        let document = load(&xml);
        let target = &document.score_targets()[0].id;
        let result = document.test_score_object(target);
        if success {
            assert_eq!(result.unwrap(), "");
        } else {
            assert!(result.is_err());
        }
    }
}
