use super::*;
use crate::csound::manual_help::test_hooks;
use blue_host::engine::audio_io::opcodes::Opcode;
use blue_host::manual::ManualPage;
use gpui_kit::{
    self as gpui, AppContext as _, EntityInputHandler as _, TestAppContext, VisualTestContext,
};
use lsp_types::{CompletionTriggerKind, Position};
use std::time::Duration;

fn invoked() -> CompletionContext {
    CompletionContext {
        trigger_kind: CompletionTriggerKind::INVOKED,
        trigger_character: None,
    }
}

fn wait_task<T: 'static>(visual: &mut VisualTestContext, task: Task<T>) -> T {
    let slot = Rc::new(RefCell::new(None));
    let out = slot.clone();
    visual.update(|_, cx| {
        cx.spawn(async move |_| *out.borrow_mut() = Some(task.await))
            .detach();
    });
    visual.run_until_parked();
    let result = slot.borrow_mut().take();
    result.expect("task completed")
}

fn classic(name: &str, inputs: &str, outputs: &str, source: Source) -> Definition {
    Definition::new(name, "CLASSIC", inputs, outputs, source).unwrap()
}

fn wk(key: &str, widget_kind: &'static str) -> BsbReplacementKey {
    BsbReplacementKey {
        key: key.to_owned(),
        widget_kind,
    }
}

fn empty_catalog() -> Arc<OpcodeCatalog> {
    OpcodeCatalog::from_scanned(&[])
}

fn test_rows(
    text: &Rope,
    offset: usize,
    score: bool,
    catalog: &OpcodeCatalog,
    load: impl FnOnce() -> Option<Scope>,
) -> Vec<CompletionItem> {
    completion_rows(text, offset, score, catalog, |_| None, load)
}

fn test_caret_help(
    text: &Rope,
    offset: usize,
    score: bool,
    load: impl FnOnce() -> Option<Scope>,
) -> Option<Hover> {
    let mut scope = load()?;
    let range = token(text, offset, score)?;
    if range.is_empty() {
        return None;
    }
    let name = text.slice(range.clone()).to_string();
    local_help(text, score, &name, lsp_range(text, range), &mut scope)
}

fn opcode(name: &str, outputs: &str, inputs: &str) -> Opcode {
    Opcode {
        name: name.into(),
        outputs: outputs.into(),
        inputs: inputs.into(),
        deprecated: false,
    }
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
    let catalog = empty_catalog();
    let rows = test_rows(&rope, "🎵 i 1 <render_st".len(), true, &catalog, || {
        Some(Scope::default())
    });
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
    assert!(
        test_rows(&rope, "🎵 i 1 <render_st".len(), false, &catalog, || {
            Some(Scope::default())
        })
        .is_empty()
    );
}

#[test]
fn caret_help_shows_all_distinct_udo_signatures_and_rope_range() {
    let rope = Rope::from("🎵 AdjustLevel");
    let help = test_caret_help(&rope, "🎵 Ad".len(), false, || {
        Some(Scope::definitions_only(vec![
            classic("AdjustLevel", "k", "a", Source::Project),
            classic("AdjustLevel", "k", "a", Source::Instrument),
            classic("AdjustLevel", "a", "a", Source::Project),
        ]))
    })
    .unwrap();
    let HoverContents::Markup(content) = help.contents else {
        panic!("expected markdown");
    };
    assert_eq!(content.kind, MarkupKind::Markdown);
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
    let catalog = empty_catalog();
    for (source, score) in [
        ("// blueMixerOut", false),
        ("prints \"blueMixerOut", false),
        ("prints {{blueMixerOut", false),
        ("; <RENDER_START>", true),
    ] {
        let rope = Rope::from(source);
        assert!(
            test_rows(
                &rope,
                rope.len(),
                score,
                &catalog,
                || Some(Scope::default())
            )
            .is_empty()
        );
        assert!(test_caret_help(&rope, rope.len(), score, || Some(Scope::default())).is_none());
    }
    let rope = Rope::from("<RENDER_START>");
    assert!(test_rows(&rope, rope.len(), true, &catalog, || None).is_empty());
    assert!(test_caret_help(&rope, rope.len(), true, || None).is_none());
    assert!(test_caret_help(&rope, rope.len(), true, || Some(Scope::default())).is_some());
}

