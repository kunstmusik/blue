//! Shared definitions use the project history. Only a detached user item
//! goes through the SQLite publisher.
use super::{
    Item, Origin, Pick, Workbench,
    draft::{Model, Submission},
    project_content,
};
use crate::workbench::{Playback, library_transfer, project_sounds::Change};
use blue_data::project::{ProjectOperation, Resource, SelectionEdit};
use gpui_kit::*;
use std::sync::Arc;

pub(super) fn model(resource: Resource) -> Option<Model> {
    (!resource.editor_fields().is_empty()).then(|| Model {
        node: None,
        resource: Arc::new(resource),
    })
}

impl Origin {
    pub(super) fn same_target(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::User { id, .. }, Self::User { id: b, .. }) => id == b,
            (
                Self::Project { document, id, .. },
                Self::Project {
                    document: d, id: b, ..
                },
            ) => document == d && id == b,
            _ => false,
        }
    }
}

pub(super) struct Save {
    request: u64,
    origin: Origin,
    values: Submission,
    xml: Option<String>,
}
impl EventEmitter<Save> for Item {}
impl Item {
    pub(super) fn definition_conflict(&mut self, cx: &mut Context<Self>) {
        self.notice=Some("The project definition changed or was removed. Copy your edits or Revert to discard them.".into());
        cx.notify();
    }
    pub(super) fn publish_definition(&mut self, reload: bool, cx: &mut Context<Self>) {
        if let Some(save) = self.prepare_definition(reload, cx) {
            cx.emit(save);
        }
    }

    pub(super) fn prepare_definition(
        &mut self,
        reload: bool,
        cx: &mut Context<Self>,
    ) -> Option<Save> {
        let (Some(content), Some(draft)) = (&self.content, &self.draft) else {
            return None;
        };
        let model = content.model.as_ref()?;
        let values = draft.submission(cx);
        let xml = if reload {
            None
        } else {
            let candidate = match &draft.roll {
                Some(roll) => roll.edited_xml(&values.fields),
                None => model.resource.edited_xml(&values.fields),
            };
            match candidate {
                Ok(xml) => Some(xml),
                Err(e) => {
                    self.notice = Some(e);
                    cx.notify();
                    return None;
                }
            }
        };
        Some(Save {
            request: self.request,
            origin: content.origin.clone(),
            values,
            xml,
        })
    }
    pub(in crate::workbench) fn pending_definition(
        &self,
        document: &str,
        id: &str,
        cx: &App,
    ) -> bool {
        let matches = |origin: &Origin| matches!(origin,Origin::Project{document:d,id:i,..} if document==d&&id==i);
        self.content.as_ref().is_some_and(|c| matches(&c.origin))
            && (self.dirty(cx) || self.draft.as_ref().is_some_and(|d| d.composing(cx)))
            || self.parked.iter().any(|p| matches(&p.content.origin))
    }
}

impl Workbench {
    pub(super) fn change_definition(
        &mut self,
        change: &Change,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let project = project.clone();
        let editor = project.read(cx);
        if !editor.can_set_range(cx)
            || !editor.transport().is_some_and(|t| {
                t.patch.document == change.document && t.patch.revision == change.revision
            })
        {
            return;
        }
        if let SelectionEdit::RemoveShared { id } = &change.edit
            && self
                .library_panels()
                .is_some_and(|p| p.item.read(cx).pending_definition(&change.document, id, cx))
        {
            crate::workbench::files::alert(
                "Save or revert the shared definition before removing it.",
                window,
                cx,
            );
            return;
        }
        let Some(history) = editor.history() else {
            return;
        };
        let operation =
            ProjectOperation::Selection(history.document().selection_patch(change.edit.clone()));
        if self.run_project_command(operation.into(), window, cx)
            && project
                .read(cx)
                .history()
                .is_some_and(|h| h.document().revision() != change.revision)
            && let Some(value) = &change.cut
        {
            library_transfer::copy(value.clone(), cx);
        }
    }

    pub(super) fn save_definition(
        &mut self,
        item: &Entity<Item>,
        event: &Save,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(panels) = self.library_panels() else {
            return;
        };
        let panel = panels.item_id;
        if panels.item != *item {
            return;
        }
        let current = item.read(cx);
        let Some(draft) = &current.draft else { return };
        let index = draft.index;
        let Some(content) = &current.content else {
            return;
        };
        if current.request != event.request
            || content.origin != event.origin
            || draft.composing(cx)
            || draft.submission(cx) != event.values
        {
            return;
        }
        let Origin::Project {
            document,
            id,
            revision,
        } = &event.origin
        else {
            return;
        };
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let project = project.clone();
        let editor = project.read(cx);
        let doc = editor.history().map(|h| h.document()).filter(|_| {
            editor
                .transport()
                .is_some_and(|t| t.patch.document == *document)
        });
        if let Some(xml) = &event.xml {
            let Some(doc) = doc.filter(|doc| {
                doc.revision() == *revision
                    && doc.project_sound_object_xml(id).as_deref() == Some(content.xml.as_str())
            }) else {
                item.update(cx, |i, cx| i.definition_conflict(cx));
                return;
            };
            let op =
                ProjectOperation::Selection(doc.selection_patch(SelectionEdit::ReplaceShared {
                    id: id.clone(),
                    xml: xml.clone(),
                }));
            if !self.library_fields_ready(window, cx) {
                return;
            }
            if !project.read(cx).can_set_range(cx) {
                crate::workbench::files::alert(
                    "Finish editing the pending project text before saving a shared definition. Your library edits are still open.",
                    window,
                    cx,
                );
                return;
            }
            if !self.run_project_command(op.into(), window, cx) {
                return;
            }
        }
        let editor = project.read(cx);
        let latest = editor.history().and_then(|h| {
            project_content(
                editor,
                &Pick {
                    document: document.clone(),
                    id: id.clone(),
                    revision: h.document().revision(),
                },
            )
        });
        self.in_panel_window(panel, window, cx, |window, cx| {
            item.update(cx, |item, cx| {
                item.notice = None;
                if let Some(next) = latest {
                    item.mount(next, Vec::new(), index, window, cx);
                } else {
                    item.clear(cx)
                }
            })
        });
    }
}
