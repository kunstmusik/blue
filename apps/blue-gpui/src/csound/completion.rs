//! Resolve completion and contextual help against the live editor scope. Kit
//! owns the popovers, input revision checks and application of text edits.
mod blue;
use super::manual_help::{self, Either, FetchState, Race};
use crate::{
    settings,
    workbench::code_repository::opcodes::{self, CatalogEntry, OpcodeCatalog, scan},
};
use blue_data::project::{
    BsbReplacementKey, ProjectDocument, ProjectOpcodeSnapshot, ProjectOpcodeStyle,
};
use gpui_kit::{
    App, Focusable, Result, Task, WeakEntity, Window,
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
    sync::Arc,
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

#[derive(Clone, Default)]
pub(crate) struct Scope {
    pub(crate) definitions: Vec<Definition>,
    pub(crate) widget_keys: Vec<BsbReplacementKey>,
}

impl Scope {
    pub(crate) fn definitions_only(definitions: Vec<Definition>) -> Self {
        Self {
            definitions,
            widget_keys: Vec::new(),
        }
    }
}

/// Cache only signatures and widget keys. The owner checks document and input
/// authority before using a revision, and a new editor starts with an empty cache.
#[derive(Default)]
pub(crate) struct Cache(RefCell<Option<(u32, Scope)>>);

impl Cache {
    pub(crate) fn get(&self, revision: u32, load: impl FnOnce() -> Scope) -> Scope {
        let mut cached = self.0.borrow_mut();
        if cached
            .as_ref()
            .is_none_or(|(cached, _)| revision != *cached)
        {
            *cached = Some((revision, load()));
        }
        cached
            .as_ref()
            .map(|(_, scope)| scope.clone())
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
    editor_ref: WeakEntity<EditorState>,
    scope: impl Fn(&Window, &App) -> Option<Scope> + 'static,
) {
    install_provider(
        editor,
        Provider {
            focus: editor.presentation().focus_handle().clone(),
            editor_ref,
            scope: Rc::new(scope),
            score: false,
        },
    );
}

pub(crate) fn install_score(
    editor: &mut EditorState,
    editor_ref: WeakEntity<EditorState>,
    scope: impl Fn(&Window, &App) -> Option<Vec<BsbReplacementKey>> + 'static,
) {
    install_provider(
        editor,
        Provider {
            focus: editor.presentation().focus_handle().clone(),
            editor_ref,
            scope: Rc::new(move |window: &Window, cx: &App| {
                scope(window, cx).map(|widget_keys| Scope {
                    definitions: Vec::new(),
                    widget_keys,
                })
            }),
            score: true,
        },
    );
}

fn install_provider<F>(editor: &mut EditorState, provider: Provider<F>)
where
    F: Fn(&Window, &App) -> Option<Scope> + 'static,
{
    let provider = Rc::new(provider);
    editor.lsp_mut().hover_provider = Some(provider.clone());
    editor.lsp_mut().completion_provider = Some(provider);
}

struct Provider<F> {
    focus: gpui_kit::FocusHandle,
    editor_ref: WeakEntity<EditorState>,
    scope: Rc<F>,
    score: bool,
}

impl<F: Fn(&Window, &App) -> Option<Scope> + 'static> CompletionProvider for Provider<F> {
    fn completions(
        &self,
        text: &Rope,
        offset: usize,
        _: CompletionContext,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<CompletionResponse>> {
        let catalog = scan::catalog(cx);
        let manual_url = settings::manual_url(cx);
        let rows = completion_rows(
            text,
            offset,
            self.score,
            &catalog,
            |page| manual_help::cached_summary(&manual_url, page, cx),
            || (self.scope)(window, cx),
        );
        Task::ready(Ok(CompletionResponse::Array(rows)))
    }

    fn is_completion_trigger(&self, _: usize, new_text: &str, _: &mut App) -> bool {
        new_text.len() == 1 && new_text.starts_with(|ch| identifier_char(ch) || ch == '<')
    }
}

impl<F: Fn(&Window, &App) -> Option<Scope> + 'static> HoverProvider for Provider<F> {
    fn hover(
        &self,
        text: &Rope,
        offset: usize,
        window: &mut Window,
        cx: &mut App,
    ) -> Task<Result<Option<Hover>>> {
        let Some(mut scope_data) = (self.scope)(window, cx) else {
            return Task::ready(Ok(None));
        };
        let Some(range) = token(text, offset, self.score) else {
            return Task::ready(Ok(None));
        };
        if range.is_empty() {
            return Task::ready(Ok(None));
        }

        let name = text.slice(range.clone()).to_string();
        let lsp = lsp_range(text, range);
        if let Some(hover) = local_help(text, self.score, &name, lsp, &mut scope_data) {
            return Task::ready(Ok(Some(hover)));
        }

        if self.score || name.starts_with('<') {
            return Task::ready(Ok(None));
        }

        let catalog = scan::catalog(cx);
        let Some(entry) = lookup_opcode(&catalog, &name) else {
            return Task::ready(Ok(None));
        };

        let read_manual = settings::read_opcode_help_from_manual(cx);
        if !read_manual {
            return Task::ready(Ok(Some(markdown_hover(
                manual_help::format_generated_opcode_markdown(&entry, None, None, false),
                lsp,
            ))));
        }

        let Some(page) = entry.page else {
            return Task::ready(Ok(Some(markdown_hover(
                manual_help::format_generated_opcode_markdown(&entry, None, None, false),
                lsp,
            ))));
        };

        let manual_url = settings::manual_url(cx);
        let Some(open_url) = settings::manual_page_url(&manual_url, page) else {
            return Task::ready(Ok(Some(markdown_hover(
                manual_help::format_generated_opcode_markdown(&entry, None, None, true),
                lsp,
            ))));
        };

        match manual_help::request(manual_url.clone(), page, cx) {
            FetchState::Hit(page_data) => Task::ready(Ok(Some(markdown_hover(
                manual_help::format_manual_opcode_markdown(&page_data, Some(&open_url)),
                lsp,
            )))),
            FetchState::RecentFailure => Task::ready(Ok(Some(markdown_hover(
                manual_help::format_generated_opcode_markdown(&entry, None, Some(&open_url), true),
                lsp,
            )))),
            FetchState::Pending { waiter, timeout } => {
                let expected_text = text.clone();
                let was_focused = self.focus.is_focused(window);
                let editor_ref = self.editor_ref.clone();
                let scope_fn = self.scope.clone();
                let expected_manual_url = manual_url;
                let timer = cx.background_executor().timer(timeout);

                window.spawn(cx, async move |cx| {
                    let outcome = Race::new(waiter, timer).await;
                    let hover = cx.update(|window, cx| {
                        let editor = editor_ref.upgrade()?;
                        let state = editor.read(cx);
                        if state.text() != &expected_text
                            || state.focus_handle(cx).is_focused(window) != was_focused
                            || settings::manual_url(cx) != expected_manual_url
                            || !settings::read_opcode_help_from_manual(cx)
                            || (scope_fn)(window, cx).is_none()
                        {
                            return None;
                        }
                        let markdown = match outcome {
                            Either::First(Ok(page_data)) => {
                                manual_help::format_manual_opcode_markdown(
                                    &page_data,
                                    Some(&open_url),
                                )
                            }
                            Either::First(Err(_)) | Either::Second(()) => {
                                manual_help::format_generated_opcode_markdown(
                                    &entry,
                                    None,
                                    Some(&open_url),
                                    true,
                                )
                            }
                        };
                        Some(markdown_hover(markdown, lsp))
                    });
                    match hover {
                        Ok(hover) => Ok(hover),
                        Err(_) => Ok(None),
                    }
                })
            }
        }
    }
}

fn lookup_opcode(catalog: &Arc<OpcodeCatalog>, name: &str) -> Option<CatalogEntry> {
    catalog.find(name).cloned().or_else(|| {
        let entry = opcodes::find(name)?;
        Some(CatalogEntry {
            name: entry.name.to_owned(),
            name_lower: entry.name.to_ascii_lowercase(),
            forms: Vec::new(),
            category: entry.category,
            page: Some(entry.page),
        })
    })
}

fn local_help(
    text: &Rope,
    score: bool,
    name: &str,
    lsp: LspRange,
    scope: &mut Scope,
) -> Option<Hover> {
    let mut sections = Vec::new();
    if let Some(entry) = blue::entries(score).find(|entry| entry.name == name) {
        sections.push(entry.help());
    }
    if name.starts_with('<')
        && let Some(inner) = name.strip_prefix('<').and_then(|s| s.strip_suffix('>'))
        && let Some(wk) = scope.widget_keys.iter().find(|wk| wk.key == inner)
        && sections.is_empty()
    {
        sections.push(format!(
            "{}\n\n{} replacement key",
            manual_help::inline_code(&format!("<{}>", wk.key)),
            manual_help::escape_markdown(wk.widget_kind)
        ));
    }
    if !score && !name.starts_with('<') {
        let mut definitions = std::mem::take(&mut scope.definitions);
        definitions.extend(code_definitions(text));
        sections.extend(
            distinct_definitions(definitions, |definition| definition.name == name).map(
                |definition| {
                    format!(
                        "{}\n\n{}",
                        manual_help::inline_code(&definition.name),
                        manual_help::escape_markdown(&definition.detail())
                    )
                },
            ),
        );
    }
    (!sections.is_empty()).then(|| markdown_hover(sections.join("\n\n"), lsp))
}

fn markdown_content(value: String) -> MarkupContent {
    MarkupContent {
        kind: MarkupKind::Markdown,
        value,
    }
}

fn markdown_hover(value: String, range: LspRange) -> Hover {
    Hover {
        contents: HoverContents::Markup(markdown_content(value)),
        range: Some(range),
    }
}

// Kit's 320 px menu leaves about 32 monospace cells after padding,
// the column gap and a little room for the italic detail. Keep the
// entire name and drop a detail that would only be partially visible.
// Opcode identifiers are ASCII. Count UTF-8 bytes conservatively for
// catalog text, without slicing it or changing the documentation.
fn opcode_detail<'a>(name: &str, category: &'a str) -> Option<&'a str> {
    const ROW_CELLS: usize = 32;
    let detail = if category == "Other" {
        "Opcode"
    } else {
        category
            .rsplit(':')
            .map(str::trim)
            .find(|s| !s.is_empty())?
    };
    (name.len() + detail.len() <= ROW_CELLS).then_some(detail)
}

