//! Blue Live separates committed project authoring from run-owned input.
//! A repeat keeps one revision, frame and input port and prepares each batch
//! ahead of its beat.
mod controls;
mod editor;
mod names;
#[cfg(test)]
mod preparation_tests;
mod prepare;
mod space;
#[cfg(test)]
mod tests;

use super::{PanelKey, Workbench, library_transfer};
use crate::style::{BlueTypography, TextRole};
use crate::{
    engine::{Player, input::Port},
    project::ProjectEditor,
    style::{palette, unit},
};
use blue_data::project::{
    BlueLiveBatch, BlueLiveCell, BlueLiveEdit, BlueLiveSlot, BlueLiveSnapshot, BlueLiveSoundType,
    BlueLiveTrigger, ProjectDocument, ProjectOperation,
};
use blue_host::libraries::LibraryType;
use gpui_kit::{prelude::FluentBuilder, *};
use std::{
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

pub(super) struct BlueLive {
    project: Entity<ProjectEditor>,
    owner: WeakEntity<Workbench>,
    player: Entity<Player>,
    main: AnyWindowHandle,
    host: AnyWindowHandle,
    focus: FocusHandle,
    projection: Option<Rc<Projection>>,
    target: Option<Target>,
    selected_set: Option<usize>,
    code_tab: bool,
    code: Option<editor::Draft>,
    score: Option<editor::Draft>,
    controls: controls::Controls,
    scroll: ScrollHandle,
    port: Option<Port>,
    repeat: Option<Repeat>,
    repeats: u64,
    revocations: [u32; 4],
    preparer: prepare::Preparer,
    notice: Option<String>,
    _project_observe: Subscription,
    _player_observe: Subscription,
    _focus_out: Subscription,
    _activation: Subscription,
}

fn shared_editor(cell: &BlueLiveCell) -> Option<&'static str> {
    match BlueLiveSoundType::from_kind(&cell.kind)? {
        BlueLiveSoundType::PianoRoll => Some("Edit Piano Roll"),
        BlueLiveSoundType::PatternObject => Some("Edit Pattern"),
        _ => None,
    }
}

struct Projection {
    data: BlueLiveSnapshot,
    cells: HashMap<(usize, usize), usize>,
    ids: HashMap<String, usize>,
}

impl Projection {
    fn new(data: BlueLiveSnapshot) -> Self {
        let cells = data
            .cells
            .iter()
            .enumerate()
            .map(|(index, cell)| ((cell.slot.column, cell.slot.row), index))
            .collect();
        let ids = data
            .cells
            .iter()
            .enumerate()
            .map(|(index, cell)| (cell.id.clone(), index))
            .collect();
        Self { data, cells, ids }
    }

    fn cell(&self, slot: &BlueLiveSlot) -> Option<&BlueLiveCell> {
        Some(&self.data.cells[*self.cells.get(&(slot.column, slot.row))?])
    }

    fn by_id(&self, id: &str) -> Option<&BlueLiveCell> {
        Some(&self.data.cells[*self.ids.get(id)?])
    }
}

#[derive(Clone, PartialEq)]
enum Target {
    Empty(BlueLiveSlot),
    Cell(String),
}

#[derive(Clone, PartialEq, Eq)]
struct Scope {
    window: AnyWindowHandle,
    root: EntityId,
    document: String,
    revision: u32,
    prompt: Option<u64>,
}

struct Repeat {
    id: u64,
    scope: Scope,
    revocations: [u32; 4],
    ready: Option<BlueLiveBatch>,
    _task: Task<()>,
}

#[derive(Clone)]
enum Action {
    Edit(BlueLiveEdit),
    EditScore(String),
    Copy(String),
    Cut(String),
    Paste {
        slot: BlueLiveSlot,
        expected_id: Option<String>,
        generation: u64,
    },
    Rename(String),
}

fn document<'a>(project: &'a Entity<ProjectEditor>, cx: &'a App) -> Option<&'a ProjectDocument> {
    Some(project.read(cx).history()?.document())
}

