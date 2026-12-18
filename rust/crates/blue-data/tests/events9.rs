use blue_data::project::ProjectDocument;

fn project(score: &str) -> ProjectDocument {
    let xml = include_str!("../../../../skills/blue-projects/assets/example.blue").replace(
        "<score>i1 0 2 440 0.2</score>",
        &format!("<timeBehavior>2</timeBehavior><score>{score}</score>"),
    );
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "events.blue", "events");
    assert!(report.ok, "{:?}", report.diagnostics);
    doc
}

#[test]
fn explicit_carry_precedes_relative_start_expansion() {
    let doc = project("i1.01 0 -0.5 330 0.20\ni1.02 + . .\ni. . . .");
    let before = doc.project().unwrap().save_xml();
    let csd = doc.to_csd().unwrap();
    assert!(csd.contains("i1.02\t0.5\t-0.5\t330\t0.20"), "{csd}");
    assert!(csd.contains("i1.02\t1.0\t-0.5\t330\n"), "{csd}");
    assert_eq!(doc.to_csd().unwrap(), csd);
    assert_eq!(doc.project().unwrap().save_xml(), before);
}

#[test]
fn expressions_use_numeric_precedence_and_preserve_plain_fields() {
    let doc =
        project("i[2-1] [1 / 2] [-.5 * 2] [(3+1)*2e-1] [-2**2] [2**3**2] [2**-2] 0.10 ; comment");
    let csd = doc.to_csd().unwrap();
    assert!(
        csd.contains("i1\t0.5\t-1\t0.8\t-4\t512\t0.25\t0.10"),
        "{csd}"
    );
}

#[test]
fn signed_turnoff_and_score_macro_are_literal() {
    let doc = project("i1.01 0 1 440 $VELO.\ni-1.01 + 0.01");
    let csd = doc.to_csd().unwrap();
    assert!(csd.contains("i1.01\t0.0\t1\t440\t$VELO."), "{csd}");
    assert!(csd.contains("i-1.01\t1.0\t0.01\n"), "{csd}");
}

#[test]
fn reject_unresolved_nonfinite_or_excessive_fields_atomically() {
    for score in [
        "i. 0 1",
        "i-0 0 1",
        "i--1 0 1",
        "i1 $START. 1",
        "i1 0 1 $X",
        "i1 0 1 $X(1).",
        "i1 0 1 $1.",
        "i1 . 1",
        "i1 + 1",
        "i1 0 .",
        "i1 0 1\ni1 + 1 .",
        "i1 0 1\ni1 + 1 +",
        "i1 0 1 [1/0]",
        "i1 0 1 [1e309]",
        "i1 0 1 [2**1024]",
        "i1 0 1 [(1]",
        "i1 0 1 [1]2",
        "i1 0 1 [1 2]",
        "i1 0 1 [[2]]",
        "i1 0 1 [2 +]",
        "i1 0 1 [x()]",
        "i1 0 1 []",
        &format!("i1 0 1 [{}1]", "-".repeat(100)),
        &format!("i1 0 1 [{}1]", "1+".repeat(2050)),
    ] {
        let doc = project(score);
        let before = doc.project().unwrap().save_xml();
        assert!(doc.to_csd().is_err(), "{score}");
        assert_eq!(doc.project().unwrap().save_xml(), before);
    }
}

#[test]
fn signed_instrument_carry_uses_the_integer_id() {
    let csd = project("i-01.01 0 1 330\ni-1.02 + .\ni1 + .")
        .to_csd()
        .unwrap();
    assert!(csd.contains("i-1.02\t1.0\t1\t330\n"), "{csd}");
    assert!(csd.contains("i1\t2.0\t1\n"), "{csd}");
}

#[test]
fn expansion_charges_fields_before_copying_wide_notes() {
    let score = format!("i1 0 1{}", " 1".repeat(128));
    let xml = include_str!("../../../../skills/blue-projects/assets/example.blue")
        .replace(
            "<csoundBeats>2</csoundBeats>",
            "<csoundBeats>4096</csoundBeats>",
        )
        .replace(
            "<score>i1 0 2 440 0.2</score>",
            &format!("<timeBehavior>3</timeBehavior><score>{score}</score>"),
        );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "events.blue", "test").ok);
    let before = doc.project().unwrap().save_xml();
    assert!(
        doc.to_csd()
            .unwrap_err()
            .message
            .contains("p-field work limit")
    );
    assert_eq!(doc.project().unwrap().save_xml(), before);
    let over = format!("i1 0 1{}", " 1".repeat(32_765));
    assert!(project(&over).to_csd().is_err());
    assert!(project(&"i1 0 1\n".repeat(8193)).to_csd().is_err());
}
