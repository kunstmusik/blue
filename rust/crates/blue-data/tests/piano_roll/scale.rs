use super::{EXAMPLE, csd, load, move_note, operation, set_properties, xml};
use blue_data::project::{ChangeKind, EditError, PianoRollEdit, PianoRollPatch, ProjectDocument};
use serde_json::json;

fn import_scale(text: impl Into<String>) -> PianoRollEdit {
    PianoRollEdit::ImportScale { text: text.into() }
}

#[test]
fn imports_and_resets_tuning_with_exact_xml_history_and_authored_note_keys() {
    let mut doc = load(EXAMPLE);
    let targets = doc.piano_roll_targets();
    let target = &targets[0].id;
    let before = doc.piano_roll(target).unwrap();
    let keys = doc.piano_note_keys(target).unwrap();
    let saved = doc.history_state();
    let before_xml = xml(&doc);
    let before_csd = csd(&doc);

    let scala = "\u{feff}   ! comment\r\n  Descending & <Wide> \r3\r-1200. under unison\r3/2 fifth\r3 period\rignored";
    let import = import_scale(scala);
    assert_eq!(import.label(), "Import Piano Roll Scale");
    let imported = doc
        .submit(operation(&doc, target, import))
        .unwrap()
        .unwrap();
    assert_eq!(imported.kind, ChangeKind::PianoRoll);
    let after_import = doc.history_state();
    assert_ne!(after_import, saved);
    let expected = blue_data::project::PianoRollProjection {
        degrees: 3,
        scale_name: "  Descending & <Wide> ".into(),
        base_frequency: 261.625565,
        ..before.clone()
    };
    assert_eq!(doc.piano_roll(target).unwrap(), expected);
    assert!(expected.notes.iter().any(|note| note.scale_degree == 5));
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);

    let imported_xml = xml(&doc);
    let scale_start = before_xml.find("<scale>").unwrap();
    let scale_end = before_xml.find("</scale>").unwrap() + "</scale>".len();
    let tuning = concat!(
        "<scale>\n",
        "            <scaleName>  Descending &amp; &lt;Wide&gt; </scaleName>\n",
        "            <baseFrequency>261.625565</baseFrequency>\n",
        "            <octave>3</octave>\n",
        "            <ratios>\n",
        "              <ratio>1</ratio>\n",
        "              <ratio>0.5</ratio>\n",
        "              <ratio>1.5</ratio>\n",
        "            </ratios>\n",
        "          </scale>"
    );
    let mut expected_xml = before_xml.clone();
    expected_xml.replace_range(scale_start..scale_end, tuning);
    assert_eq!(imported_xml, expected_xml);

    let imported_csd = csd(&doc);
    assert_ne!(imported_csd, before_csd);
    // Authored octave 8, degree 5 wraps onto octave 9, degree 2.
    assert!(
        imported_csd
            .iter()
            .all(|csd| csd.contains("\t1177.3150425\t1177.3150425\t"))
    );
    let reopened = load(&imported_xml);
    let reopened_target = reopened.piano_roll_targets().remove(0).id;
    assert_eq!(
        reopened.piano_roll(&reopened_target).unwrap().notes,
        before.notes
    );
    assert_eq!(xml(&reopened), imported_xml);
    assert_eq!(csd(&reopened), imported_csd);

    let reset = PianoRollEdit::ResetScale {};
    assert_eq!(reset.label(), "Reset Piano Roll Scale");
    let reset_change = doc
        .submit(operation(&doc, target, reset.clone()))
        .unwrap()
        .unwrap();
    assert_eq!(reset_change.kind, ChangeKind::PianoRoll);
    assert_eq!(
        doc.piano_roll(target).unwrap(),
        blue_data::project::PianoRollProjection {
            degrees: 12,
            scale_name: "12TET".into(),
            ..expected
        }
    );
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    let reset_xml = xml(&doc);
    let reset_csd = csd(&doc);
    assert_ne!(reset_csd, imported_csd);
    assert_eq!(xml(&load(&reset_xml)), reset_xml);
    let reset_revision = doc.revision();
    assert!(
        doc.submit(operation(&doc, target, reset))
            .unwrap()
            .is_none()
    );
    assert_eq!(doc.revision(), reset_revision);

    let redo_reset = doc.replay(&reset_change.inverse).unwrap();
    assert_eq!(doc.history_state(), after_import);
    assert_eq!(xml(&doc), imported_xml);
    assert_eq!(csd(&doc), imported_csd);
    let redo_import = doc.replay(&imported.inverse).unwrap();
    assert_eq!(doc.history_state(), saved);
    assert_eq!(doc.piano_roll(target).unwrap(), before);
    assert_eq!(xml(&doc), before_xml);
    assert_eq!(csd(&doc), before_csd);
    doc.replay(&redo_import.inverse).unwrap();
    doc.replay(&redo_reset.inverse).unwrap();
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    assert_eq!(xml(&doc), reset_xml);
    assert_eq!(csd(&doc), reset_csd);
}

