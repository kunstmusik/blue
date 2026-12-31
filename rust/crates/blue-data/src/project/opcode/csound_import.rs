//! Import declarations only. Keep body text and use an offset-preserving
//! lexical mask so keywords inside comments and strings cannot split a UDO.
use super::{
    OpcodeDefinition, ProjectOpcodeStyle,
    conversion::extended_string,
    names::{InactiveSpan, mask_inactive, mask_with_spans},
};
use crate::project::EditError;
use std::ops::Range;

const INVALID: EditError = EditError::InvalidCsoundOpcodeSource;

pub(super) fn parse(source: &str) -> Result<Vec<OpcodeDefinition>, EditError> {
    let source = source
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut quoted = Vec::new();
    let mut unsupported_literals = Vec::new();
    let mut comments = Vec::new();
    let mut active = mask_with_spans(&source, extended_string, |span, kind| match kind {
        InactiveSpan::BlockComment => comments.push(span),
        InactiveSpan::Literal => {
            let literal = &source.as_bytes()[span.clone()];
            if literal.starts_with(b"\"") && !literal.contains(&b'\n') {
                // Classic type lists and modern defaults can be quoted.
                quoted.push(span);
            } else {
                unsupported_literals.push(span);
            }
        }
    });
    let orchestra = orchestra_range(&active)?;
    for range in quoted {
        active.replace_range(range.clone(), &source[range]);
    }

    let mut definitions = Vec::new();
    let mut lines = active[orchestra.clone()]
        .split_inclusive('\n')
        .zip(source[orchestra.clone()].split_inclusive('\n'))
        .scan(orchestra.start, |offset, (masked, original)| {
            let span = *offset..*offset + original.len();
            *offset = span.end;
            Some((span, masked.trim(), original))
        });
    while let Some((starting_line, line, _)) = lines.next() {
        if keyword(line, "endop") {
            return Err(INVALID);
        }
        if !keyword(line, "opcode") {
            continue;
        }
        let mut header = Header::default();
        let mut header_end = starting_line.end;
        header.push(&line["opcode".len()..])?;
        while !header.complete() {
            let (span, next, _) = lines.next().ok_or(INVALID)?;
            if boundary(next) {
                return Err(INVALID);
            }
            header.push(next)?;
            header_end = span.end;
        }
        // Header fields cannot represent an extended or multiline literal.
        // Do not erase one while parsing the masked declaration.
        if overlaps(&unsupported_literals, starting_line.start..header_end)
            || crosses(&comments, header_end)
        {
            return Err(INVALID);
        }
        let mut definition = header.definition()?;
        loop {
            let (span, line, original) = lines.next().ok_or(INVALID)?;
            if line == "endop" {
                if crosses(&comments, span.start) || overlaps(&unsupported_literals, span) {
                    return Err(INVALID);
                }
                break;
            }
            if boundary(line) {
                return Err(INVALID);
            }
            definition.code.push_str(original);
        }
        definition.validate().map_err(|_| INVALID)?;
        definitions.push(definition);
    }
    if definitions.is_empty() {
        return Err(EditError::NoCsoundOpcodeDeclarations);
    }
    Ok(definitions)
}

// The lexical pass emits disjoint spans in source order. Avoid scanning
// the whole orchestra again for each imported declaration.
fn overlaps(ranges: &[Range<usize>], line: Range<usize>) -> bool {
    ranges
        .get(ranges.partition_point(|span| span.end <= line.start))
        .is_some_and(|span| span.start < line.end)
}

fn crosses(ranges: &[Range<usize>], boundary: usize) -> bool {
    overlaps(ranges, boundary..boundary)
}

