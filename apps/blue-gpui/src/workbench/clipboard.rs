//! Score clipboard payloads stay with their project window. Text editors
//! continue to own the platform clipboard and text selection.
use super::{
    Command, Playback, ProjectOperation, Timeline, Workbench, files,
    timeline::{ClipboardCommand, ScoreClipboardRequest},
};
use blue_data::project::SelectionEdit;
use gpui_kit::{Context, Entity, Window};

impl Workbench {
    pub(super) fn score_clipboard_command(
        &mut self,
        source: &Entity<Timeline>,
        command: &ClipboardCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !Self::owns_window(window, cx) || self.timeline.as_ref() != Some(source) {
            return;
        }
        if self.score_editor_draft(cx) || self.property_draft(cx) {
            self.settle_editor_drafts(window, cx);
            return;
        }
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let project = project.clone();
        let editor = project.read(cx);
        if !editor.can_set_range(cx)
            || !editor.transport().is_some_and(|t| {
                t.patch.document == command.document && t.patch.revision == command.revision
            })
        {
            return;
        }
        let Some(history) = editor.history() else {
            return;
        };
        let doc = history.document();
        use ScoreClipboardRequest::*;
        let mut copied = None;
        let edit = match &command.request {
            Copy | Cut | Delete => {
                if !matches!(command.request, Delete) {
                    match doc.copy_score_selection(&command.targets) {
                        Ok(contents) => copied = Some(contents),
                        Err(error) => {
                            files::alert(&error.to_string(), window, cx);
                            return;
                        }
                    }
                }
                if matches!(command.request, Copy) {
                    None
                } else {
                    Some(SelectionEdit::Remove {
                        targets: command.targets.clone(),
                    })
                }
            }
            Paste { layer, start } => {
                let Some(clipboard) = editor.score_clipboard() else {
                    return;
                };
                Some(SelectionEdit::Paste {
                    clipboard: clipboard.clone(),
                    layer: layer.clone(),
                    start: *start,
                })
            }
        };
        if let Some(edit) = edit {
            let operation = ProjectOperation::Selection(doc.selection_patch(edit));
            let action = if matches!(command.request, Cut) {
                Command::Operation(Box::new(operation), "Cut Score Objects")
            } else {
                operation.into()
            };
            if !self.run_project_command(action, window, cx)
                || project
                    .read(cx)
                    .history()
                    .is_none_or(|h| h.document().revision() == command.revision)
            {
                return;
            }
        }
        if let Some(contents) = copied {
            project.update(cx, |editor, cx| editor.set_score_clipboard(contents, cx));
        }
    }
}
