//! Project UDO selection and text drafts. Workbench owns publication and history.
mod view;

use super::ProjectEditor;
use crate::csound;
use blue_data::project::{ProjectOpcodePatch, ProjectOpcodeSnapshot, ProjectOpcodeState};
use gpui_kit::{
    component::input::{EditorState, Rope, TabSize},
    *,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OpcodeTab {
    Code,
    Comments,
}

pub(super) enum OpcodeEvent {
    Select {
        id: String,
        from: Box<OpcodeSelection>,
    },
    Changed,
}

pub(super) struct OpcodeSelection {
    host: AnyWindowHandle,
    document: String,
    revision: u32,
    epoch: u64,
    values: Option<[Rope; 2]>,
}

pub(super) struct OpcodePanel {
    project: Entity<ProjectEditor>,
    state: Option<ProjectOpcodeState>,
    buffers: Option<Buffers>,
    tab: OpcodeTab,
    table_focus: FocusHandle,
    table_scroll: ScrollHandle,
    // Invalidate queued selection across cancellation, rebasing and entity replacement.
    epoch: u64,
    reported_dirty: bool,
    _escape: Subscription,
}

struct Buffers {
    id: String,
    code: Entity<EditorState>,
    comments: Entity<EditorState>,
    _events: [Subscription; 2],
}

impl EventEmitter<OpcodeEvent> for OpcodePanel {}

impl OpcodePanel {
    pub(super) fn new(
        project: Entity<ProjectEditor>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = Self::load(&project, cx);
        let view = cx.weak_entity();
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key != "escape" || event.keystroke.modifiers != Modifiers::default()
            {
                return;
            }
            let Some(view) = view.upgrade() else { return };
            let panel = view.read(cx);
            if !panel.composing(cx)
                && panel.dirty(cx)
                && panel.editor().is_some_and(|editor| {
                    // The first Escape belongs to Kit when multiple carets are active.
                    editor.focus_handle(cx).is_focused(window)
                        && editor.read(cx).selections().len() == 1
                })
                && view.update(cx, |view, cx| view.cancel(window, cx))
            {
                cx.stop_propagation();
            }
        });
        Self {
            project,
            state,
            buffers: None,
            tab: OpcodeTab::Code,
            table_focus: cx.focus_handle().tab_stop(true),
            table_scroll: ScrollHandle::new(),
            epoch: 0,
            reported_dirty: false,
            _escape: escape,
        }
    }

    fn load(project: &Entity<ProjectEditor>, cx: &App) -> Option<ProjectOpcodeState> {
        project
            .read(cx)
            .history()?
            .document()
            .project_opcode_state()
    }

    fn revision(&self, cx: &App) -> Option<u32> {
        Some(self.project.read(cx).history()?.document().revision())
    }

    fn selected(&self) -> Option<&ProjectOpcodeSnapshot> {
        let id = self.selected_key()?;
        self.state.as_ref()?.opcodes.iter().find(|row| row.id == id)
    }

    pub(super) fn selected_key(&self) -> Option<&str> {
        Some(&self.buffers.as_ref()?.id)
    }

    pub(super) fn editor(&self) -> Option<Entity<EditorState>> {
        let buffers = self.buffers.as_ref()?;
        Some(match self.tab {
            OpcodeTab::Code => buffers.code.clone(),
            OpcodeTab::Comments => buffers.comments.clone(),
        })
    }

    pub(super) fn composing(&self, cx: &App) -> bool {
        self.buffers.as_ref().is_some_and(|buffers| {
            buffers.code.read(cx).is_composing() || buffers.comments.read(cx).is_composing()
        })
    }

    pub(super) fn dirty(&self, cx: &App) -> bool {
        self.composing(cx)
            || self
                .buffers
                .as_ref()
                .zip(self.selected())
                .is_some_and(|(b, original)| {
                    b.code.read(cx).text() != original.code.as_str()
                        || b.comments.read(cx).text() != original.comments.as_str()
                })
    }

    fn draft_values(&self, cx: &App) -> Option<[Rope; 2]> {
        let buffers = self.buffers.as_ref()?;
        Some([
            buffers.code.read(cx).text().clone(),
            buffers.comments.read(cx).text().clone(),
        ])
    }

    pub(super) fn request_select(
        &mut self,
        id: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(state) = self.state.as_ref() else {
            return false;
        };
        if self.composing(cx)
            || Some(id) == self.selected_key()
            || !state.opcodes.iter().any(|row| row.id == id)
            || Some(state.revision) != self.revision(cx)
        {
            return false;
        }
        cx.emit(OpcodeEvent::Select {
            id: id.to_owned(),
            from: Box::new(OpcodeSelection {
                host: window.window_handle(),
                document: state.document.clone(),
                revision: state.revision,
                epoch: self.epoch,
                values: self.draft_values(cx),
            }),
        });
        true
    }

    pub(super) fn accepts_selection(
        &self,
        id: &str,
        from: &OpcodeSelection,
        window: &Window,
        cx: &App,
    ) -> bool {
        window.window_handle() == from.host
            && self.epoch == from.epoch
            && !self.composing(cx)
            && from.values == self.draft_values(cx)
            && self.revision(cx) == Some(from.revision)
            && self.state.as_ref().is_some_and(|state| {
                state.document == from.document
                    && state.revision == from.revision
                    && state.opcodes.iter().any(|row| row.id == id)
            })
    }

    pub(super) fn select(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.dirty(cx) {
            return false;
        }
        self.refresh(window, cx);
        if self.selected_key() == Some(id) {
            return true;
        }
        let Some((index, item)) = self.state.as_ref().and_then(|state| {
            state
                .opcodes
                .iter()
                .enumerate()
                .find(|(_, row)| row.id == id)
        }) else {
            return false;
        };
        self.buffers = Some(Buffers::new(item, window, cx));
        self.table_scroll.scroll_to_item(index);
        window.focus(&self.table_focus, cx);
        self.epoch += 1;
        cx.notify();
        true
    }

    pub(super) fn set_tab(
        &mut self,
        tab: OpcodeTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.tab == tab || self.buffers.is_none() || self.composing(cx) {
            return false;
        }
        let transfer_focus = self
            .editor()
            .is_some_and(|editor| editor.focus_handle(cx).is_focused(window));
        self.tab = tab;
        self.epoch += 1;
        if transfer_focus && let Some(editor) = self.editor() {
            editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
        cx.notify();
        true
    }

    pub(super) fn prepare_draft(
        &self,
        cx: &App,
    ) -> Result<Option<ProjectOpcodePatch>, &'static str> {
        if self.composing(cx) {
            return Err("Finish composing text in UDOs first.");
        }
        let Some(patch) = self.text_patch(cx) else {
            return Ok(None);
        };
        if self.revision(cx) != Some(patch.revision) {
            return Err(
                "The selected UDO changed. Copy your pending text or press Escape to reload it.",
            );
        }
        Ok(Some(patch))
    }

    fn text_patch(&self, cx: &App) -> Option<ProjectOpcodePatch> {
        let state = self.state.as_ref()?;
        let buffers = self.buffers.as_ref()?;
        let original = self.selected()?;
        let code = buffers.code.read(cx);
        let comments = buffers.comments.read(cx);
        let code = (code.text() != original.code.as_str()).then(|| code.value().to_string());
        let comments =
            (comments.text() != original.comments.as_str()).then(|| comments.value().to_string());
        (code.is_some() || comments.is_some()).then(|| ProjectOpcodePatch {
            document: state.document.clone(),
            revision: state.revision,
            id: buffers.id.clone(),
            code,
            comments,
        })
    }

    pub(super) fn finish(
        &mut self,
        patch: &ProjectOpcodePatch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.composing(cx) || self.text_patch(cx).as_ref() != Some(patch) {
            return;
        }
        let state = Self::load(&self.project, cx);
        let applied = state.as_ref().is_some_and(|state| {
            state.document == patch.document
                && state.revision > patch.revision
                && state
                    .opcodes
                    .iter()
                    .find(|row| row.id == patch.id)
                    .is_some_and(|row| {
                        patch.code.as_ref().is_none_or(|code| code == &row.code)
                            && patch
                                .comments
                                .as_ref()
                                .is_none_or(|comments| comments == &row.comments)
                    })
        });
        if applied {
            self.rebase(state, true, window, cx);
            self.draft_changed(cx);
        }
    }

    pub(super) fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.dirty(cx) || self.composing(cx) {
            return false;
        }
        let state = Self::load(&self.project, cx);
        self.rebase(state, true, window, cx);
        self.draft_changed(cx);
        true
    }

    fn draft_changed(&mut self, cx: &mut Context<Self>) {
        let dirty = self.dirty(cx);
        if self.reported_dirty != dirty {
            self.reported_dirty = dirty;
            cx.emit(OpcodeEvent::Changed);
        }
    }

    #[cfg(test)]
    pub(super) fn projection_epoch(&self) -> u64 {
        self.epoch
    }

    pub(super) fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let revision = self.revision(cx);
        if self.state.as_ref().map(|state| state.revision) == revision || self.dirty(cx) {
            return;
        }
        // A panel stays with one project. Advance the stale-command guard on
        // unrelated edits without copying every body or disturbing the editor.
        if let (Some(state), Some(revision)) = (&mut self.state, revision)
            && state.revision < revision
            && state.revision >= self.project.read(cx).opcode_revision
        {
            state.revision = revision;
            return;
        }
        self.rebase(Self::load(&self.project, cx), false, window, cx);
    }

    fn rebase(
        &mut self,
        state: Option<ProjectOpcodeState>,
        clear_history: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state = state;
        if let Some((buffers, item)) = self.buffers.as_ref().zip(self.selected()) {
            for (buffer, value) in [
                (&buffers.code, &item.code),
                (&buffers.comments, &item.comments),
            ] {
                let unchanged = buffer.read(cx).text() == value.as_str();
                if clear_history || !unchanged {
                    buffer.update(cx, |buffer, cx| {
                        let selections = unchanged.then(|| buffer.selections());
                        buffer.set_value(value.clone(), window, cx);
                        if let Some(selections) = selections {
                            buffer.set_selections(selections, cx);
                        }
                    });
                }
            }
        } else {
            self.buffers = None;
        }
        self.epoch += 1;
        cx.notify();
    }
}

impl Buffers {
    fn new(
        item: &ProjectOpcodeSnapshot,
        window: &mut Window,
        cx: &mut Context<OpcodePanel>,
    ) -> Self {
        // Both use the multi-line editor, which keeps literal tabs and CRLF.
        let code = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(csound::LANGUAGE)
                .line_number(true)
                .soft_wrap(false)
                .tab_size(TabSize {
                    tab_size: 4,
                    hard_tabs: true,
                })
                .default_value(item.code.clone())
        });
        let comments = cx.new(|cx| {
            EditorState::new(window, cx)
                .line_number(false)
                .soft_wrap(true)
                .placeholder("Add comments about this UDO...")
                .default_value(item.comments.clone())
        });
        let events = [&code, &comments].map(|editor| {
            // Marked IME text and programmatic changes notify the entity even
            // when Kit does not emit InputEvent::Change.
            cx.observe(editor, |panel, source, cx| {
                if panel
                    .buffers
                    .as_ref()
                    .is_some_and(|b| source == b.code || source == b.comments)
                {
                    panel.draft_changed(cx);
                }
            })
        });
        Self {
            id: item.id.clone(),
            code,
            comments,
            _events: events,
        }
    }
}
