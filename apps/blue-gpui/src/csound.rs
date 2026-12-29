pub(crate) mod completion;
pub(crate) mod manual_help;

use gpui_kit::component::highlighter::{GrammarConfig, LanguageRegistry};
use tree_sitter::Tree;

pub const LANGUAGE: &str = "csound";
const MAX_INSPECT_SOURCE_BYTES: usize = 128 * 1024;

pub const STARTER: &str = include_str!("../samples/Glass.csd");

pub fn register() {
    // Kit falls back to the first dotted component of a capture name.
    // Its default themes lack "entity" and "macro".
    let highlights = tree_sitter_csound::HIGHLIGHTS_QUERY
        .replace("@entity.name.function", "@function")
        .replace("@macro.emphasis.strong", "@preproc");
    let config = GrammarConfig::new(
        LANGUAGE,
        tree_sitter_csound::LANGUAGE.into(),
        vec![],
        &highlights,
        "",
        "",
    );
    LanguageRegistry::singleton().register(LANGUAGE, &config);
}

// The editor owns its incremental highlighter. This separate, bounded parse
// lets us inspect the grammar's recovery and the node under the caret.
pub fn inspect(text: &str) -> Option<Tree> {
    if text.len() > MAX_INSPECT_SOURCE_BYTES {
        return None;
    }
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_csound::LANGUAGE.into())
        .unwrap();
    parser.parse(text, None)
}

pub fn recovery_line(tree: &Tree) -> Option<usize> {
    let mut cursor = tree.walk();
    loop {
        let node = cursor.node();
        if node.is_error() || node.is_missing() || node.kind() == "score_line_error" {
            return Some(node.start_position().row + 1);
        }
        if !cursor.goto_first_child() {
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::component::{
        highlighter::{HighlightTheme, SyntaxHighlighter},
        input::Rope,
    };
    use tree_sitter::{InputEdit, Point};

    #[test]
    fn parses_native_csound_formats() {
        for ((name, text), kind) in [
            ("Glass.csd", STARTER),
            ("Instrument.orc", include_str!("../samples/Instrument.orc")),
            ("Notes.sco", include_str!("../samples/Notes.sco")),
        ]
        .into_iter()
        .zip(["csd_file", "opcode_statement", "score_statement_instr"])
        {
            let tree = inspect(text).unwrap();
            assert_eq!(recovery_line(&tree), None, "{name}");
            assert!(tree.root_node().to_sexp().contains(kind), "{name}");
        }
    }

    #[test]
    fn parses_instrument_and_udo_inside_ifdef() {
        let text = "#ifdef USE_LOCAL
opcode Double, i, i
    iValue xin
    xout iValue * 2
endop
#else
instr 7
    prints \"fallback\"
endin
#end";
        let tree = inspect(text).unwrap();
        assert_eq!(recovery_line(&tree), None);
        let guard = tree
            .root_node()
            .named_descendant_for_byte_range(0, text.len())
            .unwrap();
        assert_eq!(guard.kind(), "ifdef_directive");
        let mut cursor = guard.walk();
        let kinds: Vec<_> = guard
            .named_children(&mut cursor)
            .map(|n| n.kind())
            .collect();
        assert!(kinds.contains(&"udo_definition"));
        assert!(kinds.contains(&"instrument_definition"));
    }

    #[test]
    fn blue_placeholders_require_substitution() {
        let text = include_str!("../samples/Blue.orc");
        assert_eq!(recovery_line(&inspect(text).unwrap()), Some(3));
        let expanded = text.replace("<amp>", "0.2").replace("<freq>", "440");
        assert_eq!(recovery_line(&inspect(&expanded).unwrap()), None);
    }

    #[test]
    fn kit_styles_csound_after_incremental_edit() {
        register();
        let mut highlighter = SyntaxHighlighter::new(LANGUAGE);
        assert_eq!(highlighter.language().as_ref(), LANGUAGE);
        let before = "instr 1\n    aSig oscili 0.2, p4\nendin\n";
        let after = before.replace("oscili", "poscil3");
        let start = before.find("oscili").unwrap();
        let edit = InputEdit {
            start_byte: start,
            old_end_byte: start + 6,
            new_end_byte: start + 7,
            start_position: Point::new(1, 9),
            old_end_position: Point::new(1, 15),
            new_end_position: Point::new(1, 16),
        };
        let theme = HighlightTheme::default_dark();
        for (source, change, opcode) in [
            (before, None, "oscili"),
            (after.as_str(), Some(edit), "poscil3"),
        ] {
            assert!(highlighter.update(change, &Rope::from(source), None));
            assert_eq!(recovery_line(highlighter.tree().unwrap()), None);
            let styles = highlighter.styles(&(0..source.len()), theme.as_ref());
            for (token, capture) in [
                ("instr", "keyword"),
                (opcode, "function"),
                ("0.2", "number"),
                ("p4", "constant"),
            ] {
                let expected = theme.style(capture).unwrap().color.unwrap();
                assert!(
                    styles
                        .iter()
                        .any(|(range, style)| &source[range.clone()] == token
                            && style.color == Some(expected)),
                    "{token}"
                );
            }
        }
    }
}