#[test]
fn local_variable_completion_uses_only_prior_code_and_keeps_case() {
    let rope = Rope::from(
        "kLevel = 1\nkLimit = kLevel\n; kLeComment\nprints \"kLeString\"\n\
         prints {{ kLeLong }}\n /* kLeBlock */\nkLeSuffix, kLeLater",
    );
    let offset = rope.to_string().find("kLeSuffix").unwrap() + "kLe".len();
    let catalog = empty_catalog();
    let rows = test_rows(&rope, offset, false, &catalog, || Some(Scope::default()));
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
    let catalog = empty_catalog();
    for comparison in ["if kA<", "if kA <", "if kA < "] {
        let rope = Rope::from(format!("kLimit init 1\n{comparison}kLi"));
        let rows = test_rows(
            &rope,
            rope.len(),
            false,
            &catalog,
            || Some(Scope::default()),
        );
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
        let help = test_caret_help(&rope, (start + 3) as usize, false, || {
            Some(Scope::definitions_only(vec![classic(
                "AdjustLevel",
                "k",
                "k",
                Source::Project,
            )]))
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
    let catalog = empty_catalog();
    for prefix in ["if kA<", "if kA <", "if (kA + 1) <", "kFlag = kA <"] {
        let source = format!("iLimit init 1\n{prefix}");
        let rope = Rope::from(format!("{source}i"));
        let rows = test_rows(
            &rope,
            rope.len(),
            false,
            &catalog,
            || Some(Scope::default()),
        );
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
        let rows = test_rows(&rope, rope.len(), false, &catalog, || {
            Some(Scope::definitions_only(vec![classic(
                "INSTRUMENT",
                "k",
                "k",
                Source::Project,
            )]))
        });
        assert_eq!(rows.len(), 1, "{prefix}");
        assert_eq!(rows[0].label, "INSTRUMENT", "{prefix}");
    }
}

#[test]
fn genuine_blue_placeholders_still_complete_and_show_caret_help() {
    let catalog = empty_catalog();
    for prefix in ["iId = ", "iId init ", "iId = max(1, ", "if "] {
        let rope = Rope::from(format!("{prefix}<INSTR_ID>"));
        let offset = prefix.len() + "<INSTR_I".len();
        let rows = test_rows(&rope, offset, false, &catalog, || Some(Scope::default()));
        assert_eq!(rows.len(), 1, "{prefix}");
        assert_eq!(rows[0].label, "<INSTR_ID>", "{prefix}");
        let help = test_caret_help(&rope, offset, false, || Some(Scope::default())).unwrap();
        assert_eq!(
            help.range,
            Some(LspRange::new(
                Position::new(0, prefix.len() as u32),
                Position::new(0, rope.len() as u32)
            ))
        );
    }
}

#[test]
fn opcode_completion_orders_local_symbols_ahead_excludes_opcodes_from_locals_and_skips_empty_prefix()
 {
    let catalog = OpcodeCatalog::from_scanned(&[
        opcode("oscili", "a", "kkjo"),
        opcode("oscili", "k", "kkjo"),
        opcode("kosc_op", "k", "k"),
    ]);
    // Empty prefix offers NO opcodes.
    let empty = Rope::from("");
    let rows = test_rows(&empty, 0, false, &catalog, || Some(Scope::default()));
    assert!(
        rows.iter()
            .all(|row| row.label != "oscili" && row.label != "kosc_op")
    );

    // Prior known opcode kosc_op is NOT offered as a bogus local variable;
    // real local variable kosc_local and UDO kosc_udo stay ahead of kosc_op.
    let rope = Rope::from("kosc_op 1\nkosc_local = 2\nkosc");
    let rows = test_rows(&rope, rope.len(), false, &catalog, || {
        Some(Scope::definitions_only(vec![classic(
            "kosc_udo",
            "k",
            "k",
            Source::Project,
        )]))
    });
    assert_eq!(
        rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(),
        ["kosc_udo", "kosc_local", "kosc_op"]
    );
    assert_eq!(rows[1].detail.as_deref(), Some("Local variable"));
    assert_eq!(rows[2].detail.as_deref(), Some("Opcode"));

    // Scanned opcode inserts only the name and shows forms + category in markdown.
    let osc = Rope::from("osc");
    let rows = completion_rows(
        &osc,
        osc.len(),
        false,
        &catalog,
        |page| (page == "oscili").then(|| "Cached test summary.".into()),
        || Some(Scope::default()),
    );
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].label, "oscili");
    assert_eq!(rows[0].detail.as_deref(), Some("Basic Oscillators"));
    let Some(CompletionTextEdit::Edit(edit)) = &rows[0].text_edit else {
        panic!("expected text edit");
    };
    assert_eq!(edit.new_text, "oscili");
    let Some(Documentation::MarkupContent(doc)) = &rows[0].documentation else {
        panic!("expected markdown doc");
    };
    assert_eq!(doc.kind, MarkupKind::Markdown);
    assert!(doc.value.contains("a oscili k, k, j, o"));
    assert!(doc.value.contains("k oscili k, k, j, o"));
    assert!(doc.value.contains(r"Signal Generators\:Basic Oscillators"));
    assert!(doc.value.contains(r"Cached test summary\."));
}

#[test]
fn opcode_detail_keeps_a_whole_leaf_or_leaves_the_name_alone() {
    assert_eq!(
        opcode_detail("example", "Root: Group: Leaf : "),
        Some("Leaf")
    );
    assert_eq!(opcode_detail("example", "OSC"), Some("OSC"));
    assert_eq!(
        opcode_detail(
            "example",
            "Root:A category too long to fit beside the opcode"
        ),
        None
    );

    let name = "example_scanned_opcode_with_a_long_identifier";
    let catalog = OpcodeCatalog::from_scanned(&[opcode(name, "a", "k")]);
    let text = Rope::from("example");
    let rows = test_rows(
        &text,
        text.len(),
        false,
        &catalog,
        || Some(Scope::default()),
    );
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].label, name);
    assert_eq!(rows[0].detail, None);
    let Some(CompletionTextEdit::Edit(edit)) = &rows[0].text_edit else {
        panic!("expected text edit");
    };
    assert_eq!(edit.new_text, name);
    let Some(Documentation::MarkupContent(doc)) = &rows[0].documentation else {
        panic!("expected markdown doc");
    };
    assert!(doc.value.contains("Other"));
}