#[test]
fn rejects_invalid_scala_and_preserves_redo_after_equivalent_import() {
    let mut doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    doc.submit(operation(&doc, target, import_scale("One degree\n1\n2")))
        .unwrap()
        .unwrap();
    let stale = operation(&doc, target, import_scale("Stale\n1\n2"));
    let change = doc
        .submit(operation(&doc, target, PianoRollEdit::ResetScale {}))
        .unwrap()
        .unwrap();
    let redo = doc.replay(&change.inverse).unwrap();
    let initial = xml(&doc);
    let keys = doc.piano_note_keys(target).unwrap();
    let revision = doc.revision();
    let state = doc.history_state();

    assert_eq!(doc.submit(stale).unwrap_err(), EditError::StaleRevision);
    let no_op = import_scale("  ! comment\nOne degree\n0001\n1200.0 octaves");
    assert!(
        doc.submit(operation(&doc, target, no_op))
            .unwrap()
            .is_none()
    );
    for (text, error) in [
        ("Name\n0", EditError::InvalidScalaIntervalCount),
        ("Name\n+1\n2", EditError::InvalidScalaIntervalCount),
        ("Name\n4097\n2", EditError::InvalidScalaIntervalCount),
        ("Name\n2\n700.0", EditError::InvalidScalaIntervalCount),
        ("Name\n1\n1/0", EditError::InvalidScalaRatio),
        ("Name\n1\n+2", EditError::InvalidScalaRatio),
        ("Name\n1\n9007199254740992/2", EditError::InvalidScalaRatio),
        ("Name\n1\n700.0junk", EditError::InvalidScalaCents),
        ("Name\n1\n1.2e3", EditError::InvalidScalaCents),
        ("Name\n1\n-2000000.0", EditError::InvalidScalaInterval),
        ("Name\n1\n2000000.0", EditError::InvalidScalaInterval),
        ("Name\u{0}\n1\n2", EditError::InvalidProjectText),
    ] {
        assert_eq!(
            doc.submit(operation(&doc, target, import_scale(text)))
                .unwrap_err(),
            error,
            "{text:?}"
        );
    }

    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.revision(), revision);
    assert_eq!(xml(&doc), initial);
    assert_eq!(doc.piano_note_keys(target).unwrap(), keys);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.piano_roll(target).unwrap().scale_name, "12TET");
}

#[test]
fn reimporting_node_cents_values_preserves_saved_xml_and_history() {
    let initial = xml(&load(EXAMPLE));
    let scale_start = initial.find("<scale>").unwrap();
    let scale_end = initial.find("</scale>").unwrap() + "</scale>".len();
    // Values emitted by Blue's TypeScript parser in Node v26.13.1.
    let tuning = concat!(
        "<scale>\n",
        "            <scaleName>Fractional steps</scaleName>\n",
        "            <baseFrequency>261.625565</baseFrequency>\n",
        "            <octave>1.8877486253633868</octave>\n",
        "            <ratios>\n",
        "              <ratio>1</ratio>\n",
        "              <ratio>1.341022397753435</ratio>\n",
        "              <ratio>1.4192482405777722</ratio>\n",
        "              <ratio>1.52250325498859</ratio>\n",
        "            </ratios>\n",
        "          </scale>"
    );
    let scale = "Fractional steps\n4\n508.0\n606.15234375\n727.734375\n1100.0";
    let mut native = load(&initial);
    let target = &native.piano_roll_targets()[0].id;
    native
        .submit(operation(&native, target, import_scale(scale)))
        .unwrap()
        .unwrap();

    let mut expected = initial;
    expected.replace_range(scale_start..scale_end, tuning);
    assert_eq!(xml(&native), expected);

    let mut reopened = load(&expected);
    let target = &reopened.piano_roll_targets()[0].id;
    let state = reopened.history_state();
    let revision = reopened.revision();
    assert!(
        reopened
            .submit(operation(&reopened, target, import_scale(scale)))
            .unwrap()
            .is_none()
    );
    assert_eq!(reopened.history_state(), state);
    assert_eq!(reopened.revision(), revision);
    assert_eq!(xml(&reopened), expected);
    assert_eq!(csd(&reopened), csd(&native));
}