fn orchestra_range(active: &str) -> Result<Range<usize>, EditError> {
    const ROOT: &str = "<CsoundSynthesizer>";
    const ROOT_END: &str = "</CsoundSynthesizer>";
    const OPEN: &str = "<CsInstruments>";
    const CLOSE: &str = "</CsInstruments>";

    let mut leading = active.trim_start();
    if let Some(declaration) = leading.strip_prefix("<?xml") {
        leading = declaration.split_once("?>").ok_or(INVALID)?.1.trim_start();
    }
    while let Some(comment) = leading.strip_prefix("<!--") {
        leading = comment.split_once("-->").ok_or(INVALID)?.1.trim_start();
    }

    let leading_offset = active.len() - leading.len();
    let (content, offset) = if let Some(csd) = leading.strip_prefix(ROOT) {
        let (document, ending) = csd.split_once(ROOT_END).ok_or(INVALID)?;
        if !ending.trim().is_empty() {
            return Err(INVALID);
        }
        (document, leading_offset + ROOT.len())
    } else if leading.starts_with(OPEN) {
        (leading, leading_offset)
    } else {
        return Ok(0..active.len());
    };
    // These are offsets in the lexically masked source, so literal tag
    // spellings and comments cannot open or truncate the orchestra.
    let (before, available) = content.split_once(OPEN).ok_or(INVALID)?;
    let open = offset + before.len() + OPEN.len();
    let (body, tail) = available.split_once(CLOSE).ok_or(INVALID)?;
    if body.contains(OPEN) || tail.contains(OPEN) || tail.contains(CLOSE) {
        return Err(INVALID);
    }
    Ok(open..open + body.len())
}

fn keyword(line: &str, token: &str) -> bool {
    line.strip_prefix(token)
        .is_some_and(|rest| !rest.starts_with(|ch: char| ch.is_alphanumeric() || ch == '_'))
}

fn boundary(line: &str) -> bool {
    ["opcode", "instr", "endop", "endin"]
        .iter()
        .any(|word| keyword(line, word))
}

#[derive(Default)]
struct Header {
    text: String,
    depth: usize,
    commas: usize,
    modern: bool,
}

impl Header {
    fn push(&mut self, line: &str) -> Result<(), EditError> {
        let line = line.trim();
        if line.is_empty() {
            return Ok(());
        }
        let syntax = mask_inactive(line, extended_string, |_| {});
        for byte in syntax.bytes() {
            match byte {
                b'(' => self.depth += 1,
                b')' => self.depth = self.depth.checked_sub(1).ok_or(INVALID)?,
                b',' if self.depth == 0 => self.commas += 1,
                b':' if self.depth == 0 => self.modern = true,
                _ => {}
            }
        }
        if !self.text.is_empty() {
            self.text.push(' ');
        }
        self.text.push_str(line);
        Ok(())
    }

    fn complete(&self) -> bool {
        self.depth == 0 && (self.modern || self.commas >= 2) && !self.text.ends_with([',', ':'])
    }

    fn definition(&self) -> Result<OpcodeDefinition, EditError> {
        let (style, name, outputs, inputs) = if self.modern {
            let syntax = mask_inactive(&self.text, extended_string, |_| {});
            let opening = syntax.find('(').ok_or(INVALID)?;
            let closing = matching_paren(&syntax, opening).ok_or(INVALID)?;
            let name = &self.text[..opening];
            let inputs = &self.text[opening + 1..closing];
            let outputs = &self.text[closing + 1..];
            let outputs = outputs.trim().strip_prefix(':').ok_or(INVALID)?.trim();
            let outputs = outputs
                .strip_prefix('(')
                .and_then(|s| s.strip_suffix(')'))
                .unwrap_or(outputs)
                .trim();
            let outputs = if matches!(outputs, "void" | "0") {
                ""
            } else {
                outputs
            };
            (ProjectOpcodeStyle::Modern, name, outputs, inputs)
        } else {
            let (name, rest) = self.text.split_once(',').ok_or(INVALID)?;
            let (outputs, inputs) = rest.split_once(',').ok_or(INVALID)?;
            if outputs.trim().is_empty() || inputs.trim().is_empty() {
                return Err(INVALID);
            }
            (ProjectOpcodeStyle::Classic, name, outputs, inputs)
        };
        Ok(OpcodeDefinition {
            style,
            name: name.trim().into(),
            out_types: outputs.trim().into(),
            inputs: inputs.trim().into(),
            comments: String::new(),
            code: String::new(),
        })
    }
}