#[test]
fn widget_keys_complete_after_angle_bracket_and_never_fall_back_to_opcodes() {
    let catalog = OpcodeCatalog::from_scanned(&[opcode("oscili", "a", "kkjo")]);
    let keys = vec![
        wk("oscGain", "Knob"),
        wk("env_a", "LineObject"),
        wk("nested-knob", "Knob"),
        wk("xyX", "XYController"),
        wk("xyY", "XYController"),
    ];
    let scope = move || {
        Some(Scope {
            definitions: Vec::new(),
            widget_keys: keys.clone(),
        })
    };

    // Matching `<` placeholder offers widget keys with kind detail and replaces whole range.
    let rope = Rope::from("aSig oscili <nested-old>, 440");
    let rows = test_rows(
        &rope,
        "aSig oscili <nested-".len(),
        false,
        &catalog,
        scope.clone(),
    );
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].label, "<nested-knob>");
    assert_eq!(rows[0].detail.as_deref(), Some("Knob"));
    let Some(CompletionTextEdit::Edit(edit)) = &rows[0].text_edit else {
        panic!("expected edit");
    };
    assert_eq!(edit.new_text, "<nested-knob>");
    assert_eq!(
        edit.range,
        LspRange::new(Position::new(0, 12), Position::new(0, 24))
    );

    // Non-comparison `<osc` offers widget key `<oscGain>`, NEVER opcode `oscili`.
    let rope = Rope::from("aSig = <osc");
    let rows = test_rows(&rope, rope.len(), false, &catalog, scope.clone());
    assert_eq!(
        rows.iter().map(|r| r.label.as_str()).collect::<Vec<_>>(),
        ["<oscGain>"]
    );

    // Non-matching `<zzz` never falls back to opcodes.
    let rope = Rope::from("aSig = <zzz");
    let rows = test_rows(&rope, rope.len(), false, &catalog, scope.clone());
    assert!(rows.is_empty());

    // Comparison suppresses widget keys.
    let rope = Rope::from("kOsc = 1\nif kA <o");
    let rows = test_rows(&rope, rope.len(), false, &catalog, scope.clone());
    assert!(rows.iter().all(|r| !r.label.starts_with('<')));

    // Hover shows widget key help as a Markdown code span.
    let rope = Rope::from("aSig = <nested-knob>");
    let help = test_caret_help(&rope, "aSig = <nested-k".len(), false, scope).unwrap();
    let HoverContents::Markup(content) = help.contents else {
        panic!("expected markdown");
    };
    assert_eq!(content.kind, MarkupKind::Markdown);
    assert!(content.value.contains("`<nested-knob>`"));
    assert!(content.value.contains("Knob"));
}