#[derive(Clone, Copy)]
enum Settlement {
    Automatic,
    Explicit,
}

impl Workbench {
    pub(super) fn settle_live_text(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.publish_live_text(Settlement::Explicit, window, cx)
    }

    fn publish_live_text(
        &mut self,
        settlement: Settlement,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(panel) = self.blue_live.clone() else {
            return true;
        };
        let live = panel.read(cx);
        let (source, text, edit) = match live.prepare_text(cx) {
            Ok(Some(edit)) => edit,
            Ok(None) => return true,
            Err(reason) => {
                panel.update(cx, |live, cx| live.report(reason, cx));
                return false;
            }
        };
        if self.retired
            || !self.owns_project_window(window, cx)
            || !matches!(&self.playback, super::Playback::Project(project) if project == &live.project)
            || live.project.read(cx).prompt_active()
        {
            return false;
        }
        let Some(doc) = document(&live.project, cx) else {
            return false;
        };
        let command = ProjectOperation::BlueLive(doc.blue_live_patch(edit)).into();
        let committed = match settlement {
            Settlement::Automatic => {
                self.run_automatic_project_command(command, super::EditOwner::BlueLive, window, cx)
            }
            Settlement::Explicit => {
                self.run_prepared_project_command(command, super::EditOwner::BlueLive, window, cx)
            }
        };
        if !committed {
            return false;
        }
        panel.update(cx, |live, cx| {
            live.finish_text(source, text, cx);
            live.advance_number_scope(cx);
            // A tab switch can synchronize the editor before the project observer runs.
            live.refresh_project(cx);
        });
        true
    }
}

impl BlueLive {
    pub(super) fn new(
        project: Entity<ProjectEditor>,
        owner: WeakEntity<Workbench>,
        player: Entity<Player>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let projection = document(&project, cx)
            .and_then(|doc| doc.blue_live().ok())
            .map(Projection::new)
            .map(Rc::new);
        let focus = cx.focus_handle().tab_stop(true);
        let controls = controls::Controls::new(projection.as_deref(), window, cx);
        let port = document(&project, cx).and_then(|doc| player.read(cx).input_port(doc));
        let revocations = project.read(cx).revocations();
        let project_observe = cx.observe(&project, |this, _, cx| this.refresh_project(cx));
        let player_observe = cx.observe(&player, |this, _, cx| this.refresh_port(cx));
        let (focus_out, activation) = watch_focus(&focus, window, cx);
        Self {
            project,
            owner,
            player,
            focus,
            main: window.window_handle(),
            host: window.window_handle(),
            projection,
            port,
            controls,
            target: None,
            selected_set: None,
            code_tab: false,
            code: None,
            score: None,
            scroll: ScrollHandle::new(),
            repeat: None,
            repeats: 0,
            revocations,
            preparer: Default::default(),
            notice: None,
            _project_observe: project_observe,
            _player_observe: player_observe,
            _focus_out: focus_out,
            _activation: activation,
        }
    }

    /// End the repeat and what is being prepared for it.
    pub(super) fn cancel(&mut self, cx: &mut Context<Self>) {
        let arming = self.arming();
        self.discard_repeat_jobs();
        if self.repeat.take().is_some() || arming {
            cx.notify();
        }
    }

    pub(super) fn repeat_active(&self) -> bool {
        self.repeat.is_some() || self.arming()
    }

    pub(super) fn has_draft(&self, cx: &App) -> bool {
        self.number_dirty(cx)
            || self.code.as_ref().is_some_and(|draft| draft.dirty(cx))
            || self.score.as_ref().is_some_and(|draft| draft.dirty(cx))
    }

