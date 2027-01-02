//! Shared UDO selection and text drafts for project, instrument and effect editors.
mod commands;
mod files;
mod transfer;
pub(super) use transfer::Clipboard;
mod preview;
mod split;
mod view;

pub(super) use commands::OpcodeCommand;

use super::ProjectEditor;
use crate::{
    csound::{
        self,
        completion::{self, Cache, Definition, Scope, Source},
    },
    project::InstrumentTab,
};
use blue_data::project::{
    ProjectOpcodeDefinitionPatch, ProjectOpcodeEdit, ProjectOpcodeSnapshot, ProjectOpcodeState,
};
use gpui_kit::{
    base::input::{InputBaseState, InputModeKind},
    component::input::{EditorState, InputEvent, Rope, TabSize, TextareaState},
    *,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OpcodeTab {
    Code,
    Comments,
}

#[derive(Clone, Copy)]
pub(super) enum OpcodeField {
    Name,
    OutTypes,
    Inputs,
}

pub(super) enum OpcodeEvent {
    Select {
        rows: OpcodeRows,
        from: Box<OpcodeSelection>,
    },
    Command {
        action: OpcodeCommand,
        from: Box<OpcodeSelection>,
    },
    Commit {
        from: Box<OpcodeSelection>,
    },
    Changed,
    Typing(FocusHandle),
    ContinueTyping(Box<OpcodeSelection>),
}

#[derive(Clone)]
pub(super) struct OpcodeSelection {
    clipboard_generation: u64,
    host: AnyWindowHandle,
    root: EntityId,
    document: String,
    revision: u32,
    epoch: u64,
    owner: OpcodeOwner,
    selected: OpcodeRows,
    values: Option<[Rope; 5]>,
}

impl OpcodeSelection {
    pub(super) fn same_revision(&self, other: &Self) -> bool {
        self.revision == other.revision
    }

    fn same_list(&self, other: &Self) -> bool {
        self.same_document(other) && self.same_revision(other) && self.owner == other.owner
    }

    fn same_document(&self, other: &Self) -> bool {
        self.document == other.document
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(in crate::workbench) struct OpcodeRows {
    ids: Vec<String>,
    anchor: Option<String>,
}

impl OpcodeRows {
    fn single(id: &str) -> Self {
        Self {
            ids: vec![id.into()],
            anchor: Some(id.into()),
        }
    }

    fn single_key(&self) -> Option<&str> {
        match self.ids.as_slice() {
            [id] => Some(id),
            _ => None,
        }
    }

    pub(in crate::workbench) fn contains(&self, id: &str) -> bool {
        self.ids.iter().any(|selected| selected == id)
    }

    fn retain(&mut self, state: Option<&ProjectOpcodeState>) {
        let Some(state) = state else {
            *self = Self::default();
            return;
        };
        let exists = |id: &str| state.opcodes.iter().any(|row| row.id == id);
        self.ids.retain(|id| exists(id));
        if self.anchor.as_deref().is_some_and(|id| !exists(id)) {
            self.anchor = self.ids.first().cloned();
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
enum OpcodeOwner {
    Project,
    Instrument(Option<String>),
    Machine {
        target: String,
        host: AnyWindowHandle,
        root: EntityId,
        active: Rc<Cell<bool>>,
    },
    Effect {
        draft: EntityId,
        host: AnyWindowHandle,
        root: EntityId,
        open: Rc<Cell<bool>>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EffectTab {
    Hidden,
    Visible,
    Stale,
}

pub(super) struct OpcodePanel {
    project: Entity<ProjectEditor>,
    owner: OpcodeOwner,
    /// The Track instrument shown, in place of the Orchestra's selection.
    track: Option<String>,
    effect_tab: EffectTab,
    state: Option<ProjectOpcodeState>,
    buffers: Option<Buffers>,
    rows: OpcodeRows,
    tab: OpcodeTab,
    table_focus: FocusHandle,
    table_scroll: ScrollHandle,
    split: split::Split,
    preview: Option<preview::Preview>,
    global_completions: Cache,
    // Invalidate queued selection across cancellation, rebasing and entity replacement.
    epoch: u64,
    reported_dirty: bool,
    pub(super) typing: Option<Task<()>>,
    _keys: Subscription,
}

struct Buffers {
    id: String,
    code: Entity<EditorState>,
    comments: Entity<EditorState>,
    signature: [Entity<TextareaState>; 3],
    _events: [(Subscription, Subscription); 5],
}

impl EventEmitter<OpcodeEvent> for OpcodePanel {}

impl OpcodePanel {
    pub(super) fn new(
        project: Entity<ProjectEditor>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let state = Self::load(project.read(cx), &OpcodeOwner::Project);
        Self::with_owner(project, OpcodeOwner::Project, state, cx)
    }

    pub(super) fn new_instrument(
        project: Entity<ProjectEditor>,
        track: Option<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        let shown = Self::shown_instrument(project.read(cx), track.as_deref());
        let owner = OpcodeOwner::Instrument(shown.map(str::to_owned));
        let state = Self::load(project.read(cx), &owner);
        let mut panel = Self::with_owner(project, owner, state, cx);
        panel.track = track;
        panel
    }

    pub(in crate::workbench) fn reset_split(&mut self, cx: &mut Context<Self>) {
        self.split.reset();
        cx.notify();
    }

    pub(in crate::workbench) fn new_machine(
        project: Entity<ProjectEditor>,
        target: String,
        host: AnyWindowHandle,
        root: EntityId,
        active: Rc<Cell<bool>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let owner = OpcodeOwner::Machine {
            target,
            host,
            root,
            active,
        };
        let state = Self::load(project.read(cx), &owner);
        Self::with_owner(project, owner, state, cx)
    }

    pub(super) fn new_effect(
        project: Entity<ProjectEditor>,
        state: ProjectOpcodeState,
        draft: EntityId,
        host: AnyWindowHandle,
        root: EntityId,
        open: Rc<Cell<bool>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let owner = OpcodeOwner::Effect {
            draft,
            host,
            root,
            open,
        };
        Self::with_owner(project, owner, Some(state), cx)
    }

    fn with_owner(
        project: Entity<ProjectEditor>,
        owner: OpcodeOwner,
        state: Option<ProjectOpcodeState>,
        cx: &mut Context<Self>,
    ) -> Self {
        let view = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            let key = event.keystroke.key.as_str();
            if !matches!(key, "escape" | "enter")
                || event.keystroke.modifiers != Modifiers::default()
            {
                return;
            }
            let Some(view) = view.upgrade() else { return };
            let panel = view.read(cx);
            if panel.composing(cx)
                || !panel.owns_window(window, cx)
                || (panel.is_effect() && (!panel.owner_is_current(cx) || panel.preview_visible()))
                || (key == "escape"
                    && panel.editor().is_some_and(|editor| {
                        editor.focus_handle(cx).is_focused(window)
                            && editor.read(cx).completion_menu_state().open
                    }))
            {
                return;
            }
            let signature_focused = panel.signature_focused(window, cx);
            // The first Escape belongs to Kit when multiple carets are active.
            let body_focused = panel.editor().is_some_and(|editor| {
                editor.focus_handle(cx).is_focused(window)
                    && editor.read(cx).selections().len() == 1
            });
            match key {
                "escape" if signature_focused || body_focused => {
                    if view.update(cx, |view, cx| view.cancel(window, cx)) {
                        cx.stop_propagation();
                    }
                }
                "enter" if signature_focused => {
                    view.update(cx, |view, cx| view.request_commit(window, cx));
                    cx.stop_propagation();
                }
                _ => {}
            }
        });
        Self {
            project,
            owner,
            track: None,
            effect_tab: EffectTab::Hidden,
            state,
            buffers: None,
            rows: OpcodeRows::default(),
            tab: OpcodeTab::Code,
            table_focus: cx.focus_handle().tab_stop(true),
            table_scroll: ScrollHandle::new(),
            split: split::Split::new(cx),
            preview: None,
            global_completions: Cache::default(),
            epoch: 0,
            reported_dirty: false,
            typing: None,
            _keys: keys,
        }
    }

    pub(super) fn document<'a>(
        &self,
        cx: &'a App,
    ) -> Option<&'a blue_data::project::ProjectDocument> {
        Some(self.project.read(cx).history()?.document())
    }

    fn load(project: &ProjectEditor, owner: &OpcodeOwner) -> Option<ProjectOpcodeState> {
        let document = project.history()?.document();
        match owner {
            OpcodeOwner::Project => document.project_opcode_state(),
            OpcodeOwner::Instrument(Some(target)) => document.instrument_opcode_state(target).ok(),
            OpcodeOwner::Machine { target, .. } => document.machine_opcode_state(target).ok(),
            OpcodeOwner::Instrument(None) | OpcodeOwner::Effect { .. } => None,
        }
    }

    fn shown_instrument<'a>(project: &'a ProjectEditor, track: Option<&'a str>) -> Option<&'a str> {
        let target = track.or(project.selected_instrument())?;
        project.editor_of(target, InstrumentTab::Body)?;
        Some(target)
    }

    /// The owner whose values are loaded, including a retained stale draft.
    pub(super) fn instrument_target(&self) -> Option<&str> {
        match &self.owner {
            OpcodeOwner::Instrument(target) => target.as_deref(),
            OpcodeOwner::Project | OpcodeOwner::Machine { .. } | OpcodeOwner::Effect { .. } => None,
        }
    }

    fn owner_is_current(&self, cx: &App) -> bool {
        match &self.owner {
            OpcodeOwner::Project => true,
            OpcodeOwner::Instrument(target) => {
                target.as_deref()
                    == Self::shown_instrument(self.project.read(cx), self.track.as_deref())
            }
            OpcodeOwner::Machine { target, active, .. } => {
                active.get()
                    && self
                        .project
                        .read(cx)
                        .inspected_machine()
                        .is_some_and(|binding| {
                            binding.target == *target && binding.sound.edit_enabled
                        })
            }
            OpcodeOwner::Effect { open, .. } => open.get(),
        }
    }

    pub(super) fn retaining_draft(&self, cx: &App) -> bool {
        !self.is_effect() && !self.owner_is_current(cx) && self.dirty(cx)
    }

    fn accepts_editor_commands(&self, cx: &App) -> bool {
        self.owner_is_current(cx)
            && match self.owner {
                OpcodeOwner::Project => true,
                OpcodeOwner::Instrument(ref target) => target.as_deref().is_some_and(|target| {
                    self.project.read(cx).tab_of(target) == InstrumentTab::Udo
                }),
                OpcodeOwner::Machine { .. } => !self.preview_visible(),
                OpcodeOwner::Effect { .. } => {
                    self.effect_tab == EffectTab::Visible && !self.preview_visible()
                }
            }
    }

    fn is_effect(&self) -> bool {
        matches!(self.owner, OpcodeOwner::Effect { .. })
    }

    fn owns_window(&self, window: &Window, cx: &App) -> bool {
        match &self.owner {
            OpcodeOwner::Machine { host, root, .. } | OpcodeOwner::Effect { host, root, .. } => {
                *host == window.window_handle()
                    && Some(*root) == crate::window_content_id(window, cx)
            }
            _ => true,
        }
    }

    pub(super) fn resume_machine(&mut self, window: &Window, cx: &mut Context<Self>) {
        if let OpcodeOwner::Machine {
            host, root, active, ..
        } = &mut self.owner
            && let Some(current) = crate::window_content_id(window, cx)
        {
            *host = window.window_handle();
            *root = current;
            active.set(true);
            cx.notify();
        }
    }

    pub(super) fn set_effect_tab(
        &mut self,
        active: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let next = if active {
            EffectTab::Visible
        } else {
            EffectTab::Hidden
        };
        if self.effect_tab == next || self.effect_tab == EffectTab::Stale {
            return;
        }
        self.effect_tab = next;
        self.deactivate(cx);
        if !active {
            self.dismiss_preview(window, cx);
        }
        cx.notify();
    }

    pub(super) fn invalidate_effect(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.effect_tab != EffectTab::Stale {
            self.effect_tab = EffectTab::Stale;
            self.deactivate(cx);
            self.dismiss_preview(window, cx);
            cx.notify();
        }
    }

    pub(super) fn keeps_escape(&self, window: &Window, cx: &App) -> bool {
        self.preview_visible()
            || self.editor().is_some_and(|editor| {
                editor.focus_handle(cx).is_focused(window)
                    && (editor.read(cx).selections().len() > 1
                        || editor.read(cx).completion_menu_state().open)
            })
    }

    pub(super) fn effect_completion_scope(
        &self,
        window: &Window,
        cx: &App,
    ) -> Option<Vec<Definition>> {
        if !self.is_effect()
            || self.effect_tab == EffectTab::Stale
            || !self.owner_is_current(cx)
            || !self.owns_window(window, cx)
            || self.preview_visible()
        {
            return None;
        }
        self.completion_scope(cx)
    }

    fn completion_scope(&self, cx: &App) -> Option<Vec<Definition>> {
        let state = self.state.as_ref()?;
        if Some(state.revision) != self.revision(cx) {
            return None;
        }
        let source = match self.owner {
            OpcodeOwner::Project => Source::Project,
            OpcodeOwner::Instrument(_) | OpcodeOwner::Machine { .. } => Source::Instrument,
            OpcodeOwner::Effect { .. } => Source::Effect,
        };
        let mut definitions: Vec<_> = state
            .opcodes
            .iter()
            .filter_map(|row| {
                if let Some(buffers) = self.buffers.as_ref().filter(|buffer| buffer.id == row.id) {
                    // The provider runs while the code editor is borrowed. Only
                    // read the other three inputs, whose drafts replace this row.
                    let [name, outputs, inputs] = buffers
                        .signature
                        .each_ref()
                        .map(|input| input.read(cx).text().to_string());
                    Definition::new(&name, row.style, &inputs, &outputs, source)
                } else {
                    Definition::snapshot(row, source)
                }
            })
            .collect();
        if source != Source::Project {
            let document = self.project.read(cx).history()?.document();
            definitions.extend(
                self.global_completions
                    .get(document.revision(), || {
                        Scope::definitions_only(completion::project(document))
                    })
                    .definitions,
            );
        }
        Some(definitions)
    }

    fn dismiss_completions(&self, cx: &mut App) {
        if let Some(buffers) = &self.buffers {
            buffers
                .code
                .update(cx, |editor, cx| editor.dismiss_lsp_overlays(cx));
        }
    }

    fn revision(&self, cx: &App) -> Option<u32> {
        if self.is_effect() {
            return self.state.as_ref().map(|state| state.revision);
        }
        Some(self.project.read(cx).history()?.document().revision())
    }

    fn selected(&self) -> Option<&ProjectOpcodeSnapshot> {
        let id = self.selected_key()?;
        self.state.as_ref()?.opcodes.iter().find(|row| row.id == id)
    }

    pub(super) fn selected_key(&self) -> Option<&str> {
        self.rows.single_key()
    }

    pub(in crate::workbench) fn selected_rows(&self) -> &OpcodeRows {
        &self.rows
    }

    pub(in crate::workbench) fn reset_group_anchor(&mut self, cx: &mut Context<Self>) {
        let first = self
            .state
            .as_ref()
            .and_then(|state| state.opcodes.iter().find(|row| self.rows.contains(&row.id)));
        self.rows.anchor = first.map(|row| row.id.clone());
        self.epoch += 1;
        cx.notify();
    }

    pub(super) fn editor(&self) -> Option<Entity<EditorState>> {
        let buffers = self.buffers.as_ref()?;
        Some(match self.tab {
            OpcodeTab::Code => buffers.code.clone(),
            OpcodeTab::Comments => buffers.comments.clone(),
        })
    }

    pub(super) fn signature_input(&self, field: OpcodeField) -> Option<Entity<TextareaState>> {
        Some(self.buffers.as_ref()?.signature[field as usize].clone())
    }

    fn signature_focused(&self, window: &Window, cx: &App) -> bool {
        self.buffers.as_ref().is_some_and(|buffers| {
            buffers
                .signature
                .iter()
                .any(|input| input.focus_handle(cx).is_focused(window))
        })
    }

    pub(super) fn composing(&self, cx: &App) -> bool {
        self.buffers.as_ref().is_some_and(|buffers| {
            buffers.code.read(cx).is_composing()
                || buffers.comments.read(cx).is_composing()
                || buffers
                    .signature
                    .iter()
                    .any(|input| input.read(cx).is_composing())
        })
    }

    pub(super) fn dirty(&self, cx: &App) -> bool {
        self.composing(cx)
            || self
                .buffers
                .as_ref()
                .zip(self.selected())
                .is_some_and(|(buffers, row)| {
                    buffers
                        .values(cx)
                        .into_iter()
                        .zip(canonical_values(row))
                        .any(|(draft, committed)| draft != committed)
                })
    }

    fn draft_values(&self, cx: &App) -> Option<[Rope; 5]> {
        Some(self.buffers.as_ref()?.values(cx).map(Clone::clone))
    }

    pub(super) fn command_scope(&self, window: &Window, cx: &App) -> Option<OpcodeSelection> {
        let state = self.state.as_ref()?;
        if !self.accepts_editor_commands(cx)
            || !self.owns_window(window, cx)
            || self.composing(cx)
            || Some(state.revision) != self.revision(cx)
        {
            return None;
        }
        Some(OpcodeSelection {
            clipboard_generation: super::library_transfer::generation(cx),
            host: window.window_handle(),
            root: crate::window_content_id(window, cx)?,
            document: state.document.clone(),
            revision: state.revision,
            epoch: self.epoch,
            owner: self.owner.clone(),
            selected: self.rows.clone(),
            values: self.draft_values(cx),
        })
    }

    pub(super) fn accepts_scope(&self, from: &OpcodeSelection, window: &Window, cx: &App) -> bool {
        // Delayed menu and confirmation events belong to their original
        // owner, tab activation, window root, revision and exact draft.
        window.window_handle() == from.host
            && crate::window_content_id(window, cx) == Some(from.root)
            && self.owns_window(window, cx)
            && self.epoch == from.epoch
            && self.owner == from.owner
            && self.accepts_editor_commands(cx)
            && self.rows == from.selected
            && !self.composing(cx)
            && from.values == self.draft_values(cx)
            && self.revision(cx) == Some(from.revision)
            && self.state.as_ref().is_some_and(|state| {
                state.document == from.document && state.revision == from.revision
            })
    }

    pub(super) fn request_select(
        &mut self,
        id: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.request_row_selection(id, false, false, window, cx)
    }

    fn request_row_selection(
        &self,
        id: &str,
        toggle: bool,
        range: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(from) = self.command_scope(window, cx) else {
            return false;
        };
        let Some(state) = &self.state else {
            return false;
        };
        let Some(index) = state.opcodes.iter().position(|row| row.id == id) else {
            return false;
        };
        let rows = if range {
            let anchor = self
                .rows
                .anchor
                .as_ref()
                .or(self.rows.ids.first())
                .map_or(id, String::as_str);
            let anchor_index = state
                .opcodes
                .iter()
                .position(|row| row.id == anchor)
                .unwrap_or(index);
            let ids = state.opcodes[anchor_index.min(index)..=anchor_index.max(index)]
                .iter()
                .map(|row| row.id.clone())
                .collect();
            OpcodeRows {
                ids,
                anchor: Some(anchor.into()),
            }
        } else if toggle {
            let ids = state
                .opcodes
                .iter()
                .filter(|row| self.rows.ids.contains(&row.id) != (row.id == id))
                .map(|row| row.id.clone())
                .collect();
            OpcodeRows {
                ids,
                anchor: Some(id.into()),
            }
        } else {
            OpcodeRows::single(id)
        };
        if rows == self.rows {
            return false;
        }
        cx.emit(OpcodeEvent::Select {
            rows,
            from: Box::new(from),
        });
        true
    }

    pub(super) fn accepts_selection(
        &self,
        rows: &OpcodeRows,
        from: &OpcodeSelection,
        window: &Window,
        cx: &App,
    ) -> bool {
        self.accepts_scope(from, window, cx)
            && self.state.as_ref().is_some_and(|state| {
                rows.ids
                    .iter()
                    .chain(rows.anchor.iter())
                    .all(|id| state.opcodes.iter().any(|row| row.id == *id))
            })
    }

    fn request_commit(&self, window: &Window, cx: &mut Context<Self>) {
        if self.dirty(cx)
            && let Some(from) = self.command_scope(window, cx)
        {
            cx.emit(OpcodeEvent::Commit {
                from: Box::new(from),
            });
        }
    }

    pub(super) fn accepts_commit(&self, from: &OpcodeSelection, window: &Window, cx: &App) -> bool {
        self.accepts_scope(from, window, cx) && self.signature_focused(window, cx) && self.dirty(cx)
    }

    pub(super) fn select(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.select_rows(&OpcodeRows::single(id), window, cx)
    }

    pub(in crate::workbench) fn select_rows(
        &mut self,
        rows: &OpcodeRows,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.dirty(cx) {
            return false;
        }
        self.refresh(window, cx);
        let Some(state) = self.state.as_ref() else {
            return false;
        };
        let mut rows = rows.clone();
        rows.retain(Some(state));
        if let Some(anchor) = rows.anchor.as_ref()
            && let Some(index) = state.opcodes.iter().position(|row| row.id == *anchor)
        {
            self.table_scroll.scroll_to_item(index);
        }
        if self.rows != rows {
            self.typing.take();
            self.dismiss_completions(cx);
            self.dismiss_preview(window, cx);
            self.rows = rows;
            self.buffers = self.selected().map(|item| Buffers::new(item, window, cx));
            self.epoch += 1;
        }
        window.focus(&self.table_focus, cx);
        cx.notify();
        true
    }

    pub(in crate::workbench) fn select_edited_range(
        &mut self,
        first: usize,
        count: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(state) = &self.state else {
            return;
        };
        let ids: Vec<_> = state
            .opcodes
            .iter()
            .skip(first)
            .take(count.max(1))
            .map(|row| row.id.clone())
            .collect();
        if !ids.is_empty() {
            let anchor = ids.first().cloned();
            self.select_rows(&OpcodeRows { ids, anchor }, window, cx);
        }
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
        self.dismiss_completions(cx);
        self.tab = tab;
        self.epoch += 1;
        if transfer_focus && let Some(editor) = self.editor() {
            editor.update(cx, |editor, cx| editor.focus(window, cx));
        }
        // The tab can take focus before the new editor mounts. Only resume
        // an actual typing group, bound to the new tab and the same buffers.
        if self.typing.take().is_some()
            && self.dirty(cx)
            && let Some(from) = self.command_scope(window, cx)
        {
            cx.emit(OpcodeEvent::ContinueTyping(Box::new(from)));
        }
        cx.notify();
        true
    }

    pub(super) fn prepare_draft(
        &self,
        cx: &App,
    ) -> Result<Option<ProjectOpcodeDefinitionPatch>, &'static str> {
        if self.composing(cx) {
            return Err("Finish composing text in UDOs first.");
        }
        let Some(patch) = self.text_patch(cx) else {
            return Ok(None);
        };
        if !self.owner_is_current(cx) || self.revision(cx) != Some(patch.revision) {
            return Err(
                "The selected UDO changed. Copy your pending text or press Escape to reload it.",
            );
        }
        Ok(Some(patch))
    }

    fn text_patch(&self, cx: &App) -> Option<ProjectOpcodeDefinitionPatch> {
        let state = self.state.as_ref()?;
        let buffers = self.buffers.as_ref()?;
        let draft = buffers.values(cx);
        let committed = canonical_values(self.selected()?);
        let [name, out_types, inputs, code, comments] =
            std::array::from_fn(|i| (draft[i] != committed[i]).then(|| draft[i].to_string()));
        if name.is_none()
            && out_types.is_none()
            && inputs.is_none()
            && code.is_none()
            && comments.is_none()
        {
            return None;
        }
        Some(ProjectOpcodeDefinitionPatch {
            document: state.document.clone(),
            revision: state.revision,
            edit: ProjectOpcodeEdit::Edit {
                id: buffers.id.clone(),
                name,
                inputs,
                out_types,
                code,
                comments,
            },
        })
    }

    pub(super) fn finish(
        &mut self,
        patch: &ProjectOpcodeDefinitionPatch,
        automatic: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = Self::load(self.project.read(cx), &self.owner);
        self.finish_patch(patch, state, !automatic, window, cx);
    }

    pub(super) fn finish_effect(
        &mut self,
        patch: &ProjectOpcodeDefinitionPatch,
        state: ProjectOpcodeState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.finish_patch(patch, Some(state), true, window, cx);
    }

    fn finish_patch(
        &mut self,
        patch: &ProjectOpcodeDefinitionPatch,
        state: Option<ProjectOpcodeState>,
        clear_history: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.owner_is_current(cx)
            || self.composing(cx)
            || self.text_patch(cx).as_ref() != Some(patch)
        {
            return;
        }
        // The owner calls finish after successful synchronous publication.
        // An accepted edit may normalize its text or be a canonical no-op.
        let applied = state.as_ref().is_some_and(|state| {
            state.document == patch.document
                && (state.revision == patch.revision
                    || state.revision == patch.revision.saturating_add(1))
                && self
                    .selected_key()
                    .is_some_and(|id| state.opcodes.iter().any(|row| row.id == id))
        });
        if applied {
            self.rebase(state, clear_history, window, cx);
            self.draft_changed(cx);
        }
    }

    pub(super) fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.dirty(cx) || self.composing(cx) {
            return false;
        }
        if self.is_effect() {
            let state = self.state.take();
            self.rebase(state, true, window, cx);
        } else if self.owner_is_current(cx) {
            let state = Self::load(self.project.read(cx), &self.owner);
            self.rebase(state, true, window, cx);
        } else if matches!(self.owner, OpcodeOwner::Machine { .. }) {
            self.rebase(None, true, window, cx);
        } else {
            self.rebind_instrument(window, cx);
        }
        self.draft_changed(cx);
        true
    }

    fn draft_changed(&mut self, cx: &mut Context<Self>) {
        let dirty = self.dirty(cx);
        if self.reported_dirty != dirty {
            self.reported_dirty = dirty;
            cx.emit(OpcodeEvent::Changed);
            if self.owner != OpcodeOwner::Project {
                cx.notify();
            }
        }
    }

    #[cfg(test)]
    pub(super) fn projection_epoch(&self) -> u64 {
        self.epoch
    }

    // A menu or confirmation from a previous activation cannot regain
    // authority just because the user returned to this tab.
    pub(super) fn deactivate(&mut self, cx: &mut Context<Self>) {
        self.typing.take();
        self.epoch += 1;
        self.dismiss_completions(cx);
        self.cancel_split(cx);
    }

    pub(super) fn refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_effect() {
            // Only the dialog owns the detached candidate.
            return;
        }
        // Selection can change at the same document revision. Rebinding is
        // allowed only after the original buffers are settled or cancelled.
        if !self.owner_is_current(cx) {
            if self.dirty(cx) {
                self.deactivate(cx);
                self.dismiss_preview(window, cx);
                cx.notify();
            } else if matches!(self.owner, OpcodeOwner::Machine { .. }) {
                self.rebase(None, false, window, cx);
            } else {
                self.rebind_instrument(window, cx);
            }
            return;
        }
        let revision = self.revision(cx);
        if self.state.as_ref().map(|state| state.revision) == revision {
            return;
        }
        if self.dirty(cx) {
            self.dismiss_completions(cx);
            return;
        }
        // A panel stays with one project. Advance the stale-command guard on
        // unrelated edits without copying every body or disturbing the editor.
        if self.owner == OpcodeOwner::Project
            && let (Some(state), Some(revision)) = (&mut self.state, revision)
            && state.revision < revision
            && state.revision >= self.project.read(cx).opcode_revision
        {
            state.revision = revision;
            return;
        }
        let state = Self::load(self.project.read(cx), &self.owner);
        self.rebase(state, false, window, cx);
    }

    pub(super) fn refresh_effect(
        &mut self,
        state: ProjectOpcodeState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.state.as_ref() == Some(&state) {
            return;
        }
        if self.dirty(cx) {
            // A widget edit or a body edit can advance the candidate while
            // this tab is hidden. Keep its buffers if the UDO list is untouched.
            if self
                .state
                .as_ref()
                .is_some_and(|old| old.document == state.document && old.opcodes == state.opcodes)
            {
                self.deactivate(cx);
                self.dismiss_preview(window, cx);
                self.state = Some(state);
            }
        } else {
            self.rebase(Some(state), false, window, cx);
        }
    }

    fn rebind_instrument(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.deactivate(cx);
        self.owner = OpcodeOwner::Instrument(
            Self::shown_instrument(self.project.read(cx), self.track.as_deref()).map(str::to_owned),
        );
        self.buffers = None;
        self.rows = OpcodeRows::default();
        self.tab = OpcodeTab::Code;
        self.table_scroll = ScrollHandle::new();
        let state = Self::load(self.project.read(cx), &self.owner);
        self.rebase(state, false, window, cx);
    }

    fn rebase(
        &mut self,
        state: Option<ProjectOpcodeState>,
        clear_history: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.typing.take();
        self.dismiss_completions(cx);
        self.dismiss_preview(window, cx);
        self.state = state;
        self.rows.retain(self.state.as_ref());
        if let Some((buffers, item)) = self
            .buffers
            .as_ref()
            .zip(self.selected())
            .filter(|(buffers, item)| buffers.id == item.id)
        {
            let [name, out_types, inputs, code, comments] = canonical_values(item);
            for (buffer, value) in buffers.signature.iter().zip([name, out_types, inputs]) {
                sync_buffer(buffer, value, clear_history, window, cx);
            }
            sync_buffer(&buffers.code, code, clear_history, window, cx);
            sync_buffer(&buffers.comments, comments, clear_history, window, cx);
        } else {
            self.buffers = self.selected().map(|item| Buffers::new(item, window, cx));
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
        let panel = cx.weak_entity();
        let code = cx.new(|cx| {
            let mut editor = EditorState::new(window, cx)
                .language(csound::LANGUAGE)
                .line_number(true)
                .soft_wrap(false)
                .tab_size(TabSize {
                    tab_size: 4,
                    hard_tabs: true,
                })
                .default_value(item.code.clone());
            let source = cx.entity_id();
            completion::install(&mut editor, cx.weak_entity(), move |window, cx| {
                let panel = panel.upgrade()?;
                let panel = panel.read(cx);
                if panel.tab != OpcodeTab::Code
                    || panel.buffers.as_ref()?.code.entity_id() != source
                    || !panel.accepts_editor_commands(cx)
                    || !panel.owns_window(window, cx)
                {
                    return None;
                }
                panel.completion_scope(cx).map(Scope::definitions_only)
            });
            editor
        });
        let comments = cx.new(|cx| {
            EditorState::new(window, cx)
                .line_number(false)
                .soft_wrap(true)
                .placeholder("Add comments about this UDO...")
                .default_value(item.comments.clone())
        });
        let signature = [
            item.name.as_str(),
            item.out_types.as_str(),
            item.inputs.as_str(),
        ]
        .map(|value| {
            cx.new(|cx| {
                // InputState strips significant tabs and line breaks, including from
                // pasted text. One visible textarea row keeps the original bytes.
                TextareaState::new(window, cx)
                    .rows(1)
                    .soft_wrap(false)
                    .default_value(value.to_owned())
            })
        });
        let events = [
            observe_buffer(&signature[0], cx),
            observe_buffer(&signature[1], cx),
            observe_buffer(&signature[2], cx),
            observe_buffer(&code, cx),
            observe_buffer(&comments, cx),
        ];
        Self {
            id: item.id.clone(),
            code,
            comments,
            signature,
            _events: events,
        }
    }

    fn values<'a>(&self, cx: &'a App) -> [&'a Rope; 5] {
        let [name, out_types, inputs] = &self.signature;
        [
            name.read(cx).text(),
            out_types.read(cx).text(),
            inputs.read(cx).text(),
            self.code.read(cx).text(),
            self.comments.read(cx).text(),
        ]
    }

    fn contains(&self, id: EntityId) -> bool {
        self.signature.iter().any(|input| input.entity_id() == id)
            || self.code.entity_id() == id
            || self.comments.entity_id() == id
    }
}

impl OpcodeSelection {
    pub(super) fn add_anchor<'a>(&self, state: &'a ProjectOpcodeState) -> Option<&'a str> {
        state
            .opcodes
            .iter()
            .rev()
            .find(|row| self.selected.contains(&row.id))
            .map(|row| row.id.as_str())
    }
}