#[test]
fn string_variables_are_not_suppressed_by_lowercase_opcodes_and_widget_docs_are_safe() {
    let catalog =
        OpcodeCatalog::from_scanned(&[opcode("sin", "k", "k"), opcode("sprintf", "S", "S*")]);
    let rope = Rope::from("Sin = 1\nSprintf = \"hi\"\nS");
    let rows = test_rows(
        &rope,
        rope.len(),
        false,
        &catalog,
        || Some(Scope::default()),
    );
    let labels: Vec<_> = rows.iter().map(|r| r.label.as_str()).collect();
    assert!(labels.contains(&"Sin"), "{labels:?}");
    assert!(labels.contains(&"Sprintf"), "{labels:?}");

    let evil_keys = vec![
        wk("gain", "Knob"),
        wk("x][y](https://evil.example)", "Knob"),
        wk("a href=\"https://evil.example\"", "TextField"),
    ];
    let scope = move || {
        Some(Scope {
            definitions: Vec::new(),
            widget_keys: evil_keys.clone(),
        })
    };
    let rope = Rope::from("k = <");
    let rows = test_rows(&rope, rope.len(), false, &catalog, scope.clone());
    for row in &rows {
        let Some(Documentation::MarkupContent(doc)) = &row.documentation else {
            panic!("expected doc");
        };
        assert_eq!(doc.kind, MarkupKind::Markdown);
        assert!(doc.value.starts_with('`'), "{}", doc.value);
    }
    let gain_row = rows.iter().find(|r| r.label == "<gain>").unwrap();
    let Some(Documentation::MarkupContent(gain_doc)) = &gain_row.documentation else {
        panic!("expected gain doc");
    };
    assert!(gain_doc.value.starts_with("`<gain>`"));

    let help = test_caret_help(&Rope::from("k = <gain>"), 7, false, scope).unwrap();
    let HoverContents::Markup(help_md) = help.contents else {
        panic!("expected markdown");
    };
    assert_eq!(help_md.kind, MarkupKind::Markdown);
    assert!(help_md.value.starts_with("`<gain>`"));
}

#[test]
fn full_catalog_prefix_lookup_is_logarithmic() {
    let bundled = OpcodeCatalog::bundled();
    assert!(!bundled.scanned);
    assert!(bundled.len() >= 1400, "len={}", bundled.len());
    let (matches, comparisons) = bundled.prefix_matches_counted("osc");
    assert!(!matches.is_empty());
    assert!(comparisons <= 64, "comparisons={comparisons}");

    let synthetic: Vec<Opcode> = (0..1600)
        .map(|i| opcode(&format!("op_{i:04}"), "a", "k"))
        .collect();
    let scanned = OpcodeCatalog::from_scanned(&synthetic);
    assert!(scanned.scanned);
    assert_eq!(scanned.len(), 1600);
    let (syn_matches, syn_comparisons) = scanned.prefix_matches_counted("op_04");
    assert_eq!(syn_matches.len(), 100);
    assert!(syn_comparisons <= 64, "syn_comparisons={syn_comparisons}");
}

