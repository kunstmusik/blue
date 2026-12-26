use blue_data::project::{ProjectDocument, ProjectEdit};

const SINE: &str = include_str!("../../../fixtures/sine.blue");

fn opened() -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(SINE, "sine.blue", "master");
    assert!(report.ok && report.diagnostics.is_empty(), "{report:?}");
    doc
}

fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().save_xml()
}

#[test]
fn independent_edits_round_trip_and_reverse_without_changing_ids() {
    let first = opened();
    let initial = save(&first);
    let mut doc = first.clone();
    let edit = ProjectEdit {
        instrument: None,
        title: Some("Rust & Blue".into()),
        score_text: Some("\ti1 0 2 660 0.25 ; <note>\r\n  ".into()),
    };
    let undo = doc.edit(edit.clone()).unwrap();
    let edited = save(&doc);
    assert!(edited.contains("<title>Rust &amp; Blue</title>"));
    assert!(edited.contains("\ti1 0 2 660 0.25 ; &lt;note&gt;&#13;\n  "));
    assert_eq!(save(&first), initial);

    let redo = doc.edit(undo).unwrap();
    assert_eq!(save(&doc), initial);
    assert_eq!(redo, edit);
    doc.edit(redo).unwrap();
    assert_eq!(save(&doc), edited);

    assert!(doc.load_xml(&edited, "edited.blue", "next").ok);
    assert_eq!(save(&doc), edited);
    let view = doc.project().unwrap().view();
    let original = first.project().unwrap().view();
    assert_eq!(view.parameter_ids, original.parameter_ids);
    assert_eq!(view.arrangement_id, Some("1"));
    assert_eq!(view.instrument_text, original.instrument_text);
    assert_eq!(view.score_text, edit.score_text.unwrap());
}

#[test]
fn only_missing_identities_are_allocated() {
    let mut doc = opened();
    let full = save(&doc);
    let partial = full.replace(" uniqueId=\"master-1\"", "");
    assert_ne!(partial, full);
    assert!(doc.load_xml(&partial, "partial.blue", "other").ok);
    assert_eq!(save(&doc), full.replace("master-1", "other-1"));
    // A prefix collision can be resolved because only the second slot lacks
    // an ID. Two authored occurrences below must still fail atomically.
    let occupied = partial.replace("master-0", "other-1");
    assert!(doc.load_xml(&occupied, "reserved.blue", "other").ok);
    let last = save(&doc);
    assert_eq!(
        last,
        full.replace("master-1", "other-1-0")
            .replace("master-0", "other-1")
    );
    assert!(doc.load_xml(&last, "reopened.blue", "new").ok);
    assert_eq!(save(&doc), last);
    let duplicate = full.replace("master-0", "master-1");
    let report = doc.load_xml(&duplicate, "conflict.blue", "other");
    assert!(!report.ok);
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(save(&doc), last);
    assert!(!doc.load_xml(SINE, "empty-prefix.blue", "").ok);
    assert_eq!(save(&doc), last);
}

#[test]
fn failed_reads_and_edits_are_atomic() {
    let mut doc = ProjectDocument::default();
    let syntax = doc.load_xml("<broken>", "broken.blue", "new");
    assert!(!syntax.ok);
    assert!(syntax.diagnostics[0].issue.line.is_some());
    assert!(doc.project().is_none());
    assert!(doc.edit(ProjectEdit::default()).is_err());

    assert!(doc.load_xml(SINE, "sine.blue", "master").ok);
    let initial = save(&doc);
    for bad in [
        format!("<!DOCTYPE blueData [<!ENTITY note 'i1'>]>{SINE}"),
        SINE.replace("<title>", "<title xmlns=\"urn:unexpected\">"),
        SINE.replace("<title>", "<title unknown=\"x\">"),
        SINE.replace("<author>", "<author>first</author><author>"),
        SINE.replace("i1 0 2 440 0.2", "&#x00;"),
        SINE.replace("GenericScore", "JavaScriptObject"),
        SINE.replace("<csoundBeats>2", "<csoundBeats>NaN"),
        initial.replace("<pluginData/>", "<pluginData><other/></pluginData>"),
    ] {
        let report = doc.load_xml(&bad, "rejected.blue", "next");
        assert!(!report.ok);
        let last = report.diagnostics.last().unwrap();
        assert_eq!(last.source.label, "rejected.blue");
        assert_eq!(last.issue.severity, "error");
        assert!(!last.issue.recovery.is_empty());
        assert_eq!(save(&doc), initial);
    }
    let invalid = ProjectEdit {
        instrument: None,
        title: Some("would change".into()),
        score_text: Some("nul\0".into()),
    };
    assert!(doc.edit(invalid).is_err());
    assert_eq!(save(&doc), initial);
}

#[test]
fn timing_migration_keeps_original_paths_then_saves_without_warnings() {
    let old = SINE.replacen(
        "<score>",
        "<timeContext><sampleRate>44100</sampleRate><ppq>960</ppq></timeContext><score>",
        1,
    );
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&old, "old.blue", "old");
    assert!(report.ok, "{report:?}");
    let warnings: Vec<_> = report
        .diagnostics
        .iter()
        .map(|d| {
            (
                d.issue.code.as_str(),
                d.issue.path.as_str(),
                d.issue.severity,
            )
        })
        .collect();
    assert_eq!(
        warnings,
        [
            (
                "P-CONTEXT-RATE",
                "/blueData/timeContext[1]/sampleRate[1]",
                "warning"
            ),
            ("P-PPQ", "/blueData/timeContext[1]/ppq[1]", "warning"),
        ]
    );
    let xml = save(&doc);
    assert_eq!(xml.matches("<sampleRate>").count(), 1);
    assert!(!xml.contains("<ppq>"));
    let report = doc.load_xml(&xml, "saved.blue", "next");
    assert!(report.ok && report.diagnostics.is_empty());
    assert_eq!(save(&doc), xml);
    let bad = old.replace("<ppq>960", "<ppq>24");
    let report = doc.load_xml(&bad, "bad.blue", "other");
    assert!(!report.ok);
    assert_eq!(report.diagnostics[0].issue.severity, "warning");
    assert_eq!(report.diagnostics[1].issue.severity, "error");
    assert_eq!(save(&doc), xml);
}
