//! A private opcode address belongs to the resource kept by Content. Only
//! text and selection travel across frames, never editor handles or history.
use super::{Item, LibraryType, style_value};
use crate::csound::{self, completion};
use blue_data::project::{ResourceOpcode, ResourceOpcodeEdit};
use gpui_kit::{
    component::{highlighter::LanguageRegistry, input::EditorState},
    *,
};

pub(in crate::workbench::library_item) struct Private {
    pub scroll: ScrollHandle,
    pub viewport: ScrollHandle,
    pub rows: Vec<Row>,
    pub selected: usize,
    pub comments: bool,
}

pub(in crate::workbench::library_item) struct Row {
    pub target: ResourceOpcode,
    pub readonly: Option<String>,
    pub code: Entity<EditorState>,
    pub comments: Entity<EditorState>,
}

#[derive(Default, PartialEq)]
pub(super) struct Snapshot {
    selected: usize,
    comments: bool,
    changes: Vec<(usize, String, String)>,
}

impl Row {
    fn dirty(&self, cx: &App) -> bool {
        // An unsupported legacy declaration is retained verbatim. Even
        // presentation-only normalization must never enter its submission.
        if self.readonly.is_some() {
            return false;
        }
        let base = self.target.definition();
        self.code.read(cx).text() != base.code.as_str()
            || self.comments.read(cx).text() != base.comments.as_str()
    }
}

impl Private {
    pub(super) fn new(
        targets: Vec<ResourceOpcode>,
        snapshot: Snapshot,
        subscriptions: &mut Vec<Subscription>,
        window: &mut Window,
        cx: &mut Context<Item>,
    ) -> Self {
        let mut changes = snapshot.changes.into_iter().peekable();
        let rows = targets
            .into_iter()
            .map(|target| {
                let base = target.definition();
                let readonly = base.validate().err().map(|error| {
                    format!("Read-only UDO. {error} The original declaration will be preserved.")
                });
                let (code, comments) = changes
                    .next_if(|change| change.0 == target.index())
                    .map(|(_, code, comments)| (code, comments))
                    .unwrap_or_else(|| (base.code.clone(), base.comments.clone()));
                let item = cx.weak_entity();
                let code = cx.new(|cx| {
                    let mut editor = EditorState::new(window, cx)
                        .line_number(true)
                        .soft_wrap(false)
                        .default_value(code);
                    if LanguageRegistry::singleton()
                        .language(csound::LANGUAGE)
                        .is_some()
                    {
                        editor = editor.language(csound::LANGUAGE);
                    }
                    if readonly.is_some() {
                        return editor;
                    }
                    let source = cx.entity_id();
                    completion::install(&mut editor, cx.weak_entity(), move |window, cx| {
                        item.upgrade()?
                            .read(cx)
                            .udo_completion_scope(source, window, cx)
                            .map(completion::Scope::definitions_only)
                    });
                    editor
                });
                let comments = cx.new(|cx| {
                    EditorState::new(window, cx)
                        .line_number(true)
                        .soft_wrap(true)
                        .default_value(comments)
                });
                for editor in [&code, &comments] {
                    subscriptions.push(cx.observe(editor, |_, _, cx| cx.notify()));
                }
                Row {
                    readonly,
                    target,
                    code,
                    comments,
                }
            })
            .collect();
        let scroll = ScrollHandle::new();
        scroll.scroll_to_item(snapshot.selected);
        Self {
            scroll,
            viewport: ScrollHandle::new(),
            rows,
            selected: snapshot.selected,
            comments: snapshot.comments,
        }
    }

    pub fn editor(&self) -> Option<&Entity<EditorState>> {
        let row = self.rows.get(self.selected)?;
        Some(if self.comments {
            &row.comments
        } else {
            &row.code
        })
    }

    pub(super) fn composition_focus(&self, cx: &App) -> Option<FocusHandle> {
        self.rows
            .iter()
            .flat_map(|row| [&row.code, &row.comments])
            .find(|input| input.read(cx).is_composing())
            .map(|input| input.focus_handle(cx))
    }

    pub(super) fn dirty(&self, cx: &App) -> bool {
        self.rows.iter().any(|row| row.dirty(cx))
    }

    pub(super) fn snapshot(&self, cx: &App) -> Snapshot {
        Snapshot {
            selected: self.selected,
            comments: self.comments,
            changes: self
                .rows
                .iter()
                .filter(|row| row.dirty(cx))
                .map(|row| {
                    (
                        row.target.index(),
                        row.code.read(cx).value().to_string(),
                        row.comments.read(cx).value().to_string(),
                    )
                })
                .collect(),
        }
    }

    pub(super) fn edits(&self, snapshot: &Snapshot) -> Vec<ResourceOpcodeEdit> {
        snapshot
            .changes
            .iter()
            .map(|(index, code, comments)| ResourceOpcodeEdit {
                target: self.rows[*index].target.clone(),
                code: code.clone(),
                comments: comments.clone(),
            })
            .collect()
    }

    pub(super) fn scope(&self, kind: LibraryType) -> Vec<completion::Definition> {
        let source = match kind {
            LibraryType::Effect => completion::Source::Effect,
            _ => completion::Source::Instrument,
        };
        self.rows
            .iter()
            .filter_map(|row| {
                let d = row.target.definition();
                completion::Definition::new(
                    &d.name,
                    style_value(d.style),
                    &d.inputs,
                    &d.out_types,
                    source,
                )
            })
            .collect()
    }
}