#[gpui::test]
fn opcode_insertion_is_single_undo_and_hover_obeys_manual_rules(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        crate::settings::install_at(dir.path().join("settings.json"), cx);
        crate::settings::save_control(
            |d| d.manual_url = "https://example.invalid/manual".into(),
            cx,
        )
        .unwrap();
        gpui_kit::component::init(cx);
        scan::install_with(|_, _| Ok(vec![opcode("oscili", "a", "kkjo")]), cx);
    });
    cx.update(scan::request);
    cx.run_until_parked();

    let mock = cx.update(|cx| {
        test_hooks::install(
            cx,
            Duration::from_millis(200),
            Duration::from_secs(60),
            |_, page| {
                Ok(ManualPage {
                    markdown: format!("### {page}\n\nInvented manual body."),
                    summary: Some("Invented manual summary.".into()),
                })
            },
        )
    });

    let window = cx.add_window(|_, _| gpui::Empty);
    let mut visual = VisualTestContext::from_window(*window, cx);
    let editor = visual.update(|window, cx| {
        cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .language(crate::csound::LANGUAGE)
                .default_value("osc");
            install(&mut state, cx.weak_entity(), |_, _| {
                Some(Scope::definitions_only(vec![classic(
                    "MyUdo",
                    "k",
                    "a",
                    Source::Project,
                )]))
            });
            state
        })
    });

    // Completion sends ZERO manual requests.
    let provider = visual.read(|cx| editor.read(cx).lsp().completion_provider.clone().unwrap());
    let rows_task = visual.update(|window, cx| {
        let rope = editor.read(cx).text().clone();
        provider.completions(&rope, 3, invoked(), window, cx)
    });
    let CompletionResponse::Array(rows) = wait_task(&mut visual, rows_task).unwrap() else {
        panic!("expected array");
    };
    assert_eq!(rows[0].label, "oscili");
    assert_eq!(mock.count(), 0);

    // Apply completion in EditorState and confirm a single undo restores "osc".
    let Some(CompletionTextEdit::Edit(edit)) = &rows[0].text_edit else {
        panic!("expected text edit");
    };
    visual.update(|window, cx| {
        editor.update(cx, |state, cx| {
            state.replace_text_in_range(
                Some(edit.range.start.character as usize..edit.range.end.character as usize),
                &edit.new_text,
                window,
                cx,
            );
        });
    });
    assert_eq!(
        visual.read(|cx| editor.read(cx).text().to_string()),
        "oscili"
    );
    struct Host(gpui::Entity<EditorState>);
    impl gpui::Render for Host {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            gpui_kit::component::input::Editor::new(&self.0)
        }
    }
    let host = cx.add_window(|_, _| Host(editor.clone()));
    let mut host_visual = VisualTestContext::from_window(*host, cx);
    host_visual.update(|window, cx| {
        editor.update(cx, |state, cx| state.focus(window, cx));
    });
    host_visual.dispatch_action(gpui_kit::component::input::Undo);
    host_visual.run_until_parked();
    assert_eq!(visual.read(|cx| editor.read(cx).text().to_string()), "osc");

    // Hover on Blue opcode or UDO sends ZERO requests.
    let hover = visual.read(|cx| editor.read(cx).lsp().hover_provider.clone().unwrap());
    let blue_task =
        visual.update(|window, cx| hover.hover(&Rope::from("blueMixerOut"), 4, window, cx));
    assert!(wait_task(&mut visual, blue_task).unwrap().is_some());
    assert_eq!(mock.count(), 0);

    let udo_task = visual.update(|window, cx| hover.hover(&Rope::from("MyUdo"), 2, window, cx));
    assert!(wait_task(&mut visual, udo_task).unwrap().is_some());
    assert_eq!(mock.count(), 0);

    // Setting OFF sends ZERO requests and returns generated info with no error line.
    visual.update(|_, cx| {
        crate::settings::save_control(|d| d.read_opcode_help_from_manual = false, cx).unwrap();
    });
    let off_task = visual.update(|window, cx| hover.hover(&Rope::from("oscili"), 2, window, cx));
    let off_hover = wait_task(&mut visual, off_task).unwrap().unwrap();
    let HoverContents::Markup(off_md) = off_hover.contents else {
        panic!("expected markup");
    };
    assert!(off_md.value.contains("a oscili k, k, j, o"));
    assert!(!off_md.value.contains("could not be read"));
    assert_eq!(mock.count(), 0);

    // Setting ON fetches once, caches summary for completion popup, and hits cache on repeat.
    visual.update(|window, cx| {
        crate::settings::save_control(|d| d.read_opcode_help_from_manual = true, cx).unwrap();
        editor.update(cx, |state, cx| {
            state.set_value("oscili", window, cx);
        });
    });
    let on_task = visual.update(|window, cx| {
        let rope = editor.read(cx).text().clone();
        hover.hover(&rope, 2, window, cx)
    });
    let on_hover = wait_task(&mut visual, on_task).unwrap().unwrap();
    let HoverContents::Markup(on_md) = on_hover.contents else {
        panic!("expected markup");
    };
    assert!(on_md.value.contains("Invented manual body."));
    assert_eq!(mock.count(), 1);

    let cached_rows_task = visual.update(|window, cx| {
        let rope = editor.read(cx).text().clone();
        provider.completions(&rope, 3, invoked(), window, cx)
    });
    let CompletionResponse::Array(cached_rows) = wait_task(&mut visual, cached_rows_task).unwrap()
    else {
        panic!("expected array");
    };
    let Some(Documentation::MarkupContent(doc)) = &cached_rows[0].documentation else {
        panic!("expected markdown");
    };
    assert!(doc.value.contains(r"Invented manual summary\."));
    assert_eq!(mock.count(), 1);
}

