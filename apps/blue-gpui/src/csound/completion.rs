//! Resolve completion and contextual help against the live editor scope. Kit
//! owns the popovers, input revision checks and application of text edits.
mod blue;
use blue_data::project::{ProjectDocument, ProjectOpcodeSnapshot, ProjectOpcodeStyle};
use gpui_kit::{
    App, Result, Task, Window,
    base::input::{CompletionProvider, HoverProvider, RopeExt},
    component::input::{EditorState, Rope},
};
use lsp_types::{
    CompletionContext, CompletionItem, CompletionItemKind, CompletionResponse, CompletionTextEdit,
    Documentation, Hover, HoverContents, MarkupContent, MarkupKind, Range as LspRange, TextEdit,
};
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashSet},
    ops::Range,
    rc::Rc,
};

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

    fn detail(&self) -> String {
        fn display(types: &str) -> &str {
            if types.is_empty() { "void" } else { types }
        }
        let incomplete = if self.signature.incomplete_style.is_some() {
            " (incomplete)"
        } else {
            ""
        };
        format!(
            "{} → {} · {}{}",
            display(&self.signature.inputs),
            display(&self.signature.outputs),
            self.source.label(),
            incomplete,
        )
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
    install_provider(
        editor,
        Provider {
            scope,
            score: false,
        },
    );
}

pub(crate) fn install_score(
    editor: &mut EditorState,
    scope: impl Fn(&Window, &App) -> Option<()> + 'static,
) {
    install_provider(
        editor,
        Provider {
            scope: move |window: &Window, cx: &App| scope(window, cx).map(|()| Vec::new()),
            score: true,
        },
    );
}

fn install_provider<F>(editor: &mut EditorState, provider: Provider<F>)
where
    F: Fn(&Window, &App) -> Option<Vec<Definition>> + 'static,
{
    let provider = Rc::new(provider);
    editor.lsp_mut().hover_provider = Some(provider.clone());
    editor.lsp_mut().completion_provider = Some(provider);
}

struct Provider<F> {
    scope: F,
    score: bool,
}

impl<F: Fn(&Window, &App) -> Option<Vec<Definition>>> CompletionProvider for Provider<F> {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        _: CompletionContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let rows = completion_rows(text, offset, self.score, || (self.scope)(window, cx));
        Task::ready(Ok(CompletionResponse::Array(rows)))
    }

    fn is_completion_trigger(&self, _: usize, new_text: &str, _: &mut App) -> bool {
        new_text.len() == 1 && new_text.starts_with(|ch| identifier_char(ch) || ch == '<')
    }
}

impl<F: Fn(&Window, &App) -> Option<Vec<Definition>>> HoverProvider for Provider<F> {
    fn hover(
        &self,
        text: &Rope,
        offset: usize,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Option<Hover>>> {
        let help = caret_help(text, offset, self.score, || (self.scope)(window, cx));
        Task::ready(Ok(help))
    }
}

fn completion_rows(
    text: &Rope,
    offset: usize,
    score: bool,
    load: impl FnOnce() -> Option<Vec<Definition>>,
) -> Vec<CompletionItem> {
    let Some(range) = token(text, offset, score) else {
        return vec![];
    };
    let Some(mut definitions) = load() else {
        return vec![];
    };

    let query = text
        .slice(range.start..offset)
        .to_string()
        .to_ascii_lowercase();
    let replacement = lsp_range(text, range.clone());
    let mut rows = blue::entries(score)
        .filter(|entry| entry.name.starts_with('<') == query.starts_with('<'))
        .filter(|entry| entry.name.to_ascii_lowercase().starts_with(&query))
        .map(|entry| entry.item(replacement))
        .collect::<Vec<_>>();
    if !score && !query.starts_with('<') {
        definitions.extend(code_definitions(text));
        let variables = local_variables(
            text,
            range.start,
            &text.slice(range.start..offset).to_string(),
        );
        rows.extend(items(text, offset, range, definitions));
        let local_items = variables
            .into_iter()
            .filter(|name| !rows.iter().any(|row| &row.label == name))
            .map(|name| CompletionItem {
                label: name.clone(),
                kind: Some(CompletionItemKind::VARIABLE),
                detail: Some("Local variable".into()),
                text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                    range: replacement,
                    new_text: name,
                })),
                ..Default::default()
            })
            .collect::<Vec<_>>();
        rows.extend(local_items);
    }
    rows
}

