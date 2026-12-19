//! UDOs use the same typed reader in projects, instruments and standalone resources.
//! XML normalization and formatting follow @blue/data/src/opcodes (MIT).
mod legacy;
mod names;
use super::mixer::{Entry, Mixer};
use super::{
    BlueData,
    instrument::Arrangement,
    xml::{Element, Issue, Result, Writer},
};
use std::borrow::Cow;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct OpcodeList(Vec<Opcode>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Opcode {
    modern: bool,
    name: String,
    outputs: String,
    inputs: String,
    code: String,
    comments: String,
}

impl OpcodeList {
    pub(super) fn read(node: Option<&Element>, warnings: &mut Vec<Issue>) -> Result<Self> {
        let Some(node) = node else {
            return Ok(Self::default());
        };
        node.shape(&[], &["udo"], &["udo"])?;
        Ok(Self(
            node.many("udo")
                .map(|n| Opcode::read(n, warnings))
                .collect::<Result<_>>()?,
        ))
    }
    pub(super) fn project(root: &Element, warnings: &mut Vec<Issue>) -> Result<Self> {
        let current = Self::read(root.one("opcodeList"), warnings)?;
        if let Some(node) = root.one("udo") {
            let legacy = legacy::parse(node)?;
            if root.one("opcodeList").is_some() && current != legacy {
                return Err(node.issue(
                    "conflict",
                    Some("udo"),
                    None,
                    "Legacy UDO text conflicts with opcodeList.",
                    "Keep one equivalent UDO representation.",
                ));
            }
            Ok(legacy)
        } else {
            Ok(current)
        }
    }
    pub(super) fn write(&self, w: &mut Writer) {
        if self.0.is_empty() {
            w.empty("opcodeList", &[]);
            return;
        }
        w.open("opcodeList", &[]);
        for op in &self.0 {
            op.write(w);
        }
        w.close("opcodeList");
    }
    pub(super) fn render(&self) -> String {
        self.0
            .iter()
            .map(Opcode::render)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Opcode {
    pub(super) fn read(node: &Element, warnings: &mut Vec<Issue>) -> Result<Self> {
        node.shape(
            &[],
            &[
                "style",
                "opcodeName",
                "outTypes",
                "inTypes",
                "inputArguments",
                "codeBody",
                "comments",
            ],
            &[],
        )?;
        let modern = match node.string_or("style", "CLASSIC")?.trim() {
            "MODERN" => true,
            "CLASSIC" => false,
            value => {
                return Err(node.required("style")?.issue(
                    "value",
                    Some("#text"),
                    Some(value),
                    "Expected one of CLASSIC, MODERN.",
                    "Choose a supported enum value.",
                ));
            }
        };
        let (input, opposing) = if modern {
            ("inputArguments", "inTypes")
        } else {
            ("inTypes", "inputArguments")
        };
        if let Some(other) = node.one(opposing) {
            let raw = other.text()?;
            if !raw.trim().is_empty() {
                return Err(other.issue(
                    "conflict",
                    None,
                    Some(raw),
                    "UDO contains a nonempty opposing input form.",
                    "Keep only the input form selected by the UDO style.",
                ));
            }
            warnings.push(
                other.issue(
                    "R-UDO-REDUNDANT-INPUT",
                    None,
                    None,
                    "Empty opposing UDO input form is redundant.",
                    "Canonical save omits this empty field and retains the style-selected signature.",
                ).warning(),
            );
        }
        Ok(Self {
            modern,
            name: node.string_or("opcodeName", "newOpcode")?,
            outputs: outputs(modern, &node.string_or("outTypes", "")?),
            inputs: node.string_or(input, "")?,
            code: node.string_or("codeBody", "")?,
            comments: node.string_or("comments", "")?,
        })
    }
    pub(super) fn write(&self, w: &mut Writer) {
        w.open("udo", &[]);
        w.leaf("style", if self.modern { "MODERN" } else { "CLASSIC" });
        w.leaf("opcodeName", &self.name);
        w.leaf("outTypes", &self.outputs);
        w.leaf(
            if self.modern {
                "inputArguments"
            } else {
                "inTypes"
            },
            &self.inputs,
        );
        w.leaf("codeBody", &self.code);
        w.leaf("comments", &self.comments);
        w.close("udo");
    }
    pub(super) fn render(&self) -> String {
        if !self.modern {
            return format!(
                "\topcode {},{},{}\n\n{}\n\n\tendop",
                self.name, self.outputs, self.inputs, self.code
            );
        }
        let mut out = format!(
            "opcode {}({}):{}\n",
            self.name,
            self.inputs,
            signature(&self.outputs)
        );
        for line in self
            .code
            .trim_end_matches(['\r', '\n'])
            .split_terminator('\n')
        {
            if !line.is_empty() {
                out.push_str("    ");
            }
            out.push_str(line);
            out.push('\n');
        }
        out.push_str("endop");
        out
    }
}

fn outputs(modern: bool, value: &str) -> String {
    match (modern, value.trim()) {
        (true, "" | "void" | "0" | "()") => "void",
        (false, "" | "void") => "0",
        (_, v) => v,
    }
    .into()
}

fn signature(types: &str) -> String {
    if types == "void" {
        return types.into();
    }
    let mut tokens = Vec::new();
    if let Some(inner) = types.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        let mut depth = 0usize;
        for item in inner
            .split(|c| {
                match c {
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => depth = depth.saturating_sub(1),
                    _ => {}
                }
                c == ',' && depth == 0
            })
            .map(str::trim)
        {
            if !matches!(item, "" | "0") {
                tokens.push(item);
            }
        }
    } else {
        for (i, c) in types.char_indices() {
            if "akiSfoj".contains(c) {
                let length = if types[i + 1..].starts_with("[]") {
                    3
                } else {
                    1
                };
                tokens.push(&types[i..i + length]);
            }
        }
    }
    match tokens.as_slice() {
        [] => types.into(),
        [only] => only.to_string(),
        _ => format!("({})", tokens.join(",")),
    }
}

impl BlueData {
    /// Name allocation and remapping belong to a single compilation.
    pub(super) fn compile_opcodes<'a>(
        &'a self,
        mut arrangement: Cow<'a, Arrangement>,
    ) -> (Cow<'a, Arrangement>, Cow<'a, Mixer>, String) {
        let mut list = self.opcodes.clone();
        let mut counter = 0;
        if arrangement.iter().any(|a| {
            a.enabled && (!a.instrument.opcodes.0.is_empty() || a.instrument.has_widgets())
        }) {
            let mut base = 0;
            let mixer_controls = self.mixer.control_count();
            for a in arrangement.to_mut().iter_mut().filter(|a| a.enabled) {
                a.instrument.expand_widgets(if a.private {
                    base + mixer_controls
                } else {
                    base
                });
                base += a.instrument.control_count();
                names::append(&mut list, &mut a.instrument, &mut counter, a.private);
            }
        }
        let mut mixer = Cow::Borrowed(&self.mixer);
        let m = &self.mixer;
        let needs_effect_merge = m.enabled
            && m.sources
                .iter()
                .chain(&m.subs)
                .chain([&m.master])
                .flat_map(|c| c.chains.iter().flatten())
                .any(|item| match item {
                    Entry::Effect(fx) => {
                        fx.enabled && !fx.code.is_empty() && !fx.opcodes.0.is_empty()
                    }
                    Entry::Send(_) => false,
                });
        if needs_effect_merge {
            let copy = mixer.to_mut();
            let mut subs = copy
                .subs
                .iter_mut()
                .map(|c| (c.name.clone(), c))
                .collect::<std::collections::BTreeMap<_, _>>();
            let ordered = m
                .render_subs()
                .into_iter()
                .filter_map(|c| subs.remove(&c.name));
            for channel in copy
                .sources
                .iter_mut()
                .chain(ordered)
                .chain([&mut copy.master])
            {
                for item in channel.chains.iter_mut().flatten() {
                    if let Entry::Effect(fx) = item
                        && fx.enabled
                        && !fx.code.is_empty()
                    {
                        names::append_effect(&mut list, fx, &mut counter);
                    }
                }
            }
        }
        (arrangement, mixer, list.render())
    }
}
