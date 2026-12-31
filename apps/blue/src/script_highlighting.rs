//! Only declared source metadata selects script colors. A command line or
//! runtime permission is never a language hint.
pub(crate) fn external(syntax: &str) -> Option<&'static str> {
    [crate::csound::LANGUAGE, "python", "javascript"]
        .into_iter()
        .find(|name| syntax.eq_ignore_ascii_case(name))
}

pub(crate) fn resource(kind: &str) -> Option<&'static str> {
    match kind.rsplit('.').next()? {
        "PythonInstrument" | "PythonObject" => Some("python"),
        "JavaScriptInstrument" | "JavaScriptObject" => Some("javascript"),
        _ => None,
    }
}

pub(crate) fn library(kind: &str, syntax: Option<&str>) -> Option<&'static str> {
    match kind.rsplit('.').next()? {
        "External" => syntax.and_then(external),
        "GenericScore" | "GenericInstrument" | "BlueSynthBuilder" | "AudioFile" | "Effect"
        | "UDO" => Some(crate::csound::LANGUAGE),
        _ => resource(kind),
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
    fn declared_source_only() {
        for prefix in ["", "blue.soundObject."] {
            assert_eq!(resource(&format!("{prefix}PythonObject")), Some("python"));
            assert_eq!(
                resource(&format!("{prefix}JavaScriptObject")),
                Some("javascript")
            );
        }
        assert_eq!(
            library("blue.soundObject.External", Some("Python")),
            Some("python")
        );
        assert_eq!(external("JavaScript"), Some("javascript"));
        assert_eq!(external("Csound"), Some("csound"));
        for unknown in ["", "text/plain", "Clojure", "python file.py", "js"] {
            assert_eq!(external(unknown), None);
            assert_eq!(library(unknown, Some("Python")), None);
        }
    }

    #[test]
    fn script_colors_follow_incomplete_unicode_edits() {
        let theme = HighlightTheme::default_dark();
        for (language, keyword, comment) in [
            ("python", "def", "# café 🎵"),
            ("javascript", "function", "// café 🎵"),
        ] {
            let mut highlighter = SyntaxHighlighter::new(language);
            let before = format!("{comment}\n{keyword} voice(");
            let suffix = if language == "python" {
                "):\n    return 42"
            } else {
                ") { return 42; }"
            };
            let after = format!("{before}{suffix}");
            let at = Point::new(1, before.lines().last().unwrap().len());
            let end = Point::new(
                after.lines().count() - 1,
                after.lines().last().unwrap().len(),
            );
            let edit = InputEdit {
                start_byte: before.len(),
                old_end_byte: before.len(),
                new_end_byte: after.len(),
                start_position: at,
                old_end_position: at,
                new_end_position: end,
            };
            for (source, change) in [(&before, None), (&after, Some(edit))] {
                assert!(highlighter.update(change, &Rope::from(source.as_str()), None));
                let styles = highlighter.styles(&(0..source.len()), theme.as_ref());
                let check = |token: &str, capture: &str| {
                    let expected = theme.style(capture).unwrap().color.unwrap();
                    assert!(
                        styles
                            .iter()
                            .any(|(range, style)| &source[range.clone()] == token
                                && style.color == Some(expected)),
                        "{language} {token} {styles:?}"
                    );
                };
                check(comment, "comment");
                if change.is_some() {
                    check(keyword, "keyword");
                    check("42", "number");
                }
            }
        }
    }
}