fn caret_help(
    text: &Rope,
    offset: usize,
    score: bool,
    load: impl FnOnce() -> Option<Vec<Definition>>,
) -> Option<Hover> {
    let range = token(text, offset, score)?;
    if range.is_empty() {
        return None;
    }
    let mut definitions = load()?;
    let name = text.slice(range.clone()).to_string();
    let mut sections = Vec::new();
    if let Some(entry) = blue::entries(score).find(|entry| entry.name == name) {
        sections.push(entry.help());
    }
    if !score && !name.starts_with('<') {
        definitions.extend(code_definitions(text));
        sections.extend(
            distinct_definitions(definitions, |definition| definition.name == name)
                .map(|definition| format!("{}\n{}", definition.name, definition.detail())),
        );
    }
    (!sections.is_empty()).then(|| Hover {
        contents: HoverContents::Markup(plain_text(sections.join("\n\n"))),
        range: Some(lsp_range(text, range)),
    })
}

fn plain_text(value: String) -> MarkupContent {
    MarkupContent {
        kind: MarkupKind::PlainText,
        value,
    }
}

fn lsp_range(text: &Rope, range: Range<usize>) -> LspRange {
    // Kit uses its own rope position conversion when it applies the edit.
    LspRange::new(
        text.offset_to_position(range.start),
        text.offset_to_position(range.end),
    )
}

fn distinct_definitions(
    mut definitions: Vec<Definition>,
    matches: impl Fn(&Definition) -> bool,
) -> impl Iterator<Item = Definition> {
    definitions.retain(matches);
    definitions.sort_by(|a, b| a.name.cmp(&b.name).then(a.source.cmp(&b.source)));
    let mut seen = HashSet::new();
    definitions
        .into_iter()
        .filter(move |udo| seen.insert((udo.name.clone(), udo.signature.clone())))
}

fn items(
    text: &Rope,
    offset: usize,
    token: Range<usize>,
    definitions: Vec<Definition>,
) -> Vec<CompletionItem> {
    let query = text
        .slice(token.start..offset)
        .to_string()
        .to_ascii_lowercase();
    let range = lsp_range(text, token);
    distinct_definitions(definitions, |udo| {
        udo.name.to_ascii_lowercase().starts_with(&query)
    })
    .map(|udo| {
        let detail = udo.detail();
        CompletionItem {
            label: udo.name.clone(),
            kind: Some(CompletionItemKind::FUNCTION),
            detail: Some(detail.clone()),
            documentation: Some(Documentation::MarkupContent(plain_text(format!(
                "{}\n{detail}",
                udo.name
            )))),
            text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                range,
                new_text: udo.name,
            })),
            ..Default::default()
        }
    })
    .collect()
}