#[gpui::test]
fn stale_manual_reply_is_discarded_when_text_or_manual_url_changes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        crate::settings::install_at(dir.path().join("settings.json"), cx);
        crate::settings::save_control(
            |d| d.manual_url = "https://example.invalid/manual".into(),
            cx,
        )
        .unwrap();
        gpui_kit::component::init(cx);
    });
    let (gate_tx, gate_rx) = std::sync::mpsc::channel::<()>();
    let gate_rx = Arc::new(std::sync::Mutex::new(gate_rx));
    let mock = cx.update(|cx| {
        test_hooks::install(
            cx,
            Duration::from_secs(2),
            Duration::from_secs(60),
            move |_, page| {
                let _ = gate_rx.lock().unwrap().recv();
                Ok(ManualPage {
                    markdown: format!("Late body for {page}"),
                    summary: Some("Late summary".into()),
                })
            },
        )
    });
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut visual = VisualTestContext::from_window(*window, cx);
    let editor = visual.update(|window, cx| {
        cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .language(crate::csound::LANGUAGE)
                .default_value("oscili");
            install(&mut state, cx.weak_entity(), |_, _| Some(Scope::default()));
            state
        })
    });
    let hover = visual.read(|cx| editor.read(cx).lsp().hover_provider.clone().unwrap());
    let task = visual.update(|window, cx| {
        let rope = editor.read(cx).text().clone();
        hover.hover(&rope, 2, window, cx)
    });
    // Mutate editor text before reply arrives.
    visual.update(|window, cx| {
        editor.update(cx, |state, cx| state.set_value("oscili 0", window, cx));
    });
    gate_tx.send(()).unwrap();
    assert!(wait_task(&mut visual, task).unwrap().is_none());
    assert_eq!(mock.count(), 1);
    // Late reply was still cached for the next request.
    assert_eq!(
        visual.read(|cx| {
            crate::csound::manual_help::cached_summary(
                "https://example.invalid/manual",
                "oscili",
                cx,
            )
        }),
        Some("Late summary".into())
    );
}