fn matching_paren(syntax: &str, opening: usize) -> Option<usize> {
    let mut depth = 1;
    for (index, byte) in syntax.bytes().enumerate().skip(opening + 1) {
        match byte {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_body_including_masked_delimiters_and_quoted_types() {
        let body = " /* 🎵\nendop\n */\n Smsg = {{\nopcode hidden\nendop\n}}\n xout 0\n";
        let source = format!(
            "\u{feff}/* opcode Fake */\nopcode Tone, \"a\",\n \"i\" ; in\n{body}endop ; out"
        );
        let rows = parse(&source.replace('\n', "\r\n")).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].code, body);
        assert_eq!(rows[0].inputs, "\"i\"");
    }

    #[test]
    fn csd_only_reads_the_orchestra() {
        let rows = parse("<CsoundSynthesizer>\n<CsInstruments>\nopcode Pair(\n left:a,\n right:k\n): (a, k)\n xout left, right\nendop\nopcode Empty(): void\nendop\n</CsInstruments>\n<CsScore>\nopcode Fake\n</CsScore>\n</CsoundSynthesizer>").unwrap();
        assert_eq!(rows[0].out_types, "a, k");
        assert_eq!(rows[0].inputs, "left:a, right:k");
        assert!(rows[1].out_types.is_empty());
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn modern_defaults_preserve_nested_calls_and_punctuation_inside_quotes() {
        let source = concat!(
            "opcode Defaults(\n",
            " kValue = max(1, min(2, 3)),\n",
            r#" SLabel = "text ) , ; ( \"quote\"""#,
            "\n",
            "): k\n",
            " xout kValue\n",
            "endop\n",
        );
        let rows = parse(source).unwrap();
        assert_eq!(
            rows[0].inputs,
            r#"kValue = max(1, min(2, 3)), SLabel = "text ) , ; ( \"quote\"""#
        );
        assert_eq!(rows[0].code, " xout kValue\n");
        assert_eq!(rows[0].out_types, "k");
    }

    #[test]
    fn wrapper_tags_inside_orchestra_literals_do_not_change_the_selected_region() {
        let body = concat!(
            "SInline = \"<CsInstruments>\"\n",
            "SRaw = R{\n</CsInstruments>\n</CsoundSynthesizer>\n}R\n",
            "opcode Actual, k, k\n",
            " kSignal xin\n",
            " xout kSignal\n",
            "endop\n",
        );
        assert_eq!(parse(body).unwrap()[0].name, "Actual");
        let csd = format!(
            "; Blue CSD
<CsoundSynthesizer>
<CsInstruments>
{body}</CsInstruments>
<CsScore>
opcode Ignored
</CsScore>
</CsoundSynthesizer>"
        );
        assert_eq!(parse(&csd).unwrap()[0].name, "Actual");
        assert_eq!(
            parse(csd.trim_end_matches("</CsoundSynthesizer>")),
            Err(EditError::InvalidCsoundOpcodeSource)
        );
    }

    #[test]
    fn unsupported_header_literals_and_crossing_comments_are_rejected() {
        for source in [
            "opcode F(Smsg = strcat({{a}}, {{b}})): S\n xout Smsg\nendop",
            "opcode F(Smsg = R{example}R): S\n xout Smsg\nendop",
            "opcode F,0,0\nSmsg = {{text\n}} endop",
            "opcode F,0,0\nendop {{unfinished",
            "opcode F, k, k /* note\n */ kSignal xin\n xout kSignal\nendop",
            "opcode F, k, k\n kSignal xin\n xout kSignal\n /* note\n */ endop",
        ] {
            assert_eq!(parse(source), Err(INVALID), "{source}");
        }
        let body = " /* note\n continue the note */\n kSignal xin\n xout kSignal\n";
        let ok = parse(&format!(
            "opcode F, k, k /* single-line note */\n{body}endop"
        ))
        .unwrap();
        assert_eq!(ok[0].code, body);
    }

    #[test]
    fn malformed_tail_does_not_publish_a_prefix() {
        assert_eq!(parse("opcode Bad, k, \nendop"), Err(INVALID));
        for tail in [
            "opcode Bad, i, i",
            "opcode Bad, i,\nendop",
            "opcode Bad, k, \nendop",
            "opcode Bad():\nendop",
            "opcode Bad, i, i\nopcode More, i, i\nendop",
            "endop",
        ] {
            assert!(parse(&format!("opcode Good, i, i\nxout 1\nendop\n{tail}")).is_err());
        }
        assert!(matches!(
            parse("; opcode A, i, i\n"),
            Err(EditError::NoCsoundOpcodeDeclarations)
        ));
    }
}