fn local_variables(text: &Rope, end: usize, query: &str) -> BTreeSet<String> {
    fn variable_start(word: &str) -> bool {
        word.strip_prefix('g')
            .unwrap_or(word)
            .starts_with(['i', 'k', 'a', 'w', 'f', 'S'])
    }

    let mut variables = BTreeSet::new();
    if end > super::MAX_INSPECT_SOURCE_BYTES || !(query == "g" || variable_start(query)) {
        return variables;
    }
    let mut name = String::new();
    let mut visit = |ch: Option<char>| {
        if let Some(ch) = ch.filter(|ch| identifier_char(*ch)) {
            name.push(ch);
        } else {
            // These control words and init also have a variable rate prefix.
            if name.starts_with(query)
                && variable_start(&name)
                && !matches!(
                    name.as_str(),
                    "fi" | "if"
                        | "igoto"
                        | "init"
                        | "instr"
                        | "ithen"
                        | "kgoto"
                        | "kthen"
                        | "while"
                )
            {
                variables.insert(name.clone());
            }
            name.clear();
        }
    };
    scan_code(text, end, &mut visit);
    visit(None);
    variables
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

fn token(text: &Rope, offset: usize, score: bool) -> Option<Range<usize>> {
    if offset > text.len() || !text.is_char_boundary(offset) || !code_at(text, offset) {
        return None;
    }
    let after_bracket = text.chars_at(offset).reversed().next() == Some('>');
    let anchor = offset - usize::from(after_bracket);
    let prefix = text
        .chars_at(anchor)
        .reversed()
        .take_while(|ch| identifier_char(*ch))
        .count();
    let suffix = text
        .chars_at(anchor)
        .take_while(|ch| identifier_char(*ch))
        .count();
    let start = anchor - prefix;
    let end = anchor + suffix;
    if text.chars_at(start).reversed().next() == Some('<') {
        let opening = start - 1;
        let query = text.slice(opening..offset).to_string().to_ascii_lowercase();
        if blue::entries(score).any(|entry| {
            entry.name.starts_with('<') && entry.name.to_ascii_lowercase().starts_with(&query)
        }) && !comparison_operator(text, opening, score)
        {
            let close = usize::from(text.char_at(end) == Some('>'));
            return Some(opening..end + close);
        }
    }
    if after_bracket || (start != end && text.char_at(start).is_some_and(|ch| ch.is_ascii_digit()))
    {
        return None;
    }
    Some(start..end)
}

fn comparison_operator(text: &Rope, opening: usize, score: bool) -> bool {
    let mut before = text.chars_at(opening).reversed();
    let previous = before.next();
    if previous.is_some_and(|ch| identifier_char(ch) || matches!(ch, ')' | ']')) {
        return true;
    }
    if score || !previous.is_some_and(|ch| matches!(ch, ' ' | '\t')) {
        return false;
    }
    if before
        .find(|ch| !matches!(ch, ' ' | '\t'))
        .is_none_or(|ch| matches!(ch, '\r' | '\n' | '(' | '[' | ',' | '=' | '?' | ':'))
    {
        return false;
    }

    // Check both readings of a spaced '<'. At an opcode argument, replacing
    // the whole placeholder with an operand can form a valid statement. The
    // comparison reading must instead attach '<' to a left operand, even
    // when the rest of the statement is still being typed.
    const COMPARISON: &str = "< 0\n";
    let column = text.offset_to_point(opening).column;
    if column + COMPARISON.len() > super::MAX_INSPECT_SOURCE_BYTES {
        return false;
    }
    let mut statement = text.slice(opening - column..opening).to_string();
    statement.push_str("0\n");
    if super::inspect(&statement).is_some_and(|tree| !tree.root_node().has_error()) {
        return false;
    }

    statement.truncate(column);
    statement.push_str(COMPARISON);
    super::inspect(&statement).is_some_and(|tree| {
        tree.root_node()
            .descendant_for_byte_range(column, column + 1)
            .is_some_and(|node| {
                node.kind() == "<"
                    && node
                        .parent()
                        .is_some_and(|parent| parent.kind() == "binary_expression")
            })
    })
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
    scan_code(text, offset, |_| {})
}

fn scan_code(text: &Rope, offset: usize, mut visit: impl FnMut(Option<char>)) -> bool {
    use LexicalState::*;
    let mut state = Code;
    let mut previous = None;
    let mut chars = text.slice(..offset).chars().peekable();
    while let Some(ch) = chars.next() {
        let mut last = ch;
        let in_code = state == Code;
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
        visit((in_code && state == Code).then_some(ch));
        previous = Some(last);
    }
    state == Code
}

#[cfg(test)]
mod tests;
