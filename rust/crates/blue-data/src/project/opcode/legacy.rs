//! Recover complete pre-opcodeList definitions. Reject unconsumed source.
use super::{Element, Opcode, OpcodeList, Result, outputs};

pub(super) fn parse(node: &Element) -> Result<OpcodeList> {
    let reject = || {
        node.issue("value",Some("udo"),None,
        "Legacy UDO text must contain complete opcode definitions without orphan text.",
        "Repair the definitions or move unrelated code to GlobalOrcSco; the source remains unchanged.")
    };
    let mut lines = node.text()?.split_inclusive('\n');
    let mut list = OpcodeList::default();
    while let Some(first) = lines.next() {
        if first.trim().is_empty() {
            continue;
        }
        if !first.trim_start().starts_with("opcode ") {
            return Err(reject());
        }
        let mut header = first.to_owned();
        let mut op = loop {
            if let Some(op) = declaration(&header) {
                break op;
            }
            let line = lines.next().ok_or_else(reject)?;
            if line.trim_start().starts_with("endop") {
                return Err(reject());
            }
            header.push_str(line);
        };
        loop {
            let line = lines.next().ok_or_else(reject)?;
            if line.trim() == "endop" {
                break;
            }
            if matches!(
                line.trim_start()
                    .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                    .next(),
                Some("opcode" | "endop")
            ) {
                return Err(reject());
            }
            op.code.push_str(line);
        }
        list.0.push(op);
    }
    Ok(list)
}

fn declaration(header: &str) -> Option<Opcode> {
    let raw = header
        .split(';')
        .next()?
        .split("//")
        .next()?
        .trim()
        .strip_prefix("opcode")?
        .trim();
    let (name, inputs, out, modern) = if let Some((name, args)) = raw.split_once('(')
        && let Some((signature, out)) = args.rsplit_once(':')
        && let Some(inputs) = signature.trim_end().strip_suffix(')')
    {
        let out = out.trim();
        if out.is_empty() {
            return None;
        }
        (
            name,
            inputs,
            out.strip_prefix('(')
                .and_then(|s| s.strip_suffix(')'))
                .unwrap_or(out),
            true,
        )
    } else {
        let mut fields = raw.split(',');
        let name = fields.next()?;
        let out = fields.next()?;
        let inputs = fields.next()?;
        if fields.next().is_some() {
            return None;
        }
        (name, inputs, out, false)
    };
    Some(Opcode {
        name: name.trim().into(),
        modern,
        inputs: inputs.trim().into(),
        outputs: outputs(modern, out),
        code: String::new(),
        comments: String::new(),
    })
}
