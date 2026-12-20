//! The code editor asks its live owner for UDO signatures. Kit owns the
//! completion popover, input revision checks and application of the text edit.
use blue_data::project::{ProjectDocument, ProjectOpcodeSnapshot, ProjectOpcodeStyle};
use gpui_kit::{
    App, Result, Task, Window,
    base::input::{CompletionProvider, RopeExt},
    component::input::{EditorState, Rope},
};
use lsp_types::{
    CompletionContext, CompletionItem, CompletionItemKind, CompletionResponse, CompletionTextEdit,
    Range as LspRange, TextEdit,
};
use std::{cell::RefCell, collections::HashSet, ops::Range, rc::Rc};

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Source {
    Instrument,
    Effect,
    Project,
    Code,
}

impl Source {
    fn label(self) -> &'static str {
        match self {
            Self::Instrument => "Instrument UDO",
            Self::Effect => "Effect UDO",
            Self::Project => "Project UDO",
            Self::Code => "Code UDO",
        }
    }
}

#[derive(Clone, Eq, Hash, PartialEq)]
struct Signature {
    inputs: String,
    outputs: String,
    incomplete_style: Option<&'static str>,
}

#[derive(Clone)]
pub(crate) struct Definition {
    name: String,
    signature: Signature,
    source: Source,
}

impl Definition {
    pub(crate) fn new(
        name: &str,
        style: &'static str,
        inputs: &str,
        outputs: &str,
        source: Source,
    ) -> Option<Self> {
        let name = name.trim();
        if !name.starts_with(|ch: char| ch.is_ascii_alphabetic() || ch == '_')
            || !name.chars().all(identifier_char)
        {
            return None;
        }
        let known = ProjectOpcodeStyle::try_from(style.to_owned())
            .ok()
            .and_then(|style| {
                ProjectOpcodeSnapshot::normalized_callable_types(style, inputs, outputs)
            });
        let (inputs, outputs, incomplete_style) = match known {
            Some((inputs, outputs)) => (inputs, outputs, None),
            None => (inputs.trim().into(), outputs.trim().into(), Some(style)),
        };
        Some(Self {
            name: name.into(),
            signature: Signature {
                inputs,
                outputs,
                incomplete_style,
            },
            source,
        })
    }

    pub(crate) fn snapshot(udo: &ProjectOpcodeSnapshot, source: Source) -> Option<Self> {
        Self::new(&udo.name, udo.style, &udo.inputs, &udo.out_types, source)
    }
}

/// Cache only signatures. The owner checks document and input authority before
/// using a revision, and a new editor starts with an empty cache.
#[derive(Default)]
pub(crate) struct Cache(RefCell<Option<(u32, Vec<Definition>)>>);

impl Cache {
    pub(crate) fn get(
        &self,
        revision: u32,
        load: impl FnOnce() -> Vec<Definition>,
    ) -> Vec<Definition> {
        let mut cached = self.0.borrow_mut();
        if cached
            .as_ref()
            .is_none_or(|(cached, _)| revision != *cached)
        {
            *cached = Some((revision, load()));
        }
        cached
            .as_ref()
            .map(|(_, definitions)| definitions.clone())
            .unwrap_or_default()
    }
}

pub(crate) fn project(document: &ProjectDocument) -> Vec<Definition> {
    document
        .project_opcode_state()
        .into_iter()
        .flat_map(|state| state.opcodes)
        .filter_map(|udo| Definition::snapshot(&udo, Source::Project))
        .collect()
}

pub(crate) fn install(
    editor: &mut EditorState,
    scope: impl Fn(&Window, &App) -> Option<Vec<Definition>> + 'static,
) {
    editor.lsp_mut().completion_provider = Some(Rc::new(Provider(scope)));
}

struct Provider<F>(F);

impl<F: Fn(&Window, &App) -> Option<Vec<Definition>>> CompletionProvider for Provider<F> {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        _: CompletionContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let rows = token(text, offset)
            .and_then(|range| {
                let mut definitions = (self.0)(window, cx)?;
                definitions.extend(code_definitions(text));
                Some(items(text, offset, range, definitions))
            })
            .unwrap_or_default();
        Task::ready(Ok(CompletionResponse::Array(rows)))
    }

    fn is_completion_trigger(&self, _: usize, new_text: &str, _: &mut App) -> bool {
        new_text.len() == 1 && new_text.starts_with(identifier_char)
    }
}

