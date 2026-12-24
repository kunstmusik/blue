use super::*;

fn opcode(name: &str, outputs: &str, inputs: &str) -> Opcode {
    Opcode {
        name: name.into(),
        outputs: outputs.into(),
        inputs: inputs.into(),
        deprecated: false,
    }
}

fn group<'a>(nodes: &'a [Node], label: &str) -> &'a [Node] {
    nodes
        .iter()
        .find_map(|node| match node {
            Node::Group(name, nodes) if name.as_ref() == label => Some(nodes.as_slice()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no group {label}: {nodes:?}"))
}

fn labels(nodes: &[Node]) -> Vec<&str> {
    nodes
        .iter()
        .map(|node| match node {
            Node::Group(label, _) | Node::Insert(label, _) => label.as_ref(),
        })
        .collect()
}

fn insert(label: &str, text: &str) -> Node {
    Node::Insert(label.to_owned().into(), text.to_owned().into())
}

#[test]
fn forms_keep_csound_type_codes() {
    for (outputs, inputs, expected) in [
        ("a", "kkjo", "a f k, k, j, o"),
        ("ka", "", "k, a f"),
        ("", "SkN", "f S, k, N"),
        ("(null)", "(null)", "f"),
        ("k[]", "k[]i[][]", "k[] f k[], i[][]"),
        (":Complex;[]", ":Opcode;*", ":Complex;[] f :Opcode;, *"),
        ("********************", "SW", "* f S, W"),
        (".[]", "*", ".[] f *"),
        (
            "kkkkkkkk",
            "iiiiiiiiio",
            "k, k, k, k, k, k, k, k f i, i, ..., o",
        ),
    ] {
        assert_eq!(form(&opcode("f", outputs, inputs)), expected);
    }
}

#[test]
fn scan_decides_the_names_and_the_table_decides_the_groups() {
    let mut hidden = opcode("zz_old", "a", "kk");
    hidden.deprecated = true;
    let menu = scanned(&[
        opcode("oscili", "a", "kkjo"),
        opcode("oscili", "k", "kkjo"),
        opcode("oscili", "a", "kkjo"),
        opcode("adsr", "k", "iiiio"),
        opcode("lineto", "k", "kk"),
        opcode("zz_unknown", "i", "i"),
        opcode("Aa_unknown", "i", "i"),
        opcode("##add", "a", "aa"),
        opcode("0bad", "", ""),
        hidden,
    ]);
    // Top groups sort without case, Other among them.
    assert_eq!(
        labels(&menu),
        ["Other", "Signal Generators", "Signal Modifiers"]
    );
    assert_eq!(
        group(&menu, "Other"),
        [
            insert("Aa_unknown", "i Aa_unknown i"),
            insert("zz_unknown", "i zz_unknown i"),
        ]
    );
    let generators = group(&menu, "Signal Generators");
    assert_eq!(
        group(generators, "Envelope Generators"),
        [insert("adsr", "k adsr i, i, i, i, o")]
    );
    // Several forms open a submenu of the distinct ones.
    let oscillators = group(generators, "Basic Oscillators");
    assert_eq!(
        group(oscillators, "oscili"),
        [
            insert("a oscili k, k, j, o", "a oscili k, k, j, o"),
            insert("k oscili k, k, j, o", "k oscili k, k, j, o"),
        ]
    );
    let text = format!("{menu:?}");
    for absent in ["zz_old", "##add", "0bad"] {
        assert!(!text.contains(absent), "{absent}");
    }
}

#[test]
fn an_old_spelling_of_a_current_name_is_left_out() {
    let old = |name| Opcode {
        deprecated: true,
        ..opcode(name, "i", "S")
    };
    let menu = scanned(&[
        opcode("atsadd", "a", "k"),
        old("ATSadd"),
        opcode("k35hpf", "a", "ak"),
        old("K35_hpf"),
        old("outs"),
        // A current name with a deprecated form keeps both forms.
        opcode("oscil", "a", "kk"),
        old("oscil"),
    ]);
    let text = format!("{menu:?}");
    for name in ["atsadd", "k35hpf", "outs", "i oscil S"] {
        assert!(text.contains(name), "{name}: {text}");
    }
    for name in ["ATSadd", "K35_hpf"] {
        assert!(!text.contains(name), "{name}: {text}");
    }
}

#[test]
fn subcategories_come_before_opcodes_and_both_ignore_case() {
    let mut root = Category::default();
    for (path, name) in [
        ("A", "b"),
        ("A", "C"),
        ("A:z", "x"),
        ("A: Y ", "x"),
        ("", "a"),
    ] {
        root.add(path, name, insert(name, name));
    }
    let menu = root.into_nodes();
    assert_eq!(labels(&menu), ["A", "a"]);
    assert_eq!(labels(group(&menu, "A")), ["Y", "z", "b", "C"]);
}

#[test]
fn a_long_other_group_splits_by_first_letter() {
    let many: Vec<_> = (0..FLAT_OTHER_ROWS + 1)
        .map(|index| {
            let letter = if index % 2 == 0 { "q" } else { "R" };
            opcode(&format!("{letter}_none{index}"), "i", "i")
        })
        .collect();
    let menu = scanned(&many);
    assert_eq!(labels(group(&menu, "Other")), ["Q", "R"]);
    assert_eq!(group(group(&menu, "Other"), "R").len(), FLAT_OTHER_ROWS / 2);
    let menu = scanned(&many[1..]);
    assert_eq!(group(&menu, "Other").len(), FLAT_OTHER_ROWS);
}

#[test]
fn the_bundled_menu_inserts_names_and_leaves_out_syntax() {
    let menu = bundled();
    assert!(Arc::ptr_eq(&menu, &bundled()));
    let mut rows = Vec::new();
    let mut pending: Vec<&Node> = menu.iter().collect();
    while let Some(node) = pending.pop() {
        match node {
            Node::Group(_, nodes) => pending.extend(nodes),
            Node::Insert(label, text) => {
                assert_eq!(label, text);
                rows.push(label.as_ref());
            }
        }
    }
    for name in ["oscili", "schedule", "in", "tb0_init"] {
        assert_eq!(rows.contains(&name), super::super::find(name).is_some());
    }
    assert!(rows.contains(&"oscili"));
    for name in [
        "if", "else", "while", "sr", "ksmps", "0dbfs", "A4", "instr", "chn", "tb",
    ] {
        assert!(!rows.contains(&name), "{name}");
    }
    assert!(!labels(&menu).contains(&OTHER));
}

#[test]
fn the_word_at_the_caret_follows_electron() {
    let text = "aout oscili p4, 440\n";
    let at = |selection: Range<usize>, caret| word_at(text, selection, caret);
    for caret in [5, 8, 11] {
        assert_eq!(at(caret..caret, caret), Some("oscili"));
    }
    // A selected identifier wins; other selections use the word at the head.
    assert_eq!(at(0..4, 8), Some("aout"));
    assert_eq!(at(0..11, 11), Some("oscili"));
    assert_eq!(at(14..15, 15), None);
    assert_eq!(at(20..20, 20), None);
    assert_eq!(word_at("π_x", 0..0, 4), Some("_x"));
    assert_eq!(word_at("π_x", 0..0, 1), None);
    assert_eq!(word_at("πosc", 2..2, 2), Some("osc"));
}

#[test]
fn manual_addresses_need_a_known_page() {
    let url = |text: &str| manual_url(text, 1..1, 1, "https://csound.com/manual");
    assert_eq!(
        url("OSCILI").as_deref(),
        Some("https://csound.com/manual/opcodes/oscili/")
    );
    assert_eq!(url("asig"), None);
    assert_eq!(manual_url(" ", 0..0, 0, "https://csound.com/manual"), None);
    assert_eq!(manual_url("if", 1..1, 1, "http://example.com"), None);
}

#[test]
fn a_documented_opcode_stays_when_it_is_deprecated() {
    let mut old = opcode("outs", "", "aa");
    old.deprecated = true;
    let menu = scanned(&[old]);
    assert_eq!(labels(&menu), ["Signal I/O"]);
}