fn completion_rows(
    text: &Rope,
    offset: usize,
    score: bool,
    catalog: &OpcodeCatalog,
    cached_summary: impl Fn(&str) -> Option<String>,
    load: impl FnOnce() -> Option<Scope>,
) -> Vec<CompletionItem> {
    let Some(scope) = load() else {
        return vec![];
    };
    let Some(range) = token(text, offset, score) else {
        return vec![];
    };

    let query_raw = text.slice(range.start..offset).to_string();
    let query = query_raw.to_ascii_lowercase();
    let replacement = lsp_range(text, range.clone());

    let mut rows = blue::entries(score)
        .filter(|entry| entry.name.starts_with('<') == query.starts_with('<'))
        .filter(|entry| entry.name.to_ascii_lowercase().starts_with(&query))
        .map(|entry| entry.item(replacement))
        .collect::<Vec<_>>();

    if query.starts_with('<') {
        let mut seen: HashSet<String> = rows.iter().map(|row| row.label.clone()).collect();
        let mut widget_items: Vec<CompletionItem> = scope
            .widget_keys
            .iter()
            .filter_map(|wk| {
                let label = format!("<{}>", wk.key);
                if !label.to_ascii_lowercase().starts_with(&query) || !seen.insert(label.clone()) {
                    return None;
                }
                Some(CompletionItem {
                    label: label.clone(),
                    kind: Some(CompletionItemKind::CONSTANT),
                    detail: Some(wk.widget_kind.into()),
                    documentation: Some(Documentation::MarkupContent(markdown_content(format!(
                        "{}\n\n{} replacement key",
                        manual_help::inline_code(&label),
                        manual_help::escape_markdown(wk.widget_kind)
                    )))),
                    text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                        range: replacement,
                        new_text: label,
                    })),
                    ..Default::default()
                })
            })
            .collect();
        widget_items.sort_by(|a, b| {
            a.label
                .to_ascii_lowercase()
                .cmp(&b.label.to_ascii_lowercase())
                .then(a.label.cmp(&b.label))
        });
        rows.extend(widget_items);
        return rows;
    }

    if !score {
        let mut definitions = scope.definitions;
        definitions.extend(code_definitions(text));
        let variables = local_variables(text, range.start, &query_raw);
        rows.extend(items(text, offset, range, definitions));
        let local_items = variables
            .into_iter()
            .filter(|name| {
                !catalog.contains_exact(name) && !rows.iter().any(|row| &row.label == name)
            })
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

        if !query.is_empty() {
            rows.extend(catalog.prefix_matches(&query).iter().map(|entry| {
                let summary = entry.page.and_then(&cached_summary);
                CompletionItem {
                    label: entry.name.clone(),
                    kind: Some(CompletionItemKind::FUNCTION),
                    detail: opcode_detail(&entry.name, entry.category).map(str::to_owned),
                    documentation: Some(Documentation::MarkupContent(MarkupContent {
                        kind: MarkupKind::Markdown,
                        value: manual_help::format_generated_opcode_markdown(
                            entry,
                            summary.as_deref(),
                            None,
                            false,
                        ),
                    })),
                    text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                        range: replacement,
                        new_text: entry.name.clone(),
                    })),
                    ..Default::default()
                }
            }));
        }
    }
    rows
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
            documentation: Some(Documentation::MarkupContent(markdown_content(format!(
                "{}\n\n{}",
                manual_help::inline_code(&udo.name),
                manual_help::escape_markdown(&detail)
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

fn placeholder_char(ch: char) -> bool {
    !ch.is_whitespace() && !matches!(ch, '<' | '>' | ',' | ';' | '(' | ')' | '[' | ']')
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

    if let Some(range) = placeholder_range(text, anchor, score) {
        return Some(range);
    }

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
    if after_bracket || (start != end && text.char_at(start).is_some_and(|ch| ch.is_ascii_digit()))
    {
        return None;
    }
    Some(start..end)
}

fn placeholder_range(text: &Rope, anchor: usize, score: bool) -> Option<Range<usize>> {
    let prefix_bytes: usize = text
        .chars_at(anchor)
        .reversed()
        .take_while(|ch| placeholder_char(*ch))
        .map(char::len_utf8)
        .sum();
    let start = anchor - prefix_bytes;
    if text.chars_at(start).reversed().next() != Some('<') {
        return None;
    }
    let opening = start - 1;
    if comparison_operator(text, opening, score) {
        return None;
    }
    let suffix_bytes: usize = text
        .chars_at(anchor)
        .take_while(|ch| placeholder_char(*ch))
        .map(char::len_utf8)
        .sum();
    let end = anchor + suffix_bytes;
    let close = usize::from(text.char_at(end) == Some('>'));
    Some(opening..end + close)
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