fn items(
    text: &Rope,
    offset: usize,
    token: Range<usize>,
    mut definitions: Vec<Definition>,
) -> Vec<CompletionItem> {
    let query = text
        .slice(token.start..offset)
        .to_string()
        .to_ascii_lowercase();
    let range = LspRange::new(
        text.offset_to_position(token.start),
        text.offset_to_position(token.end),
    );
    definitions.sort_by(|a, b| a.name.cmp(&b.name).then(a.source.cmp(&b.source)));
    let mut seen = HashSet::new();
    definitions
        .into_iter()
        .filter(|udo| udo.name.to_ascii_lowercase().starts_with(&query))
        .filter(|udo| seen.insert((udo.name.clone(), udo.signature.clone())))
        .map(|udo| {
            let show = |types: String| {
                if types.is_empty() {
                    "void".into()
                } else {
                    types
                }
            };
            let suffix = if udo.signature.incomplete_style.is_some() {
                " (incomplete)"
            } else {
                ""
            };
            CompletionItem {
                label: udo.name.clone(),
                kind: Some(CompletionItemKind::FUNCTION),
                detail: Some(format!(
                    "{} → {} · {}{}",
                    show(udo.signature.inputs),
                    show(udo.signature.outputs),
                    udo.source.label(),
                    suffix,
                )),
                text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                    range,
                    new_text: udo.name,
                })),
                ..Default::default()
            }
        })
        .collect()
}

fn identifier_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

fn code_definitions(text: &Rope) -> Vec<Definition> {
    if text.len() > super::MAX_INSPECT_SOURCE_BYTES {
        return vec![];
    }
    let text = text.to_string();
    if !text.lines().any(|line| {
        line.trim_start()
            .strip_prefix("opcode")
            .is_some_and(|rest| rest.starts_with(char::is_whitespace))
    }) {
        return vec![];
    }
    let Some(tree) = super::inspect(&text) else {
        return vec![];
    };
    let mut definitions = Vec::new();
    let mut nodes = vec![tree.root_node()];
    while let Some(node) = nodes.pop() {
        let style = match node.kind() {
            "udo_definition_legacy" => "CLASSIC",
            "udo_definition_modern" => "MODERN",
            _ => {
                let mut cursor = node.walk();
                let first = nodes.len();
                nodes.extend(node.children(&mut cursor));
                nodes[first..].reverse();
                continue;
            }
        };
        let field = |name| {
            let child = node.child_by_field_name(name)?;
            (!child.is_missing()).then(|| &text[child.byte_range()])
        };
        let Some(name) = field("name") else {
            continue;
        };
        let (inputs, outputs) = match (field("inputs"), field("outputs")) {
            (Some(inputs), Some(outputs)) => (
                if style == "MODERN" {
                    inputs
                        .strip_prefix('(')
                        .and_then(|input| input.strip_suffix(')'))
                        .unwrap_or(inputs)
                } else {
                    inputs
                },
                outputs,
            ),
            (inputs, outputs) => (inputs.unwrap_or("?"), outputs.unwrap_or("?")),
        };
        definitions.extend(Definition::new(name, style, inputs, outputs, Source::Code));
    }
    definitions
}

fn token(text: &Rope, offset: usize) -> Option<Range<usize>> {
    if offset > text.len() || !text.is_char_boundary(offset) || !code_at(text, offset) {
        return None;
    }
    let prefix = text
        .chars_at(offset)
        .reversed()
        .take_while(|ch| identifier_char(*ch))
        .count();
    let suffix = text
        .chars_at(offset)
        .take_while(|ch| identifier_char(*ch))
        .count();
    let start = offset - prefix;
    let end = offset + suffix;
    if start != end && text.char_at(start).is_some_and(|ch| ch.is_ascii_digit()) {
        return None;
    }
    Some(start..end)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum LexicalState {
    Code,
    LineComment,
    BlockComment,
    String,
    LongString {
        open: [char; 2],
        close: [char; 2],
        depth: usize,
    },
}

fn code_at(text: &Rope, offset: usize) -> bool {
    use LexicalState::*;
    let mut state = Code;
    let mut previous = None;
    let mut chars = text.slice(..offset).chars().peekable();
    while let Some(ch) = chars.next() {
        let mut last = ch;
        state = match (state, ch) {
            (Code, ';') => LineComment,
            (Code, '/') if chars.next_if_eq(&'/').is_some() => LineComment,
            (Code, '/') if chars.next_if_eq(&'*').is_some() => BlockComment,
            (Code, '{') if chars.next_if_eq(&'{').is_some() => LongString {
                open: ['{', '{'],
                close: ['}', '}'],
                depth: 1,
            },
            (Code, 'R')
                if !previous.is_some_and(identifier_char) && chars.next_if_eq(&'{').is_some() =>
            {
                LongString {
                    open: ['R', '{'],
                    close: ['}', 'R'],
                    depth: 1,
                }
            }
            (Code, '"') => String,
            (LineComment, '\n' | '\r') => Code,
            (BlockComment, '*') if chars.next_if_eq(&'/').is_some() => Code,
            (LongString { open, close, depth }, ch) => {
                let depth = if ch == open[0] && chars.next_if_eq(&open[1]).is_some() {
                    depth + 1
                } else if ch == close[0] && chars.next_if_eq(&close[1]).is_some() {
                    last = close[1];
                    depth - 1
                } else {
                    depth
                };
                if depth == 0 {
                    Code
                } else {
                    LongString { open, close, depth }
                }
            }
            (String, '\\') => {
                chars.next();
                String
            }
            (String, '"') => Code,
            _ => state,
        };
        previous = Some(last);
    }
    state == Code
}

#[cfg(test)]
mod tests;