fn canonical_values(row: &ProjectOpcodeSnapshot) -> [&str; 5] {
    [
        &row.name,
        &row.out_types,
        &row.inputs,
        &row.code,
        &row.comments,
    ]
}

fn observe_buffer<M: InputModeKind>(
    buffer: &Entity<InputBaseState<M>>,
    cx: &mut Context<OpcodePanel>,
) -> (Subscription, Subscription) {
    let typing = cx.subscribe(buffer, |panel, source, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change)
            && matches!(
                panel.owner,
                OpcodeOwner::Project | OpcodeOwner::Instrument(_)
            )
            && panel
                .buffers
                .as_ref()
                .is_some_and(|b| b.contains(source.entity_id()))
        {
            panel.typing.take();
            cx.emit(OpcodeEvent::Typing(source.focus_handle(cx)));
        }
    });
    // IME preedit and programmatic changes can notify the entity without a
    // Kit Change event. Detached buffers cannot dirty a new selection.
    let observer = cx.observe(buffer, |panel, source, cx| {
        if panel
            .buffers
            .as_ref()
            .is_some_and(|b| b.contains(source.entity_id()))
        {
            if panel.buffers.as_ref().is_some_and(|b| {
                b.signature
                    .iter()
                    .any(|input| input.entity_id() == source.entity_id())
            }) {
                panel.dismiss_completions(cx);
            }
            panel.draft_changed(cx);
        }
    });
    (observer, typing)
}

fn sync_buffer<M: InputModeKind>(
    buffer: &Entity<InputBaseState<M>>,
    value: &str,
    clear_history: bool,
    window: &mut Window,
    cx: &mut App,
) {
    let unchanged = buffer.read(cx).text() == value;
    if clear_history || !unchanged {
        buffer.update(cx, |buffer, cx| {
            let selections = unchanged.then(|| buffer.selections());
            buffer.set_value(value.to_owned(), window, cx);
            if let Some(selections) = selections {
                buffer.set_selections(selections, cx);
            }
        });
    }
}
