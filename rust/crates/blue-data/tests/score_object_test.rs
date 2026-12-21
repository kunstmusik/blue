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
fn java_test_dispatches_only_the_selected_object_and_its_flagged_initializer() {
    use blue_data::project::{HostReply, HostRequest};

    for (kind, field, language, on_load, expected) in [
        (
            "PythonObject",
            "pythonCode",
            "python",
            true,
            &["onLoad", "score"][..],
        ),
        (
            "ClojureObject",
            "clojureCode",
            "clojure",
            false,
            &["score"][..],
        ),
    ] {
        let source = SINE
            .replace(
                "GenericScore\"",
                &format!("{kind}\" onLoadProcessable=\"{on_load}\""),
            )
            .replace(
                "<score>i1 0 2 440 0.2</score>",
                &format!("<{field}>selected</{field}>"),
            )
            .replace(
                "</soundLayer>",
                r#"<soundObject type="blue.soundObject.PythonObject" onLoadProcessable="true">
                    <name>Another script</name><pythonCode>unrelated</pythonCode>
                    </soundObject></soundLayer>"#,
            );
        let doc = load(&source);
        let before = doc.project().unwrap().save_xml();
        let id = doc.keyed_score_timeline()[0].layers[0].objects[0]
            .key
            .to_opaque_id();
        assert!(doc.test_score_object(&id).is_err());
        let mut phases = Vec::new();
        let result = doc.test_score_object_with_host(&id, &mut |request| {
            let HostRequest::Script {
                language: requested,
                phase,
                code,
                duration,
                command,
            } = request
            else {
                panic!("unexpected request: {request:?}");
            };
            assert_eq!(requested, language);
            assert_eq!(code, "selected");
            assert_eq!(duration, 2.);
            assert!(command.is_none());
            phases.push(phase);
            Ok(HostReply::Text {
                text: "i1 0 2 450".into(),
            })
        });
        assert_eq!(result.unwrap(), "i1\t0.0\t2\t450");
        assert_eq!(phases, expected);
        assert_eq!(doc.project().unwrap().save_xml(), before);
        assert_eq!(doc.revision(), 0);
        assert!(
            load(&source)
                .test_score_object_with_host(&id, &mut |_| panic!("stale target"))
                .is_err()
        );
    }
}

#[test]
fn java_test_refuses_other_runtime_families_before_dispatch() {
    let source = SINE
        .replace(
            "GenericScore\"",
            "JavaScriptObject\" onLoadProcessable=\"true\"",
        )
        .replace(
            "<score>i1 0 2 440 0.2</score>",
            "<javaScriptCode>unavailable</javaScriptCode>",
        );
    let doc = load(&source);
    let id = doc.keyed_score_timeline()[0].layers[0].objects[0]
        .key
        .to_opaque_id();
    assert!(
        doc.test_score_object_with_host(&id, &mut |_| panic!("unexpected host callback"))
            .unwrap_err()
            .message
            .contains("requires an external score runtime")
    );
}

#[test]
fn javascript_test_keeps_its_callbacks_on_the_selected_placement() {
    use blue_data::project::{HostReply, HostRequest};

    let source = SINE
        .replace(
            "GenericScore\"",
            "JavaScriptObject\" onLoadProcessable=\"true\"",
        )
        .replace(
            "<score>i1 0 2 440 0.2</score>",
            "<javaScriptCode>selected</javaScriptCode>",
        )
        .replace(
            "</soundLayer>",
            r#"<soundObject type="blue.soundObject.PythonObject" onLoadProcessable="true">
                <name>Another script</name><pythonCode>unrelated</pythonCode>
                </soundObject></soundLayer>"#,
        );
    let doc = load(&source);
    let before = doc.project().unwrap().save_xml();
    let timeline = doc.keyed_score_timeline();
    let items = &timeline[0].layers[0].objects;
    let id = items[0].key.to_opaque_id();
    assert!(doc.test_score_object(&id).is_err());
    let mut phases = Vec::new();
    let result = doc.test_javascript_score_object_with_host(&id, &mut |request| {
        let HostRequest::Script {
            language,
            phase,
            code,
            duration,
            command,
        } = request
        else {
            panic!("unexpected request: {request:?}");
        };
        assert_eq!(language, "javascript");
        assert_eq!(code, "selected");
        assert_eq!(duration, 2.);
        assert!(command.is_none());
        phases.push(phase);
        Ok(HostReply::Text {
            text: "i1 0 2 660".into(),
        })
    });
    assert_eq!(result.unwrap(), "i1\t0.0\t2\t660");
    assert_eq!(phases, ["onLoad", "score"]);
    assert_eq!(doc.project().unwrap().save_xml(), before);
    assert_eq!(doc.revision(), 0);

    let other = items[1].key.to_opaque_id();
    assert!(
        doc.test_javascript_score_object_with_host(&other, &mut |_| panic!(
            "Java runtime dispatched"
        ))
        .is_err()
    );

    let processor = source.replace(
        "</javaScriptCode>",
        r#"</javaScriptCode><noteProcessorChain>
            <noteProcessor type="blue.noteProcessor.PythonProcessor"><code>unused</code></noteProcessor>
            </noteProcessorChain>"#,
    );
    let doc = load(&processor);
    let placement = doc.keyed_score_timeline()[0].layers[0].objects[0]
        .key
        .to_opaque_id();
    let error = doc
        .test_javascript_score_object_with_host(&placement, &mut |_| {
            panic!("processor dependency was not checked before initialization")
        })
        .unwrap_err();
    assert!(
        error
            .message
            .contains("PythonProcessor requires a Python host")
    );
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