    fn refresh_project(&mut self, cx: &mut Context<Self>) {
        let now = self.project.read(cx).revocations();
        self.end_revoked(now, cx);
        let doc = document(&self.project, cx);
        let unchanged = match (&self.projection, doc) {
            (Some(view), Some(doc)) => {
                view.data.document == doc.document_id() && view.data.revision == doc.revision()
            }
            (None, None) => true,
            _ => false,
        };
        if unchanged {
            return;
        }
        self.discard_stale(cx);
        let doc = document(&self.project, cx);
        let next = doc
            .and_then(|doc| doc.blue_live().ok())
            .map(Projection::new)
            .map(Rc::new);
        if let Some(draft) = &self.code {
            // A retained Live Code buffer may still display a previous UDO signature.
            draft
                .input
                .update(cx, |editor, cx| editor.dismiss_lsp_overlays(cx));
        }
        let same_document = match (&self.projection, &next) {
            (Some(prior), Some(next)) => prior.data.document == next.data.document,
            _ => false,
        };
        if self.repeat.as_ref().is_some_and(|repeat| {
            next.as_ref().is_none_or(|next| {
                next.data.document != repeat.scope.document
                    || next.data.revision != repeat.scope.revision
            })
        }) {
            self.cancel(cx);
        }
        self.target = self.target.take().and_then(|target| {
            let next = next.as_ref().filter(|_| same_document)?;
            match target {
                Target::Empty(slot)
                    if slot.column < next.data.columns && slot.row < next.data.rows =>
                {
                    Some(
                        next.cell(&slot)
                            .map_or(Target::Empty(slot), |cell| Target::Cell(cell.id.clone())),
                    )
                }
                Target::Cell(ref id) if next.by_id(id).is_some() => Some(target),
                _ => None,
            }
        });
        self.selected_set = self.selected_set.filter(|&index| {
            same_document
                && next
                    .as_ref()
                    .is_some_and(|next| index < next.data.sets.len())
        });
        if !same_document {
            self.scroll.set_offset(point(px(0.), px(0.)));
        }
        self.projection = next;
        self.refresh_port(cx);
        let host = self.host;
        let weak = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = host.update(cx, |_, window, cx| {
                let _ = weak.update(cx, |this, cx| {
                    let current = this.owner.upgrade().is_some_and(|owner| {
                        let owner = owner.read(cx);
                        owner.pane_for(PanelKey::BlueLive, cx).is_some_and(|pane| {
                            owner.panel_window(pane.entity_id().into(), cx) == host
                        })
                    });
                    if current && this.host == host && window.window_handle() == host {
                        this.sync_fields(window, cx);
                    }
                });
            });
        });
        cx.notify();
    }

    fn refresh_port(&mut self, cx: &mut Context<Self>) {
        self.discard_stale(cx);
        let next = document(&self.project, cx)
            .and_then(|doc| self.player.read(cx).input_port(doc))
            .filter(Port::ready);
        let unchanged = match (&self.port, &next) {
            (Some(prior), Some(next)) => prior.same_run(next),
            (None, None) => true,
            _ => false,
        };
        // A refused release keeps the same input lease. Its temporary
        // warning must still disappear before the next trigger.
        let clear_wait = self.notice.as_deref() == Some(prepare::AUDITION_WAIT)
            && !self.player.read(cx).audition_handoff_active();
        if clear_wait {
            self.notice = None;
        }
        if !unchanged {
            self.cancel(cx);
            self.port = next;
        }
        if !unchanged || clear_wait {
            cx.notify();
        }
    }

    fn owns_frame(&self, window: &Window, cx: &App) -> bool {
        if self.host != window.window_handle() {
            return false;
        }
        let Some(owner) = self.owner.upgrade() else {
            return false;
        };
        let owner = owner.read(cx);
        let Some(pane) = owner.pane_for(PanelKey::BlueLive, cx) else {
            return false;
        };
        let id = pane.entity_id().into();
        owner.panel_window(id, cx) == self.host && owner.performance_panel_visible(id, cx)
    }

    fn scope(&self, window: &Window, cx: &App) -> Option<Scope> {
        let doc = document(&self.project, cx)?;
        Some(Scope {
            window: window.window_handle(),
            root: crate::window_content_id(window, cx)?,
            document: doc.document_id().into(),
            revision: doc.revision(),
            prompt: self.project.read(cx).prompt_epoch(),
        })
    }

    fn current(&self, scope: &Scope, window: &Window, cx: &App) -> bool {
        self.owns_frame(window, cx) && self.scope(window, cx).as_ref() == Some(scope)
    }

    fn act(&mut self, scope: &Scope, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        if !self.current(scope, window, cx) {
            return;
        }
        match action {
            Action::Edit(edit) => {
                let target_slot = match &edit {
                    BlueLiveEdit::CreateSoundObject { slot, .. } => Some(*slot),
                    BlueLiveEdit::Clear { id } => self
                        .projection
                        .as_ref()
                        .and_then(|view| view.by_id(id))
                        .map(|cell| cell.slot),
                    _ => None,
                };
                self.apply_at(scope, edit, target_slot, window, cx);
                self.focus.focus(window, cx);
            }
            Action::EditScore(id) => self.open_score(id, window, cx),
            Action::Copy(id) => self.copy_object(scope, &id, false, window, cx),
            Action::Cut(id) => self.copy_object(scope, &id, true, window, cx),
            Action::Paste {
                slot,
                expected_id,
                generation,
            } => {
                if generation != library_transfer::generation(cx) {
                    return;
                }
                if let Some(value) = self.live_paste_value(cx) {
                    self.apply_at(
                        scope,
                        BlueLiveEdit::ReplaceFromXml {
                            slot,
                            expected_id,
                            xml: value.xml,
                        },
                        Some(slot),
                        window,
                        cx,
                    );
                    self.focus.focus(window, cx);
                }
            }
            Action::Rename(id) => self.rename_object(scope, id, window, cx),
        }
    }

    fn apply_at(
        &mut self,
        scope: &Scope,
        edit: BlueLiveEdit,
        slot: Option<BlueLiveSlot>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let previous = self.target.clone();
        if let Some(slot) = slot {
            self.target = Some(Target::Empty(slot));
        }
        if self.apply(scope, edit, window, cx) {
            true
        } else {
            self.target = previous;
            false
        }
    }

    fn copy_object(
        &mut self,
        scope: &Scope,
        id: &str,
        cut: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.has_draft(cx) {
            self.report("Finish the pending Blue Live edit first.", cx);
            return;
        }
        let Some(cell) = self.projection.as_ref().and_then(|view| view.by_id(id)) else {
            return;
        };
        let Some(doc) = document(&self.project, cx) else {
            return;
        };
        // A zero-length phrase can be copied between Live cells, even
        // though it is not a valid placement on the Score.
        let clipboard = doc.copy_blue_live_selection(id).ok();
        let slot = cell.slot;
        let xml = match doc.blue_live_object_xml(id) {
            Ok(xml) => xml,
            Err(error) => {
                self.report(error.to_string(), cx);
                return;
            }
        };
        let mut value =
            library_transfer::Transfer::detached(LibraryType::SoundObject, cell.name.clone(), xml)
                .restrict_project_paste(scope.document.clone());
        value.score_document = clipboard.as_ref().map(|_| scope.document.clone());
        if cut
            && !self.apply_at(
                scope,
                BlueLiveEdit::Cut { id: id.into() },
                Some(slot),
                window,
                cx,
            )
        {
            return;
        }
        if let Some(clipboard) = clipboard {
            self.project
                .update(cx, |project, cx| project.set_score_clipboard(clipboard, cx));
        }
        library_transfer::copy(value, cx);
        self.focus.focus(window, cx);
    }

    fn live_paste_value(&self, cx: &App) -> Option<library_transfer::Transfer> {
        let doc = document(&self.project, cx)?;
        library_transfer::current(cx).filter(|value| {
            value.kind == LibraryType::SoundObject && value.can_paste_into(doc.document_id())
        })
    }

    fn paste_action(
        &self,
        slot: BlueLiveSlot,
        current: Option<&BlueLiveCell>,
        cx: &App,
    ) -> Option<Action> {
        let value = self.live_paste_value(cx)?;
        document(&self.project, cx)?
            .validate_blue_live_clipboard(&value.xml)
            .ok()?;
        Some(Action::Paste {
            slot,
            expected_id: current.map(|cell| cell.id.clone()),
            generation: library_transfer::generation(cx),
        })
    }

    fn apply(
        &mut self,
        scope: &Scope,
        edit: BlueLiveEdit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.current(scope, window, cx) {
            self.report("The Blue Live project changed. Review the current values before applying this edit.", cx);
            return false;
        }
        let Some(doc) = document(&self.project, cx) else {
            return false;
        };
        if self.has_draft(cx)
            && !matches!(
                &edit,
                BlueLiveEdit::SetTempo { .. } | BlueLiveEdit::SetRepeat { .. }
            )
        {
            self.report("Finish the pending Blue Live edit first.", cx);
            return false;
        }
        let patch = doc.blue_live_patch(edit);
        let Some(owner) = self.owner.upgrade() else {
            return false;
        };
        let apply = |window: &mut Window, cx: &mut App| {
            owner.update(cx, |owner, cx| {
                owner.run_prepared_project_command(
                    ProjectOperation::BlueLive(patch).into(),
                    super::EditOwner::BlueLive,
                    window,
                    cx,
                )
            })
        };
        let committed = if window.window_handle() == self.main {
            apply(window, cx)
        } else {
            self.main
                .update(cx, |_, window, cx| apply(window, cx))
                .unwrap_or(false)
        };
        if committed {
            self.notice = None;
            cx.notify();
        }
        committed
    }

    fn report(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        self.notice = Some(message.into());
        cx.notify();
    }

    fn trigger(&mut self, trigger: BlueLiveTrigger, window: &mut Window, cx: &mut Context<Self>) {
        if !self.owns_frame(window, cx) {
            return;
        }
        self.preparer.cancel_deferred_trigger();
        // Kit buttons can leave the row input focused. Publish before the
        // preparer snapshots the document, outside this mutable panel update
        // because publication checks the Live panel for competing drafts.
        if let Some(binding) = self
            .project
            .read(cx)
            .inspected_pattern()
            .filter(|b| b.live_slot.is_some())
            && let Some(owner) = self.owner.upgrade()
            && owner.read(cx).pattern_draft(cx)
        {
            let Some(mut scope) = self.scope(window, cx) else {
                return;
            };
            let port = match self.input(cx) {
                Ok((_, port)) => port,
                Err(error) => return self.report(error, cx),
            };
            let token = self.preparer.defer_trigger();
            let target = self.target.clone();
            let panel = cx.weak_entity();
            window.defer(cx, move |window, cx| {
                let Some(panel) = panel.upgrade() else { return };
                let live = panel.read(cx);
                if !live.preparer.wants_trigger(&token)
                    || !live.current(&scope, window, cx)
                    || live.target != target
                    || live.project.read(cx).prompt_active()
                    || !live.input(cx).is_ok_and(|(_, now)| now.same_run(&port))
                    || !live
                        .project
                        .read(cx)
                        .inspected_pattern()
                        .is_some_and(|current| Rc::ptr_eq(&binding, &current))
                {
                    return;
                }
                let Some(editor) = owner.read(cx).score_panel().map(|p| p.pattern.clone()) else {
                    return;
                };
                let will_edit = match editor.read(cx).trigger_will_edit(cx) {
                    Ok(will_edit) => will_edit,
                    Err(message) => {
                        panel.update(cx, |live, cx| live.report(message, cx));
                        return;
                    }
                };
                if !owner.update(cx, |shell, cx| shell.settle_pattern(window, cx))
                    || owner.read(cx).pattern_draft(cx)
                {
                    return;
                }
                // A valid spelling such as “04” settles without a project edit.
                let Some(revision) = scope.revision.checked_add(u32::from(will_edit)) else {
                    return;
                };
                scope.revision = revision;
                panel.update(cx, |live, cx| {
                    if live.preparer.wants_trigger(&token)
                        && live.current(&scope, window, cx)
                        && live.target == target
                        && live.input(cx).is_ok_and(|(_, now)| now.same_run(&port))
                        && live.project.read(cx).inspected_live_cell()
                            == binding
                                .live_slot
                                .as_ref()
                                .map(|slot| (slot, binding.grid.id.as_str()))
                    {
                        live.trigger(trigger, window, cx);
                    }
                });
            });
            return;
        }
        let again = trigger.clone();
        let view = cx.weak_entity();
        if !self.permit(trigger.clone(), window, cx, move |window, cx| {
            let _ = view.update(cx, |view, cx| view.trigger(again, window, cx));
        }) {
            return;
        }
        self.request(prepare::Purpose::Trigger, trigger, cx);
    }

    /// Ask before cells that run scripts, when there is Project Audio to hear
    /// them. Without it the request reports that instead.
    fn permit(
        &mut self,
        trigger: BlueLiveTrigger,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Window, &mut App) + 'static,
    ) -> bool {
        self.input(cx).is_err()
            || crate::script_permission::permit(
                &self.project,
                move |document| document.blue_live_script_needs(&trigger),
                window,
                cx,
                then,
            )
    }

    fn toggle_repeat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(scope) = self.scope(window, cx) else {
            return;
        };
        if !self.current(&scope, window, cx) {
            return;
        }
        let Some(view) = self.projection.as_ref() else {
            return;
        };
        // The worker can close input before the yield reply arrives.
        // That gap must not turn an attempted performance into an edit.
        if self.player.read(cx).audition_handoff_active() {
            return self.report(prepare::AUDITION_WAIT, cx);
        }
        let enabled = view.data.repeat_enabled;
        let powered = self.port.as_ref().is_some_and(Port::ready);
        if self.repeat_active() || !powered {
            self.cancel(cx);
            self.apply_repeat_preference(&scope, !powered && !enabled, window, cx);
            return;
        }
        let Some(view) = self.projection.as_ref() else {
            return;
        };
        let Some(interval) = repeat_interval(view.data.tempo, view.data.repeat) else {
            self.report(
                "The Live Repeat interval is outside the supported timer range.",
                cx,
            );
            return;
        };
        let view = cx.weak_entity();
        if !self.permit(BlueLiveTrigger::Enabled, window, cx, move |window, cx| {
            let _ = view.update(cx, |view, cx| {
                // Repeat also toggles off. Allowing must only arm it.
                if !view.repeat_active() && view.port.as_ref().is_some_and(Port::ready) {
                    view.toggle_repeat(window, cx);
                }
            });
        }) {
            return;
        }
        self.focus.focus(window, cx);
        self.request(
            prepare::Purpose::Arm(scope, interval),
            BlueLiveTrigger::Enabled,
            cx,
        );
        cx.notify();
    }

    pub(in crate::workbench) fn selected_id(&self) -> Option<String> {
        match &self.target {
            Some(Target::Cell(id)) => Some(id.clone()),
            _ => None,
        }
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.code_tab || !self.focus.is_focused(window) || !self.owns_frame(window, cx) {
            return;
        }
        let key = &event.keystroke;
        if key.key == "escape" && (self.repeat.is_some() || self.preparing()) {
            self.discard_all(cx);
        } else if key.key == "t"
            && key.modifiers.secondary(cx)
            && !key.modifiers.alt
            && !event.is_held
        {
            if key.modifiers.shift {
                self.trigger(BlueLiveTrigger::Enabled, window, cx);
            } else if let Some(id) = self.selected_id() {
                self.trigger(BlueLiveTrigger::Selected(id), window, cx);
            }
        } else if key.modifiers.secondary(cx)
            && !key.modifiers.alt
            && !key.modifiers.shift
            && !event.is_held
            && matches!(key.key.as_str(), "c" | "x" | "v")
        {
            let Some(scope) = self.scope(window, cx) else {
                return;
            };
            let Some(view) = &self.projection else {
                return;
            };
            let cell = self.selected_id().and_then(|id| view.by_id(&id));
            let action = match key.key.as_str() {
                "c" => cell.map(|cell| Action::Copy(cell.id.clone())),
                "x" => cell.map(|cell| Action::Cut(cell.id.clone())),
                _ => match (&self.target, cell) {
                    (Some(Target::Empty(slot)), _) => self.paste_action(*slot, None, cx),
                    (_, Some(cell)) => self.paste_action(cell.slot, Some(cell), cx),
                    _ => None,
                },
            };
            if let Some(action) = action {
                self.act(&scope, action, window, cx);
            }
        } else if matches!(key.key.as_str(), "enter" | "space")
            && key.modifiers == Modifiers::default()
        {
            if key.key == "space"
                && self
                    .selected_id()
                    .and_then(|id| self.projection.as_ref()?.by_id(&id))
                    .and_then(shared_editor)
                    .is_none()
            {
                return;
            }
            let Some(scope) = self.scope(window, cx) else {
                return;
            };
            match self.target.clone() {
                Some(Target::Empty(slot)) => self.act(
                    &scope,
                    Action::Edit(BlueLiveEdit::Create { slot }),
                    window,
                    cx,
                ),
                Some(Target::Cell(id)) => self.act(&scope, Action::EditScore(id), window, cx),
                None => return,
            }
        } else {
            return;
        }
        window.prevent_default();
        cx.stop_propagation();
    }
}

