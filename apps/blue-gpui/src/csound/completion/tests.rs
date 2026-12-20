use super::*;
use lsp_types::Position;

fn classic(name: &str, inputs: &str, outputs: &str, source: Source) -> Definition {
    Definition::new(name, "CLASSIC", inputs, outputs, source).unwrap()
}

#[test]
fn exact_overloads_follow_scope_order_without_hiding_other_signatures() {
    let rope = Rope::from("  adj");
    let offset = rope.len();
    let range = token(&rope, offset).unwrap();
    let rows = items(
        &rope,
        offset,
        range,
        vec![
            classic("AdjustLevel", "k", "a", Source::Project),
            classic("AdjustLevel", "a[]", "a", Source::Project),
            Definition::new(
                "AdjustLevel",
                "MODERN",
                "level:k = limit(1, 0, 2)",
                "a",
                Source::Instrument,
            )
            .unwrap(),
            classic("Other", "0", "0", Source::Project),
        ],
    );
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row.label == "AdjustLevel"));
    assert_eq!(rows[0].detail.as_deref(), Some("k → a · Instrument UDO"));
    assert_eq!(rows[1].detail.as_deref(), Some("a[] → a · Project UDO"));
}

#[test]
fn a_midword_completion_replaces_the_token_but_keeps_neighboring_text() {
    let before = "🎵  Adjus";
    let rope = Rope::from("🎵  AdjusOld, 0");
    let offset = before.len();
    let range = token(&rope, offset).unwrap();
    assert_eq!(rope.slice(range.clone()).to_string(), "AdjusOld");
    let rows = items(
        &rope,
        offset,
        range,
        vec![classic("AdjustLevel", "ak", "a", Source::Project)],
    );
    let CompletionTextEdit::Edit(edit) = rows[0].text_edit.as_ref().unwrap() else {
        panic!("expected replacement");
    };
    assert_eq!(edit.range.start, Position::new(0, 3));
    assert_eq!(edit.range.end, Position::new(0, 11));
    assert_eq!(edit.new_text, "AdjustLevel");
    assert!(token(&rope, 1).is_none());
}

#[test]
fn suppresses_completion_in_comments_strings_and_numbers() {
    for text in [
        "; Adjus",
        "// Adjus",
        "/* ignored\nAdjus",
        "prints \"Adjus",
        "prints \"escape \\\" Adjus",
        "prints {{ ignored\nAdjus",
        "1Adjus",
    ] {
        let rope = Rope::from(text);
        assert!(token(&rope, rope.len()).is_none(), "{text}");
    }
    for text in [
        "; ignored\nAdjus",
        "/* ignored */Adjus",
        "prints {{ ignored }}\nAdjus",
    ] {
        let rope = Rope::from(text);
        assert_eq!(
            rope.slice(token(&rope, rope.len()).unwrap()).to_string(),
            "Adjus"
        );
    }
}

#[test]
fn extended_strings_keep_completions_out_until_the_outer_delimiter_closes() {
    for text in [
        "prints R{Adj",
        "prints {{one {{two}} Adj",
        "prints R{one R{two}R Adj",
    ] {
        let rope = Rope::from(text);
        assert!(token(&rope, rope.len()).is_none(), "{text}");
    }
    for text in [
        "prints {{one {{two}} }} Adj",
        "prints R{one R{two}R }R Adj",
        "prints identifier_R{Adj",
        "prints R{one}RR{Adj",
    ] {
        let rope = Rope::from(text);
        assert_eq!(
            rope.slice(token(&rope, rope.len()).unwrap()).to_string(),
            "Adj"
        );
    }
}

#[test]
fn discovers_distinct_declarations_in_the_current_code() {
    let text = Rope::from(
        "opcode AdjustLevel, a, ak\n  aSignal, kLevel xin\n  xout aSignal\nendop\n\
         opcode AdjustLevel(kLevel):k\n  xout kLevel\nendop\n\
         ; opcode Hidden, a, ak\nAdj",
    );
    let definitions = code_definitions(&text);
    let offset = text.len();
    let rows = items(&text, offset, token(&text, offset).unwrap(), definitions);
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row.label == "AdjustLevel"));
    assert_eq!(rows[0].detail.as_deref(), Some("a, k → a · Code UDO"));
    assert_eq!(rows[1].detail.as_deref(), Some("k → k · Code UDO"));
}
