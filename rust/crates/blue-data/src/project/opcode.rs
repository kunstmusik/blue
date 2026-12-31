//! UDOs use the same typed reader in projects, instruments and standalone resources.
//! XML normalization and formatting follow @blue/data/src/opcodes (MIT).
mod conversion;
mod csound_import;
mod definition_editing;
mod editing;
mod exchange;
mod legacy;
mod names;
pub(super) use names::{InactiveSpan, active_code, active_code_with_spans, apply_private_renames};
mod references;
mod signatures;
use super::{
    BlueData, EditError,
    instrument::Arrangement,
    xml::{Element, Issue, Result, Writer},
};
use std::borrow::Cow;

pub(super) use definition_editing::{
    EFFECT_OPCODE_PREFIX, INSTRUMENT_OPCODE_PREFIX, MACHINE_OPCODE_PREFIX, OpcodeListAction,
    OpcodeOwner, ProjectOpcodeAction,
};
pub use definition_editing::{
    ProjectOpcodeDefinitionPatch, ProjectOpcodeEdit, ProjectOpcodeMoveDirection, ProjectOpcodeStyle,
};
pub(super) use editing::ProjectOpcodeText;
pub use editing::{ProjectOpcodePatch, ProjectOpcodeSnapshot, ProjectOpcodeState};
pub use exchange::OpcodeDefinition;
pub(super) use references::{
    WriterDefinitions, guard_effect_aliases, guard_entry_order_opcodes,
    guard_inserted_instrument_opcodes, guard_removed_instrument_opcodes,
    guard_removed_track_opcodes, guard_renumbered_opcodes, guard_retired_effect_opcodes,
};

#[derive(Retained, Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct OpcodeList(Vec<Opcode>);

#[derive(Clone, Default)]
pub(super) struct OpcodeCompilation {
    list: OpcodeList,
    counter: usize,
}

impl OpcodeCompilation {
    pub(super) fn append_effect(&mut self, local: &OpcodeList, code: &mut String) {
        names::append_effect(&mut self.list, local, code, &mut self.counter);
    }

    pub(super) fn render(&self) -> String {
        self.list.render()
    }

    /// The definitions in compile order, under their compiled names.
    pub(super) fn definitions(&self) -> &[Opcode] {
        &self.list.0
    }
}

#[derive(Retained, Clone, Debug, PartialEq, Eq)]
pub(super) struct Opcode {
    modern: bool,
    name: String,
    outputs: String,
    inputs: String,
    code: String,
    comments: String,
}

impl OpcodeList {
    pub(super) fn definitions(&self) -> impl Iterator<Item = OpcodeDefinition> + '_ {
        self.0.iter().cloned().map(OpcodeDefinition::from)
    }

    /// Edit only the selected body on a detached candidate. Retain the original
    /// header spelling even for historical declarations with display aliases.
    pub(super) fn edit_body(
        &mut self,
        index: usize,
        expected: &OpcodeDefinition,
        code: &str,
        comments: &str,
    ) -> std::result::Result<(), EditError> {
        let opcode = self
            .0
            .get_mut(index)
            .ok_or(EditError::MissingInstrumentOpcodeTarget)?;
        let mut candidate = OpcodeDefinition::from(opcode.clone());
        if &candidate != expected {
            return Err(EditError::InvalidInstrumentOpcodeTarget);
        }
        if candidate.code == code && candidate.comments == comments {
            return Ok(());
        }
        candidate.code = code.into();
        candidate.comments = comments.into();
        candidate.validate()?;
        opcode.code = candidate.code;
        opcode.comments = candidate.comments;
        Ok(())
    }

    pub(super) fn generated(name: &str, outputs: &str, inputs: &str, code: String) -> Self {
        Self(vec![Opcode {
            modern: false,
            name: name.into(),
            outputs: outputs.into(),
            inputs: inputs.into(),
            code,
            comments: String::new(),
        }])
    }

    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn has_valid_effect_names(&self) -> bool {
        let mut names = std::collections::HashSet::new();
        self.0.iter().all(|op| {
            let mut chars = op.name.bytes();
            chars
                .next()
                .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
                && chars.all(|b| b.is_ascii_alphanumeric() || b == b'_')
                && names.insert(op.name.as_str())
        })
    }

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
    pub(super) fn name(&self) -> &str {
        &self.name
    }

    pub(super) fn code(&self) -> &str {
        &self.code
    }

    /// Whether the header can't open or close anything of its own.
    pub(super) fn plain_header(&self) -> bool {
        [&self.name, &self.outputs, &self.inputs]
            .iter()
            .all(|part| !part.contains(['\n', '\r', ';', '/', '#', '$', '"', '{', '}']))
    }

    /// The definition under another name, calling what `calls` renames.
    pub(super) fn renamed(&self, name: &str, calls: &[(String, String)]) -> Self {
        let mut opcode = self.clone();
        opcode.name = name.to_owned();
        apply_private_renames(&mut opcode.code, calls);
        opcode
    }

    pub(super) fn render(&self) -> String {
        render_source(
            &self.name,
            self.modern,
            &self.outputs,
            &self.inputs,
            &self.code,
        )
    }
}

fn render_source(name: &str, modern: bool, outputs: &str, inputs: &str, code: &str) -> String {
    if !modern {
        return format!("\topcode {name},{outputs},{inputs}\n\n{code}\n\n\tendop");
    }
    let mut out = format!("opcode {name}({inputs}):{}\n", signature(outputs));
    for line in code.trim_end_matches(['\r', '\n']).split_terminator('\n') {
        if !line.is_empty() {
            out.push_str("    ");
        }
        out.push_str(line);
        out.push('\n');
    }
    out.push_str("endop");
    out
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
        session: Option<&mut super::host::Session<'_>>,
    ) -> std::result::Result<(Cow<'a, Arrangement>, OpcodeCompilation), super::CompileError> {
        let mut scripts = session.filter(|s| s.callback.is_some());
        let mut opcodes = OpcodeCompilation {
            list: self.opcodes.clone(),
            ..OpcodeCompilation::default()
        };
        if arrangement.iter().any(|a| {
            a.enabled
                && (!a.instrument.opcodes.0.is_empty()
                    || a.instrument.has_widgets()
                    || (scripts.is_some() && a.instrument.scripted()))
        }) {
            let mut base = 0;
            let mut string_base = 0;
            let mixer_controls = self.mixer.control_count();
            for a in arrangement.to_mut().iter_mut().filter(|a| a.enabled) {
                a.instrument.expand_widgets(
                    if a.private {
                        base + mixer_controls
                    } else {
                        base
                    },
                    string_base,
                );
                base += a.instrument.control_count();
                if !a.private {
                    string_base += a.instrument.string_channel_count();
                }
                // Resolve local UDO names in generated Csound, never in the
                // source sent to the runtime. Electron applies them to Python
                // output, while its JavaScript instrument returns raw output.
                let rewrite_body = !a.instrument.scripted()
                    || a.instrument.kind == "blue.orchestra.PythonInstrument";
                if let Some(host) = scripts.as_deref_mut() {
                    a.instrument.evaluate(host)?;
                }
                names::append(
                    &mut opcodes.list,
                    &mut a.instrument,
                    &mut opcodes.counter,
                    a.private,
                    rewrite_body,
                );
            }
        }
        Ok((arrangement, opcodes))
    }
}