#[gpui::test]
fn timeout_returns_fallback_and_caches_late_reply_for_next_hover(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        crate::settings::install_at(dir.path().join("settings.json"), cx);
        crate::settings::save_control(
            |d| d.manual_url = "https://example.invalid/manual".into(),
            cx,
        )
        .unwrap();
        gpui_kit::component::init(cx);
    });
    let (mock, gate) = cx.update(|cx| {
        test_hooks::install_deferred(cx, Duration::from_millis(20), Duration::from_secs(60))
    });
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut visual = VisualTestContext::from_window(*window, cx);
    let editor = visual.update(|window, cx| {
        cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .language(crate::csound::LANGUAGE)
                .default_value("oscili");
            install(&mut state, cx.weak_entity(), |_, _| Some(Scope::default()));
            state
        })
    });
    let hover = visual.read(|cx| editor.read(cx).lsp().hover_provider.clone().unwrap());
    let first = visual.update(|window, cx| {
        let rope = editor.read(cx).text().clone();
        editor.update(cx, |_, cx| hover.hover(&rope, 2, window, cx))
    });
    // Register the pending timeout task, then advance past wait_timeout.
    let slot = Rc::new(RefCell::new(None));
    let out = slot.clone();
    visual.update(|_, cx| {
        cx.spawn(async move |_| *out.borrow_mut() = Some(first.await))
            .detach();
    });
    visual.executor().advance_clock(Duration::from_millis(50));
    visual.run_until_parked();
    let fallback = slot
        .borrow_mut()
        .take()
        .expect("timeout fallback")
        .unwrap()
        .unwrap();
    let HoverContents::Markup(fb_md) = fallback.contents else {
        panic!("expected markup");
    };
    assert!(fb_md.value.contains("The manual page could not be read."));

    // Resolve delayed reply; next hover gets the cached page with no second fetch.
    test_hooks::resolve_waiter(
        &gate,
        Ok(ManualPage {
            markdown: "Delayed body for oscili".into(),
            summary: Some("Delayed summary".into()),
        }),
    );
    visual.run_until_parked();
    let second = visual.update(|window, cx| {
        let rope = editor.read(cx).text().clone();
        hover.hover(&rope, 2, window, cx)
    });
    let cached = wait_task(&mut visual, second).unwrap().unwrap();
    let HoverContents::Markup(cached_md) = cached.contents else {
        panic!("expected markup");
    };
    assert!(cached_md.value.contains("Delayed body for oscili"));
    assert_eq!(mock.count(), 1);
}

#[gpui::test]
fn stale_manual_reply_is_discarded_when_manual_url_changes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        crate::settings::install_at(dir.path().join("settings.json"), cx);
        crate::settings::save_control(|d| d.manual_url = "https://one.invalid/manual".into(), cx)
            .unwrap();
        gpui_kit::component::init(cx);
    });
    let (gate_tx, gate_rx) = std::sync::mpsc::channel::<()>();
    let gate_rx = Arc::new(std::sync::Mutex::new(gate_rx));
    cx.update(|cx| {
        test_hooks::install(
            cx,
            Duration::from_secs(2),
            Duration::from_secs(60),
            move |_, page| {
                let _ = gate_rx.lock().unwrap().recv();
                Ok(ManualPage {
                    markdown: format!("Body for {page}"),
                    summary: None,
                })
            },
        )
    });
    let window = cx.add_window(|_, _| gpui::Empty);
    let mut visual = VisualTestContext::from_window(*window, cx);
    let editor = visual.update(|window, cx| {
        cx.new(|cx| {
            let mut state = EditorState::new(window, cx)
                .language(crate::csound::LANGUAGE)
                .default_value("oscili");
            install(&mut state, cx.weak_entity(), |_, _| Some(Scope::default()));
            state
        })
    });
    let hover = visual.read(|cx| editor.read(cx).lsp().hover_provider.clone().unwrap());
    let task = visual.update(|window, cx| {
        let rope = editor.read(cx).text().clone();
        hover.hover(&rope, 2, window, cx)
    });
    visual.update(|_, cx| {
        crate::settings::save_control(|d| d.manual_url = "https://two.invalid/manual".into(), cx)
            .unwrap();
    });
    gate_tx.send(()).unwrap();
    assert!(wait_task(&mut visual, task).unwrap().is_none());
}

#[gpui::test]
fn stale_scan_falls_back_to_bundled_catalog(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        crate::settings::install_at(dir.path().join("settings.json"), cx);
        crate::settings::save_control(
            |d| d.runtime.engine = dir.path().join("a").display().to_string(),
            cx,
        )
        .unwrap();
        scan::install_with(|_, _| Ok(vec![opcode("only_in_engine_a", "a", "k")]), cx);
    });
    assert!(!cx.read(scan::catalog).scanned);
    cx.update(scan::request);
    cx.run_until_parked();
    assert!(cx.read(scan::catalog).scanned);
    assert!(cx.read(scan::catalog).contains("only_in_engine_a"));

    // Changing runtime engine path immediately hides stale scan results.
    cx.update(|cx| {
        crate::settings::save_control(
            |d| d.runtime.engine = dir.path().join("b").display().to_string(),
            cx,
        )
        .unwrap();
    });
    assert!(!cx.read(scan::catalog).scanned);
    assert!(!cx.read(scan::catalog).contains("only_in_engine_a"));
    assert!(cx.read(scan::catalog).contains("oscili"));
}

