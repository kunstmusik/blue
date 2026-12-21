use super::*;
use lsp_types::Position;

fn classic(name: &str, inputs: &str, outputs: &str, source: Source) -> Definition {
    Definition::new(name, "CLASSIC", inputs, outputs, source).unwrap()
}

#[test]
fn exact_overloads_follow_scope_order_without_hiding_other_signatures() {
    let rope = Rope::from("  adj");
    let offset = rope.len();
    let range = token(&rope, offset, false).unwrap();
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
    let range = token(&rope, offset, false).unwrap();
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
    assert!(token(&rope, 1, false).is_none());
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
        assert!(token(&rope, rope.len(), false).is_none(), "{text}");
    }
    for text in [
        "; ignored\nAdjus",
        "/* ignored */Adjus",
        "prints {{ ignored }}\nAdjus",
    ] {
        let rope = Rope::from(text);
        assert_eq!(
            rope.slice(token(&rope, rope.len(), false).unwrap())
                .to_string(),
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
        assert!(token(&rope, rope.len(), false).is_none(), "{text}");
    }
    for text in [
        "prints {{one {{two}} }} Adj",
        "prints R{one R{two}R }R Adj",
        "prints identifier_R{Adj",
        "prints R{one}RR{Adj",
    ] {
        let rope = Rope::from(text);
        assert_eq!(
            rope.slice(token(&rope, rope.len(), false).unwrap())
                .to_string(),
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
    let rows = items(
        &text,
        offset,
        token(&text, offset, false).unwrap(),
        definitions,
    );
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row.label == "AdjustLevel"));
    assert_eq!(rows[0].detail.as_deref(), Some("a, k → a · Code UDO"));
    assert_eq!(rows[1].detail.as_deref(), Some("k → k · Code UDO"));
}

#[test]
fn angle_completion_replaces_the_whole_placeholder_with_kit_positions() {
    let rope = Rope::from("🎵 i 1 <render_stale> 4");
    let rows = completion_rows(&rope, "🎵 i 1 <render_st".len(), true, || Some(vec![]));
    assert_eq!(
        rows.iter()
            .map(|row| row.label.as_str())
            .collect::<Vec<_>>(),
        ["<RENDER_START>", "<RENDER_START_ABSOLUTE>"]
    );
    let Some(CompletionTextEdit::Edit(edit)) = &rows[0].text_edit else {
        panic!("expected replacement");
    };
    assert_eq!(
        edit.range,
        LspRange::new(Position::new(0, 6), Position::new(0, 20))
    );
    assert_eq!(edit.new_text, "<RENDER_START>");
    assert!(completion_rows(&rope, "🎵 i 1 <render_st".len(), false, || Some(vec![])).is_empty());
}

#[test]
fn caret_help_shows_all_distinct_udo_signatures_and_rope_range() {
    let rope = Rope::from("🎵 AdjustLevel");
    let help = caret_help(&rope, "🎵 Ad".len(), false, || {
        Some(vec![
            classic("AdjustLevel", "k", "a", Source::Project),
            classic("AdjustLevel", "k", "a", Source::Instrument),
            classic("AdjustLevel", "a", "a", Source::Project),
        ])
    })
    .unwrap();
    let HoverContents::Markup(content) = help.contents else {
        panic!("expected plain text");
    };
    assert_eq!(content.kind, MarkupKind::PlainText);
    assert!(content.value.contains("k → a · Instrument UDO"));
    assert!(content.value.contains("a → a · Project UDO"));
    assert_eq!(content.value.matches("Project UDO").count(), 1);
    assert_eq!(
        help.range,
        Some(LspRange::new(Position::new(0, 2), Position::new(0, 13)))
    );
}

#[test]
fn inactive_scope_and_noncode_positions_supply_no_context() {
    for (source, score) in [
        ("// blueMixerOut", false),
        ("prints \"blueMixerOut", false),
        ("prints {{blueMixerOut", false),
        ("; <RENDER_START>", true),
    ] {
        let rope = Rope::from(source);
        let invalid = || panic!("lexically invalid positions must not load the editor scope");
        assert!(completion_rows(&rope, rope.len(), score, invalid).is_empty());
        assert!(caret_help(&rope, rope.len(), score, invalid).is_none());
    }
    let rope = Rope::from("<RENDER_START>");
    assert!(completion_rows(&rope, rope.len(), true, || None).is_empty());
    assert!(caret_help(&rope, rope.len(), true, || None).is_none());
    assert!(caret_help(&rope, rope.len(), true, || Some(vec![])).is_some());
}

