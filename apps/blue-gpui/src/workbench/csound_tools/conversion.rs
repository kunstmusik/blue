//! Convert score f-statements without changing the interpretation of their p-fields.

use std::fmt::Write;

pub(super) fn convert(score: &str) -> Result<String, String> {
    // A browser textarea presents LF for pasted CRLF and CR. The native
    // editor can retain the original separators, so normalize for conversion.
    let normalized = score
        .contains('\r')
        .then(|| score.replace("\r\n", "\n").replace('\r', "\n"));
    let score = normalized.as_deref().unwrap_or(score);
    let score = score.strip_prefix('\u{feff}').unwrap_or(score);

    let mut output = String::new();
    for (index, line) in score.split('\n').enumerate() {
        if index > 0 {
            output.push('\n');
        }
        if let Some(statement) = f_statement(line.trim_start()) {
            convert_line(statement, &mut output)
                .map_err(|message| format!("Line {}. {message}", index + 1))?;
        }
    }
    Ok(output)
}

fn f_statement(line: &str) -> Option<&str> {
    let rest = line.strip_prefix('f')?;
    // Csound accepts f1 as well as f 1. Ignore unrelated text beginning with f.
    match rest.chars().next() {
        None | Some('0'..='9' | '+' | '-' | '.' | '[' | ';') => Some(rest),
        Some(first) if first.is_whitespace() => Some(rest),
        _ => None,
    }
}

fn convert_line(text: &str, output: &mut String) -> Result<(), &'static str> {
    let mut fields = Vec::new();
    let mut start = None;
    let mut bracket_depth = 0;
    let mut in_string = false;
    let mut escaped = false;
    let mut comment = "";
    let mut end = text.len();
    for (index, character) in text.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '"' {
                in_string = false;
            }
            continue;
        }

        if character == ';' {
            comment = &text[index..];
            end = index;
            break;
        }
        if character.is_whitespace() && bracket_depth == 0 {
            if let Some(start) = start.take() {
                fields.push(&text[start..index]);
            }
            continue;
        }

        start.get_or_insert(index);
        match character {
            '"' => in_string = true,
            '[' => bracket_depth += 1,
            ']' if bracket_depth > 0 => bracket_depth -= 1,
            ']' => return Err("Unexpected closing bracket in an f-statement."),
            _ => {}
        }
    }
    if in_string {
        return Err("Close the quoted p-field before converting.");
    }
    if bracket_depth != 0 {
        return Err("Close the bracketed p-field before converting.");
    }
    if let Some(start) = start {
        fields.push(&text[start..end]);
    }
    let [_, arguments @ ..] = fields.as_slice() else {
        return Err("An f-statement needs a table number, start, size and GEN routine.");
    };
    if arguments.len() < 3 {
        return Err("An f-statement needs a table number, start, size and GEN routine.");
    }

    // Blue's converter leaves p1 at 0 so Csound allocates the table number.
    output.push_str("gi_\tftgen 0");
    for argument in arguments {
        write!(output, ", {argument}").expect("writing to a String is infallible");
    }
    if !comment.is_empty() {
        output.push('\t');
        output.push_str(comment);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_electron_layout_and_number_allocation() {
        assert_eq!(
            convert("; Header f text\nf1 0 1024 10 1 ; sine\ni1 0 2\nf 2 0 512 7 0 512 1\n")
                .unwrap(),
            "\ngi_\tftgen 0, 0, 1024, 10, 1\t; sine\n\ngi_\tftgen 0, 0, 512, 7, 0, 512, 1\n"
        );
        assert_eq!(convert("").unwrap(), "");
    }

    #[test]
    fn converts_a_bom_prefixed_paste_with_mixed_line_endings() {
        let input = "\u{feff}f1 0 1024 10 1\rf 2 0 512 7 0 512 1\r\n\n; footer";
        let expected = "gi_\tftgen 0, 0, 1024, 10, 1\ngi_\tftgen 0, 0, 512, 7, 0, 512, 1\n\n";
        assert_eq!(convert(input).unwrap(), expected);
        assert!(
            convert("f1 0 1024 10 1\r\r\nf 2 0 512")
                .unwrap_err()
                .starts_with("Line 3.")
        );
    }

    #[test]
    fn keeps_quoted_strings_escapes_and_bracketed_expressions() {
        assert_eq!(
            convert(r#" f 12 [2 + (3 * 4)] 0 -1 "sample; \"123\".wav" 0 0 1 ; trailing"#).unwrap(),
            "gi_\tftgen 0, [2 + (3 * 4)], 0, -1, \"sample; \\\"123\\\".wav\", 0, 0, 1\t; trailing"
        );
    }

    #[test]
    fn rejects_the_whole_conversion_at_the_first_malformed_statement() {
        for invalid in ["f 1 0 8", "f 1 0 8 1 \"unclosed", "f 1 [0 8 1", "f1 0 8] 1"] {
            let result = convert(&format!("f 1 0 8 10 1\n{invalid}\nf 2 0 8 10 1"));
            assert!(result.unwrap_err().starts_with("Line 2."));
        }
    }
}