#[gpui::test]
fn stale_manual_reply_discarded_on_focus_setting_and_scope_changes(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        crate::settings::install_at(dir.path().join("settings.json"), cx);
        crate::settings::save_control(
            |d| d.manual_url = "https://example.invalid/manual".into(),
            cx,
        )
        .unwrap();
        gpui_kit::component::init(cx);
    });

    // 1. Focus change discards reply.
    let (_, gate) = cx.update(|cx| {
        test_hooks::install_deferred(cx, Duration::from_secs(2), Duration::from_secs(60))
    });
    struct FocusHost(gpui::Entity<EditorState>);
    impl gpui::Render for FocusHost {
        fn render(
            &mut self,
            _: &mut Window,
            _: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            gpui_kit::component::input::Editor::new(&self.0)
        }
    }
    let scope_active = Rc::new(std::cell::Cell::new(true));
    let scope_flag = scope_active.clone();
    let editor = {
        let window = cx.add_window(|_, _| gpui::Empty);
        let mut visual = VisualTestContext::from_window(*window, cx);
        visual.update(|window, cx| {
            cx.new(|cx| {
                let mut state = EditorState::new(window, cx)
                    .language(crate::csound::LANGUAGE)
                    .default_value("oscili");
                install(&mut state, cx.weak_entity(), move |_, _| {
                    scope_flag.get().then(Scope::default)
                });
                state
            })
        })
    };
    let host = cx.add_window(|_, _| FocusHost(editor.clone()));
    let mut visual = VisualTestContext::from_window(*host, cx);
    visual.update(|window, cx| {
        editor.update(cx, |state, cx| state.focus(window, cx));
    });
    let hover = visual.read(|cx| editor.read(cx).lsp().hover_provider.clone().unwrap());
    let task = visual.update(|window, cx| {
        let rope = editor.read(cx).text().clone();
        hover.hover(&rope, 2, window, cx)
    });
    visual.update(|window, cx| window.blur(cx));
    test_hooks::resolve_waiter(
        &gate,
        Ok(ManualPage {
            markdown: "Late body".into(),
            summary: None,
        }),
    );
    assert!(wait_task(&mut visual, task).unwrap().is_none());

    // 2. Setting toggled off while in-flight discards reply.
    let (_, gate2) = cx.update(|cx| {
        test_hooks::install_deferred(cx, Duration::from_secs(2), Duration::from_secs(60))
    });
    let task2 = visual.update(|window, cx| {
        let rope = editor.read(cx).text().clone();
        hover.hover(&rope, 2, window, cx)
    });
    visual.update(|_, cx| {
        crate::settings::save_control(|d| d.read_opcode_help_from_manual = false, cx).unwrap();
    });
    test_hooks::resolve_waiter(
        &gate2,
        Ok(ManualPage {
            markdown: "Late body 2".into(),
            summary: None,
        }),
    );
    assert!(wait_task(&mut visual, task2).unwrap().is_none());

    // 3. Scope becoming None while in-flight discards reply.
    visual.update(|_, cx| {
        crate::settings::save_control(|d| d.read_opcode_help_from_manual = true, cx).unwrap();
    });
    let (_, gate3) = cx.update(|cx| {
        test_hooks::install_deferred(cx, Duration::from_secs(2), Duration::from_secs(60))
    });
    let task3 = visual.update(|window, cx| {
        let rope = editor.read(cx).text().clone();
        hover.hover(&rope, 2, window, cx)
    });
    scope_active.set(false);
    test_hooks::resolve_waiter(
        &gate3,
        Ok(ManualPage {
            markdown: "Late body 3".into(),
            summary: None,
        }),
    );
    assert!(wait_task(&mut visual, task3).unwrap().is_none());
}

mod overlays;