#[test]
fn imports_finite_scala_cents_near_the_underflow_and_overflow_cutoffs() {
    let mut doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    let scala = "Finite extremes\n3\n-1289999.9999999998\n-1225800.0000002312\n1228799.9999999998";
    doc.submit(operation(&doc, target, import_scale(scala)))
        .unwrap()
        .unwrap();

    let saved = xml(&doc);
    let (_, tuning) = saved
        .split_once("<scaleName>Finite extremes</scaleName>")
        .unwrap();
    let (tuning, _) = tuning.split_once("</scale>").unwrap();
    assert!(tuning.contains("<ratio>5e-324</ratio>"));
    assert!(tuning.contains("<ratio>3.146729627562412e-308</ratio>"));
    assert!(tuning.contains("<octave>1.7976931348620325e+308</octave>"));
    assert_eq!(xml(&load(&saved)), saved);

    let revision = doc.revision();
    let state = doc.history_state();
    for scala in ["Underflow\n1\n-1290000.0", "Overflow\n1\n1228800.0"] {
        assert_eq!(
            doc.submit(operation(&doc, target, import_scale(scala)))
                .unwrap_err(),
            EditError::InvalidScalaInterval
        );
    }
    assert_eq!(doc.revision(), revision);
    assert_eq!(doc.history_state(), state);
    assert_eq!(xml(&doc), saved);
}

#[test]
fn accepts_scala_size_boundaries_and_keeps_midi_on_its_own_grid() {
    let midi = EXAMPLE.replace(
        "<pchGenerationMethod>0</pchGenerationMethod>",
        "<pchGenerationMethod>2</pchGenerationMethod>",
    );
    let mut doc = load(&midi);
    let target = &doc.piano_roll_targets()[0].id;
    let before = doc.piano_roll(target).unwrap();
    assert!(before.midi);
    let before_csd = csd(&doc);

    let suffix = "\n\n4096\n+.5\n9007199254740991/9007199254740991\n";
    let intervals = "1\n".repeat(4093) + "2";
    let padding = 1024 * 1024 - "!é".len() - suffix.len() - intervals.len();
    let text = format!("!é{}{suffix}{intervals}", " ".repeat(padding));
    assert_eq!(text.len(), 1024 * 1024);
    let oversized = import_scale(format!("{text} "));
    assert_eq!(
        doc.submit(operation(&doc, target, oversized)).unwrap_err(),
        EditError::PianoRollScaleTextLimit
    );

    doc.submit(operation(&doc, target, import_scale(text)))
        .unwrap()
        .unwrap();
    assert_eq!(
        doc.piano_roll(target).unwrap(),
        blue_data::project::PianoRollProjection {
            scale_name: String::new(),
            base_frequency: 261.625565,
            ..before
        }
    );
    let saved = xml(&doc);
    let imported = saved.split_once("<scaleName></scaleName>").unwrap().1;
    let imported = imported.split_once("</ratios>").unwrap().0;
    assert_eq!(imported.matches("<ratio>").count(), 4096);
    let cents_ratio = imported
        .split("<ratio>")
        .nth(2)
        .unwrap()
        .split_once("</ratio>")
        .unwrap()
        .0
        .parse::<f64>()
        .unwrap();
    assert!((cents_ratio - 1.0002888530352394).abs() < 1e-15);
    assert_eq!(xml(&load(&saved)), saved);
    assert_eq!(csd(&doc), before_csd);
}

#[test]
fn generates_noninteger_scala_period_pitches_with_one_rounding_per_power() {
    for (period, sixth_period) in [
        ("4/3", "1469.983970150891"),
        ("1100.0", "11839.821513168752"),
    ] {
        let mut doc = load(EXAMPLE);
        let target = &doc.piano_roll_targets()[0].id;
        doc.submit(operation(
            &doc,
            target,
            import_scale(format!("One degree\n1\n{period}")),
        ))
        .unwrap()
        .unwrap();
        doc.submit(operation(&doc, target, move_note(0, 1., 14, 0)))
            .unwrap()
            .unwrap();

        let expected = format!("i1\t5.75\t3\t{sixth_period}\t{sixth_period}\t80\t0\t1");
        let generated = csd(&doc);
        assert!(
            generated
                .iter()
                .all(|profile| profile.lines().any(|line| line == expected))
        );
        assert_eq!(csd(&load(&xml(&doc))), generated);
    }
}