#[test]
fn local_variable_completion_uses_only_prior_code_and_keeps_case() {
    let rope = Rope::from(
        "kLevel = 1\nkLimit = kLevel\n; kLeComment\nprints \"kLeString\"\n\
         prints {{ kLeLong }}\n /* kLeBlock */\nkLeSuffix, kLeLater",
    );
    let offset = rope.to_string().find("kLeSuffix").unwrap() + "kLe".len();
    let rows = completion_rows(&rope, offset, false, || Some(vec![]));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].label, "kLevel");
    assert_eq!(rows[0].kind, Some(CompletionItemKind::VARIABLE));
    let Some(CompletionTextEdit::Edit(edit)) = &rows[0].text_edit else {
        panic!("expected replacement");
    };
    assert_eq!(
        edit.range,
        LspRange::new(Position::new(6, 0), Position::new(6, 9))
    );
}

#[test]
fn less_than_comparison_keeps_completion_and_caret_help_on_the_operand() {
    for comparison in ["if kA<", "if kA <", "if kA < "] {
        let rope = Rope::from(format!("kLimit init 1\n{comparison}kLi"));
        let rows = completion_rows(&rope, rope.len(), false, || Some(vec![]));
        assert_eq!(rows.len(), 1, "{comparison}");
        let Some(CompletionTextEdit::Edit(edit)) = &rows[0].text_edit else {
            panic!("expected replacement");
        };
        let start = comparison.len() as u32;
        assert_eq!(
            edit.range,
            LspRange::new(Position::new(1, start), Position::new(1, start + 3))
        );
        assert_eq!(edit.new_text, "kLimit");

        let rope = Rope::from(format!("{comparison}AdjustLevel(kA) then"));
        let help = caret_help(&rope, (start + 3) as usize, false, || {
            Some(vec![classic("AdjustLevel", "k", "k", Source::Project)])
        })
        .unwrap();
        assert_eq!(
            help.range,
            Some(LspRange::new(
                Position::new(0, start),
                Position::new(0, start + 11)
            ))
        );
    }
}

#[test]
fn a_comparison_preserves_operands_that_match_a_blue_placeholder_prefix() {
    for prefix in ["if kA<", "if kA <", "if (kA + 1) <", "kFlag = kA <"] {
        let source = format!("iLimit init 1\n{prefix}");
        let rope = Rope::from(format!("{source}i"));
        let rows = completion_rows(&rope, rope.len(), false, || Some(vec![]));
        let labels: Vec<_> = rows.iter().map(|row| row.label.as_str()).collect();
        assert_eq!(labels, ["iLimit"], "{prefix}");
        let Some(CompletionTextEdit::Edit(edit)) = &rows[0].text_edit else {
            panic!("expected replacement");
        };
        let column = prefix.len() as u32;
        assert_eq!(
            edit.range,
            LspRange::new(Position::new(1, column), Position::new(1, column + 1))
        );

        let rope = Rope::from(format!("{prefix}INSTR"));
        let rows = completion_rows(&rope, rope.len(), false, || {
            Some(vec![classic("INSTRUMENT", "k", "k", Source::Project)])
        });
        assert_eq!(rows.len(), 1, "{prefix}");
        assert_eq!(rows[0].label, "INSTRUMENT", "{prefix}");
    }
}

#[test]
fn genuine_blue_placeholders_still_complete_and_show_caret_help() {
    for prefix in ["iId = ", "iId init ", "iId = max(1, ", "if "] {
        let rope = Rope::from(format!("{prefix}<INSTR_ID>"));
        let offset = prefix.len() + "<INSTR_I".len();
        let rows = completion_rows(&rope, offset, false, || Some(vec![]));
        assert_eq!(rows.len(), 1, "{prefix}");
        assert_eq!(rows[0].label, "<INSTR_ID>", "{prefix}");
        let help = caret_help(&rope, offset, false, || Some(vec![])).unwrap();
        assert_eq!(
            help.range,
            Some(LspRange::new(
                Position::new(0, prefix.len() as u32),
                Position::new(0, rope.len() as u32)
            ))
        );
    }
}