fn repeat_interval(tempo: i64, beats: i64) -> Option<Duration> {
    if !(1..=300).contains(&tempo) || !(1..=256).contains(&beats) {
        return None;
    }
    let interval = Duration::try_from_secs_f64(60. * beats as f64 / tempo as f64).ok()?;
    Instant::now().checked_add(interval)?;
    Some(interval.max(Duration::from_millis(1)))
}

impl Focusable for BlueLive {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn watch_focus(
    focus: &FocusHandle,
    window: &mut Window,
    cx: &mut Context<BlueLive>,
) -> (Subscription, Subscription) {
    let host = window.window_handle();
    let focus_out = cx.on_focus_out(focus, window, move |this, _, _, cx| {
        // The permission prompt takes focus. A running Repeat goes on.
        if this.host == host && !this.project.read(cx).script_prompt_open() {
            this.cancel(cx);
        }
    });
    let activation = cx.observe_window_activation(window, move |this, window, cx| {
        if this.host == host && !window.is_window_active() {
            this.cancel(cx);
        }
    });
    (focus_out, activation)
}

impl Render for BlueLive {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.host != window.window_handle() {
            self.cancel(cx);
            let values = self.controls.values(cx);
            self.host = window.window_handle();
            self.controls = controls::Controls::new(self.projection.as_deref(), window, cx);
            self.controls.restore(values, window, cx);
            (self._focus_out, self._activation) = watch_focus(&self.focus, window, cx);
            for draft in [&mut self.score, &mut self.code].into_iter().flatten() {
                draft.remount(window, cx);
            }
        }
        let scope = self.scope(window, cx);
        let content = match (self.projection.as_ref(), scope.as_ref()) {
            (Some(_), Some(_)) if self.code_tab => self.code_view(cx).into_any_element(),
            (Some(view), Some(scope)) => self.space(view, scope, window, cx).into_any_element(),
            _ => div()
                .p(unit(12.))
                .text_color(rgb(palette::MUTED))
                .child("No editable project.")
                .into_any_element(),
        };
        div()
            .id("blue-live")
            .role(Role::Group)
            .aria_label("Blue Live")
            .size_full()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .bg(rgb(palette::BACKGROUND))
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::MUTED))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key_down))
            .child(self.tabs(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .p(unit(8.))
                    .child(content),
            )
    }
}