#[test]
fn negative_scala_period_preserves_finite_reciprocal_after_positive_power_overflow() {
    let mut doc = load(EXAMPLE);
    let target = &doc.piano_roll_targets()[0].id;
    doc.submit(operation(&doc, target, import_scale("One degree\n1\n4/3")))
        .unwrap()
        .unwrap();
    // The period raised to +2500 overflows, but the period raised to -2500
    // is still a positive subnormal.
    let roll = doc.piano_roll(target).unwrap();
    doc.submit(operation(
        &doc,
        target,
        set_properties("1", &roll.template, roll.base_frequency, 0, -2500),
    ))
    .unwrap()
    .unwrap();
    let expected = "i1\t5.0\t3\t1.17716857114127e-310\t1.17716857114127e-310\t80\t0\t1";
    assert!(
        csd(&doc)
            .iter()
            .all(|profile| profile.lines().any(|line| line == expected))
    );
}

#[test]
fn scale_patch_accepts_only_named_import_text_and_empty_reset() {
    let doc = load(EXAMPLE);
    let target = doc.piano_roll_targets().remove(0).id;
    for (op, wire) in [
        (
            import_scale("Name\n1\n2"),
            json!({"type":"importScale", "text":"Name\n1\n2"}),
        ),
        (PianoRollEdit::ResetScale {}, json!({"type":"resetScale"})),
    ] {
        let patch = doc.piano_roll_patch(target.clone(), op);
        let value = serde_json::to_value(&patch).unwrap();
        assert_eq!(value["op"], wire);
        assert_eq!(
            serde_json::from_value::<PianoRollPatch>(value).unwrap(),
            patch
        );
    }
    let envelope =
        serde_json::to_value(doc.piano_roll_patch(target, PianoRollEdit::ResetScale {})).unwrap();
    for op in [
        json!({"type":"importScale"}),
        json!({"type":"importScale", "text":12}),
        json!({"type":"importScale", "text":"Name\n1\n2", "path":"/scale.scl"}),
        json!(["importScale", "Name\n1\n2"]),
        json!({"type":"resetScale", "text":""}),
        json!({"type":"restoreScale"}),
    ] {
        let mut rejected = envelope.clone();
        rejected["op"] = op;
        assert!(serde_json::from_value::<PianoRollPatch>(rejected).is_err());
    }
}

#[test]
fn historical_scale_placeholder_preserves_tuning_and_normalizes_once() {
    let original = load(EXAMPLE);
    let canonical = xml(&original);
    let historical = canonical.replacen("<scale>", "<scale> \t\n</scale><scale>", 1);
    let mut document = ProjectDocument::default();
    let report = document.load_xml(&historical, "legacy.blue", "legacy");
    assert!(report.ok, "{report:?}");
    let warning = report
        .diagnostics
        .iter()
        .find(|d| d.issue.code == "SL-H10")
        .unwrap();
    assert_eq!(warning.issue.severity, "warning");
    assert!(warning.issue.path.ends_with("/scale[1]"));
    assert_eq!(xml(&document), canonical);
    assert_eq!(csd(&document), csd(&original));

    let reopened = document.load_xml(&canonical, "saved.blue", "reopened");
    assert!(reopened.ok, "{reopened:?}");
    assert!(
        reopened
            .diagnostics
            .iter()
            .all(|d| d.issue.code != "SL-H10")
    );
    assert_eq!(xml(&document), canonical);
}

#[test]
fn historical_scale_warning_and_error_keep_original_paths_and_document() {
    let mut document = load(EXAMPLE);
    let before = xml(&document);
    let state = document.history_state();
    let revision = document.revision();
    let targets = document.piano_roll_targets();
    let input = before.replacen("<scale>", "<scale/><scale>", 1).replacen(
        "<baseFrequency>",
        "<baseFrequency>-",
        1,
    );
    let report = document.load_xml(&input, "broken.blue", "rejected");
    assert!(!report.ok);
    let [.., warning, error] = report.diagnostics.as_slice() else {
        panic!("missing migration diagnostics: {report:?}");
    };
    assert_eq!(warning.issue.code, "SL-H10");
    assert!(warning.issue.path.ends_with("/scale[1]"));
    assert_eq!(error.issue.code, "value");
    assert!(error.issue.path.ends_with("/scale[2]/baseFrequency[1]"));
    assert_eq!(xml(&document), before);
    assert_eq!(document.history_state(), state);
    assert_eq!(document.revision(), revision);
    assert_eq!(document.piano_roll_targets(), targets);
}
