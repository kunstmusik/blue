//! Project-wide Csound buffers share the owning draft revision with the
//! title, score, and instrument. A pane owns its own editor entity.
use super::code_editor;
use crate::{
    csound::completion::{self, Cache, Scope},
    project::ProjectEditor,
};
use blue_data::project::{ProjectCodeField, ProjectCodePatch, ProjectDocument, ProjectPatch};
use gpui_kit::{
    App, AppContext, Entity, Focusable, WeakEntity, Window,
    component::input::{EditorState, Rope},
};

const FIELDS: [ProjectCodeField; 3] = [
    ProjectCodeField::Tables,
    ProjectCodeField::GlobalOrchestra,
    ProjectCodeField::GlobalScore,
];

struct Buffer {
    field: ProjectCodeField,
    original: String,
    input: Entity<EditorState>,
}

pub(super) struct CodeDraft([Buffer; FIELDS.len()]);

impl CodeDraft {
    pub(super) fn new(
        previous: Option<&Self>,
        document: &ProjectDocument,
        owner: WeakEntity<ProjectEditor>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        Self(FIELDS.map(|field| {
            let original = document
                .project_code(field)
                .expect("an editable project has all three project code fields");
            let input = previous
                .map(|old| &old.0[field_index(field)])
                .filter(|buffer| buffer.input.read(cx).text() == original)
                .map(|buffer| {
                    if buffer.original != original {
                        super::reset_published_history(&buffer.input, original, window, cx);
                    }
                    buffer.input.clone()
                })
                .unwrap_or_else(|| {
                    let owner = owner.clone();
                    cx.new(|cx| {
                        let mut editor = code_editor(window, cx)
                            .soft_wrap(true)
                            .undo_group_interval(std::time::Duration::from_millis(500));
                        match field {
                            ProjectCodeField::Tables => {}
                            ProjectCodeField::GlobalOrchestra => {
                                editor = editor.placeholder("Enter global orchestra code");
                                let cache = Cache::default();
                                let source = cx.entity_id();
                                completion::install(&mut editor, cx.weak_entity(), move |_, cx| {
                                    let owner = owner.upgrade()?;
                                    let project = owner.read(cx);
                                    if project.project_code_editor(field)?.entity_id() != source {
                                        return None;
                                    }
                                    let document = project.history()?.document();
                                    Some(cache.get(document.revision(), || {
                                        Scope::definitions_only(completion::project(document))
                                    }))
                                });
                            }
                            ProjectCodeField::GlobalScore => {
                                editor = editor.placeholder("Enter global score code");
                                let source = cx.entity_id();
                                completion::install_score(
                                    &mut editor,
                                    cx.weak_entity(),
                                    move |_, cx| {
                                        let owner = owner.upgrade()?;
                                        let project = owner.read(cx);
                                        (project.project_code_editor(field)?.entity_id() == source)
                                            .then(Vec::new)
                                    },
                                );
                            }
                        }
                        editor.default_value(original.to_owned())
                    })
                });
            Buffer {
                field,
                original: original.to_owned(),
                input,
            }
        }))
    }

    pub(super) fn editor(&self, field: ProjectCodeField) -> &Entity<EditorState> {
        &self.0[field_index(field)].input
    }

    pub(super) fn editors(&self) -> impl Iterator<Item = &Entity<EditorState>> {
        self.0.iter().map(|buffer| &buffer.input)
    }

    pub(super) fn values(&self, cx: &App) -> [Rope; FIELDS.len()] {
        FIELDS.map(|field| self.editor(field).read(cx).text().clone())
    }

    pub(super) fn pending(&self, cx: &App) -> bool {
        self.0
            .iter()
            .any(|buffer| buffer.input.read(cx).text() != buffer.original.as_str())
    }

    pub(super) fn changes(&self, base: &ProjectPatch, cx: &App) -> Vec<ProjectCodePatch> {
        self.0
            .iter()
            .filter_map(|buffer| {
                let text = buffer.input.read(cx).text();
                (text != buffer.original.as_str()).then(|| ProjectCodePatch {
                    document: base.document.clone(),
                    revision: base.revision,
                    field: buffer.field,
                    text: text.to_string(),
                })
            })
            .collect()
    }

    pub(super) fn focus_replacement<'a>(
        &self,
        next: &'a Self,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<&'a Entity<EditorState>> {
        FIELDS.into_iter().find_map(|field| {
            let old = self.editor(field);
            let new = next.editor(field);
            (old.focus_handle(cx).is_focused(window) && old != new).then(|| {
                old.update(cx, |editor, cx| editor.dismiss_lsp_overlays(cx));
                new
            })
        })
    }
}

fn field_index(field: ProjectCodeField) -> usize {
    match field {
        ProjectCodeField::Tables => 0,
        ProjectCodeField::GlobalOrchestra => 1,
        ProjectCodeField::GlobalScore => 2,
    }
}
