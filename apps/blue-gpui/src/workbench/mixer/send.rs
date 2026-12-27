//! Send authoring belongs to the active Mixer's modal in its originating
//! frame. Only completed choices and gestures reach project history.
mod amount;
mod view;

use super::{Chain, GesturePreview, MixerPanel, Request, Stamp, inserts::Scope};
use crate::style::{palette, unit};
use amount::{AmountGesture, Geometry};
use blue_data::project::{
    MixerChannel, MixerChannelKind, MixerEdit, MixerEntry, MixerEntryKind, MixerOutputChoice,
    MixerTap,
};
use gpui_kit::{
    component::{
        Theme, WindowExt,
        dialog::{DialogEntrance, DialogId},
    },
    *,
};
use std::{cell::Cell, rc::Rc};
use view::SendForm;

// Electron's app-overlay token.
const OVERLAY: u32 = 0x0d1524;

pub(super) struct SendDialog {
    id: DialogId,
    form: EntityId,
    root: EntityId,
    host: AnyWindowHandle,
    scope: Scope,
    mode: Mode,
    focus: Focus,
    _guards: Vec<Subscription>,
}

struct Focus {
    choices: Vec<FocusHandle>,
    scroll: ScrollHandle,
    dismiss: FocusHandle,
    destination: FocusHandle,
    targets: FocusHandle,
    amount: FocusHandle,
}

enum Mode {
    Choose {
        moving: Option<MixerEntryKind>,
        rows: Vec<Choice>,
    },
    Edit(Box<Editor>),
}

struct Choice {
    label: String,
    reason: Option<String>,
    operation: Option<MixerEdit>,
    selected: bool,
}

struct Editor {
    source: String,
    tap: MixerTap,
    entry: MixerEntry,
    rows: Vec<Choice>,
    destination_open: bool,
    active_target: Option<usize>,
    target_scroll: ScrollHandle,
    gesture: Option<AmountGesture>,
    geometry: Rc<Cell<Option<Geometry>>>,
    pending: Option<Rc<Stamp>>,
}

impl Editor {
    fn new(source: &MixerChannel, tap: MixerTap, entry: &MixerEntry) -> Option<Self> {
        let rows = Self::targets(&source.output_choices, entry)?;
        Some(Self {
            source: source.id.clone(),
            tap,
            entry: entry.clone(),
            rows,
            destination_open: false,
            active_target: None,
            target_scroll: ScrollHandle::new(),
            gesture: None,
            geometry: Rc::default(),
            pending: None,
        })
    }

    fn targets(choices: &[MixerOutputChoice], entry: &MixerEntry) -> Option<Vec<Choice>> {
        let send = entry.send.as_ref()?;
        let mut rows = Vec::new();
        if send.destination.is_none() {
            rows.push(Choice {
                label: display_destination(&entry.name).to_owned(),
                reason: send.issue.map(crate::history::routing_message),
                operation: None,
                selected: true,
            });
        }
        rows.extend(choices.iter().map(|choice| {
            let mut row = destination_choice(
                choice,
                MixerEdit::SetSendDestination {
                    target: entry.id.clone(),
                    destination: choice.id.clone(),
                },
            );
            row.selected = send.destination.as_ref() == Some(&choice.id);
            row
        }));
        Some(rows)
    }
}

fn display_destination(name: &str) -> &str {
    if name.is_empty() { "(empty)" } else { name }
}

fn destination_choice(choice: &MixerOutputChoice, operation: MixerEdit) -> Choice {
    Choice {
        label: choice.name.clone(),
        reason: choice.issue.map(crate::history::routing_message),
        operation: choice.issue.is_none().then_some(operation),
        selected: false,
    }
}

impl SendDialog {
    fn editor(&self) -> Option<&Editor> {
        match &self.mode {
            Mode::Edit(editor) => Some(editor),
            Mode::Choose { .. } => None,
        }
    }

    fn editor_mut(&mut self) -> Option<&mut Editor> {
        match &mut self.mode {
            Mode::Edit(editor) => Some(editor),
            Mode::Choose { .. } => None,
        }
    }

    fn ready(&self, panel: &MixerPanel, window: &Window, cx: &App) -> bool {
        self.scope.current(panel, window, cx)
            && !panel.project.read(cx).prompt_active()
            && self.editor().is_none_or(|editor| editor.pending.is_none())
    }

    fn pending_for(&self, request: &Request) -> Option<&Stamp> {
        let pending = self.editor()?.pending.as_ref()?;
        Rc::ptr_eq(pending, request.send.as_ref()?).then_some(pending.as_ref())
    }
}

impl MixerPanel {
    pub(super) fn open_add_send(
        &mut self,
        scope: &Scope,
        chain: Chain,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.send_mount_ready(scope, window, cx) {
            return;
        }
        let Some(channel) = self
            .state
            .as_ref()
            .and_then(|state| state.mixer.channels.get(chain.channel))
        else {
            return;
        };
        if channel.kind == MixerChannelKind::Master {
            return;
        }
        let rows = channel
            .output_choices
            .iter()
            .map(|choice| {
                destination_choice(
                    choice,
                    MixerEdit::AddSend {
                        channel: channel.id.clone(),
                        tap: chain.tap,
                        destination: choice.id.clone(),
                    },
                )
            })
            .collect();
        self.mount_send(scope, Mode::Choose { moving: None, rows }, window, cx);
    }

    pub(super) fn open_send_editor(
        &mut self,
        scope: &Scope,
        chain: Chain,
        target: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.send_mount_ready(scope, window, cx) {
            return;
        }
        let Some((source, entry)) = self.send_at(chain, target) else {
            return;
        };
        if let Some(editor) = Editor::new(source, chain.tap, entry) {
            self.mount_send(scope, Mode::Edit(Box::new(editor)), window, cx);
        }
    }

    pub(super) fn open_move_entry(
        &mut self,
        scope: &Scope,
        chain: Chain,
        target: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.send_mount_ready(scope, window, cx) {
            return;
        }
        let Some((_, entry)) = self.send_at(chain, target) else {
            return;
        };
        let Some(state) = self.state.as_ref() else {
            return;
        };
        let Some(issues) = self.move_issues(entry, cx) else {
            return;
        };
        // Keep the familiar destination shortcuts first. Offer every other
        // useful gap by ordinal too, including between identically named rows.
        let mut rows = vec![];
        let mut positions = vec![];
        let mut counts = std::collections::HashMap::new();
        let names: Vec<_> = state
            .mixer
            .channels
            .iter()
            .enumerate()
            .map(|(index, channel)| {
                let mut name = super::view::display_name(channel, index);
                if channel.track_group_start.is_some() && !channel.group.is_empty() {
                    name = format!("{name} ({})", channel.group);
                }
                *counts.entry(name.clone()).or_insert(0) += 1;
                name
            })
            .collect();
        for (index, (channel, mut name)) in state.mixer.channels.iter().zip(names).enumerate() {
            if counts[&name] > 1 {
                name = format!("{name} · Strip {}", index + 1);
            }
            for tap in [MixerTap::Pre, MixerTap::Post] {
                let destination = Chain {
                    channel: index,
                    tap,
                };
                let entries = destination.entries(&state.mixer);
                let label = format!("{name} {}", destination.label());
                let reason = issues.get(&channel.id);
                let at = |slot| MixerEdit::MoveEntryTo {
                    target: target.to_owned(),
                    channel: channel.id.clone(),
                    tap,
                    index: slot,
                };
                if destination != chain {
                    rows.push(Choice {
                        label: if entries.is_empty() {
                            label.clone()
                        } else {
                            format!("{label} · End")
                        },
                        reason: reason.cloned(),
                        operation: reason.is_none().then(|| {
                            if entry.send.is_some() {
                                MixerEdit::MoveSend {
                                    target: target.to_owned(),
                                    channel: channel.id.clone(),
                                    tap,
                                }
                            } else {
                                at(entries.len())
                            }
                        }),
                        selected: false,
                    });
                    if reason.is_some() {
                        continue;
                    }
                }
                for slot in 0..=entries.len() {
                    if super::moves::unchanged(entries, slot, target) {
                        continue;
                    }
                    let position = if let Some(next) = entries.get(slot) {
                        format!("Before {}. {}", slot + 1, next.name)
                    } else if destination == chain {
                        "End".to_owned()
                    } else {
                        continue;
                    };
                    positions.push(Choice {
                        label: format!("{label} · {position}"),
                        reason: None,
                        operation: Some(at(slot)),
                        selected: false,
                    });
                }
            }
        }
        rows.extend(positions);
        self.mount_send(
            scope,
            Mode::Choose {
                moving: Some(entry.kind),
                rows,
            },
            window,
            cx,
        );
    }

    fn send_at(&self, chain: Chain, target: &str) -> Option<(&MixerChannel, &MixerEntry)> {
        let snapshot = &self.state.as_ref()?.mixer;
        let source = snapshot.channels.get(chain.channel)?;
        let entry = chain
            .entries(snapshot)
            .iter()
            .find(|entry| entry.id == target)?;
        Some((source, entry))
    }

    fn send_mount_ready(&self, scope: &Scope, window: &mut Window, cx: &mut App) -> bool {
        self.send_dialog.is_none()
            && !window.has_active_dialog(cx)
            && scope.current(self, window, cx)
            && !self.project.read(cx).prompt_active()
    }

    fn mount_send(
        &mut self,
        scope: &Scope,
        mode: Mode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(root) = crate::window_content_id(window, cx) else {
            return;
        };
        self.cancel_slider_drag(cx);
        self.status = None;
        let scroll = ScrollHandle::new();
        let mut guards = Vec::new();
        let mut choices = Vec::new();
        if let Mode::Choose { rows, .. } = &mode {
            for (index, choice) in rows.iter().enumerate() {
                let handle = cx.focus_handle().tab_stop(choice.operation.is_some());
                let list = scroll.clone();
                guards.push(cx.on_focus(&handle, window, move |_, _, cx| {
                    list.scroll_to_item(index);
                    cx.notify();
                }));
                choices.push(handle);
            }
        }
        let focus = Focus {
            choices,
            scroll,
            dismiss: cx.focus_handle().tab_stop(true),
            destination: cx.focus_handle().tab_stop(true),
            targets: cx.focus_handle(),
            amount: cx.focus_handle().tab_stop(true),
        };
        let title = match &mode {
            Mode::Choose { moving: None, .. } => "Add Send",
            Mode::Choose {
                moving: Some(MixerEntryKind::Effect),
                ..
            } => "Move Effect",
            Mode::Choose {
                moving: Some(MixerEntryKind::Send),
                ..
            } => "Move Send",
            Mode::Edit(_) => "Edit Send",
        };
        let initial = match &mode {
            Mode::Edit(editor)
                if editor
                    .entry
                    .send
                    .as_ref()
                    .is_some_and(|send| !send.amount_automated) =>
            {
                focus.amount.clone()
            }
            Mode::Edit(_) => focus.destination.clone(),
            Mode::Choose { .. } => focus.dismiss.clone(),
        };
        let panel = cx.entity();
        let form = cx.new(|cx| {
            cx.observe(&panel, |_, _, cx| cx.notify()).detach();
            cx.observe(&self.project, |_, _, cx| cx.notify()).detach();
            SendForm {
                panel: panel.downgrade(),
            }
        });
        let form_id = form.entity_id();
        let weak = panel.downgrade();
        let dismissed = weak.clone();
        let host = window.window_handle();
        let id = window.open_dialog(cx, move |dialog, window, _| {
            let dismissed = dismissed.clone();
            crate::style::dialog(dialog)
                .title(title)
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(320.).to_pixels(window.rem_size()))
                .p(unit(16.))
                .rounded(unit(4.))
                .bg(rgb(OVERLAY))
                .border_color(rgb(palette::SURFACE_EDGE))
                .close_button(false)
                .on_ok(|_, _, _| false)
                .on_close(move |_, _, cx| {
                    let _ = dismissed.update(cx, |panel, cx| {
                        if panel
                            .send_dialog
                            .as_ref()
                            .is_some_and(|dialog| dialog.form == form_id)
                        {
                            panel.send_dialog = None;
                            cx.notify();
                        }
                    });
                })
                .child(form.clone())
        });
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.modifiers != Modifiers::default() || window.window_handle() != host {
                return;
            }
            let consumed = weak
                .update(cx, |panel, cx| {
                    let key = event.keystroke.key.as_str();
                    if key == "escape" {
                        panel.send_escape(form_id, window, cx)
                    } else {
                        panel.send_target_key(form_id, key, window, cx)
                    }
                })
                .unwrap_or(false);
            if consumed {
                window.prevent_default();
                cx.stop_propagation();
            }
        });
        let blur = cx.on_blur(&focus.amount, window, move |panel, _, cx| {
            if panel
                .send_dialog
                .as_ref()
                .is_some_and(|dialog| dialog.form == form_id)
            {
                panel.cancel_send_amount(cx);
            }
        });
        let menu_blur = cx.on_blur(&focus.targets, window, move |panel, _, cx| {
            if let Some(editor) = panel
                .send_dialog
                .as_mut()
                .filter(|dialog| dialog.form == form_id)
                .and_then(SendDialog::editor_mut)
                && editor.destination_open
            {
                editor.destination_open = false;
                cx.notify();
            }
        });
        let activation = cx.observe_window_activation(window, move |panel, window, cx| {
            if !window.is_window_active()
                && panel
                    .send_dialog
                    .as_ref()
                    .is_some_and(|dialog| dialog.form == form_id)
            {
                panel.cancel_send_amount(cx);
                panel.close_send_targets(form_id, window, cx);
            }
        });
        let resize = cx.observe_window_bounds(window, move |panel, _, cx| {
            if panel
                .send_dialog
                .as_ref()
                .is_some_and(|dialog| dialog.form == form_id)
            {
                panel.cancel_send_amount(cx);
            }
        });
        let rem = Cell::new(Theme::global(cx).font_size);
        let zoom = cx.observe_global::<Theme>(move |panel, cx| {
            let size = Theme::global(cx).font_size;
            if rem.replace(size) != size
                && panel
                    .send_dialog
                    .as_ref()
                    .is_some_and(|dialog| dialog.form == form_id)
            {
                panel.cancel_send_amount(cx);
            }
        });
        self.send_dialog = Some(SendDialog {
            id,
            form: form_id,
            root,
            host,
            scope: scope.clone(),
            mode,
            focus,
            _guards: {
                guards.extend([keys, blur, menu_blur, activation, resize, zoom]);
                guards
            },
        });
        initial.focus(window, cx);
        cx.notify();
    }

    fn send_escape(&mut self, form: EntityId, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self
            .send_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.form == form)
        {
            return false;
        }
        self.cancel_send_amount(cx) || self.close_send_targets(form, window, cx)
    }

    fn close_send(&mut self, form: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        if self.send_dialog.as_ref().is_some_and(|dialog| {
            dialog.form == form
                && dialog.host == window.window_handle()
                && crate::window_content_id(window, cx) == Some(dialog.root)
        }) {
            let dialog = self.send_dialog.take().unwrap();
            window.close_dialog_by_id(dialog.id, cx);
            cx.notify();
        }
    }

    pub(super) fn dismiss_send(&mut self, cx: &mut Context<Self>) {
        if let Some(dialog) = self.send_dialog.take() {
            let SendDialog { id, host, root, .. } = dialog;
            cx.defer(move |cx| {
                let _ = host.update(cx, |_, window, cx| {
                    if crate::window_content_id(window, cx) == Some(root) {
                        window.close_dialog_by_id(id, cx);
                    }
                });
            });
            cx.notify();
        }
    }

    pub(super) fn refresh_send(&mut self, cx: &mut Context<Self>) {
        if self.project.read(cx).prompt_active() {
            if self
                .send_dialog
                .as_ref()
                .is_some_and(|dialog| matches!(dialog.mode, Mode::Choose { .. }))
            {
                self.dismiss_send(cx);
                return;
            }
            self.cancel_send_amount(cx);
        }
        let Some(dialog) = &self.send_dialog else {
            return;
        };
        let current = self.state.as_ref().map(|state| &state.stamp);
        if current.is_some_and(|stamp| dialog.scope.same_stamp(stamp)) {
            return;
        }
        // Publication and the panel's projection may notify in either order.
        // Only an acknowledged request can adopt the intervening revision.
        if dialog
            .editor()
            .and_then(|editor| editor.pending.as_ref())
            .zip(current)
            .is_some_and(|(pending, stamp)| {
                pending.document == stamp.document
                    && pending.revision.checked_add(1) == Some(stamp.revision)
            })
        {
            return;
        }
        self.dismiss_send(cx);
    }

    pub(super) fn follow_send(
        &mut self,
        request: &Request,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if !self
            .send_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.pending_for(request).is_some())
        {
            return;
        }
        self.refresh(cx);
        let new_scope = Scope::new(self, window, cx);
        let new_entry = self.send_dialog.as_ref().and_then(|dialog| {
            let pending = dialog.pending_for(request)?;
            let state = self.state.as_ref()?;
            let editor = dialog.editor()?;
            if pending.document != state.stamp.document
                || pending.revision.checked_add(1) != Some(state.stamp.revision)
                || dialog.host != window.window_handle()
                || crate::window_content_id(window, cx) != Some(dialog.root)
            {
                return None;
            }
            let channel = state
                .mixer
                .channels
                .iter()
                .position(|channel| channel.id == editor.source)?;
            let choices = &state.mixer.channels[channel].output_choices;
            let entry = Chain {
                channel,
                tap: editor.tap,
            }
            .entries(&state.mixer)
            .iter()
            .find(|entry| entry.id == editor.entry.id)?;
            Editor::targets(choices, entry).map(|rows| (entry.clone(), rows))
        });
        if let Some((scope, (entry, rows))) = new_scope.zip(new_entry)
            && let Some(dialog) = self.send_dialog.as_mut()
        {
            let editor = dialog.editor_mut().unwrap();
            editor.entry = entry;
            editor.rows = rows;
            editor.pending = None;
            dialog.scope = scope;
            cx.notify();
        } else {
            self.dismiss_send(cx);
        }
    }

    pub(super) fn owns_send_request(&self, request: &Request) -> bool {
        request.send.is_none()
            || self
                .send_dialog
                .as_ref()
                .is_some_and(|dialog| dialog.pending_for(request).is_some())
    }

    #[cfg(test)]
    pub(super) fn test_queue_send_amount(
        &mut self,
        target: String,
        amount: f64,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let form = self.send_dialog.as_ref().unwrap().form;
        self.edit_send(
            form,
            MixerEdit::SetSendAmount { target, amount },
            None,
            window,
            cx,
        );
        assert!(
            self.send_dialog
                .as_ref()
                .unwrap()
                .editor()
                .unwrap()
                .pending
                .is_some()
        );
    }

    pub(super) fn reject_send(&mut self, request: &Request, cx: &mut Context<Self>) {
        if let Some(dialog) = self.send_dialog.as_mut()
            && dialog.pending_for(request).is_some()
        {
            dialog.editor_mut().unwrap().pending = None;
            self.refresh(cx);
            self.refresh_send(cx);
            cx.notify();
        }
    }

    fn choose_send(
        &mut self,
        form: EntityId,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dialog) = self
            .send_dialog
            .as_ref()
            .filter(|dialog| dialog.form == form && dialog.ready(self, window, cx))
        else {
            return;
        };
        let Mode::Choose { rows, .. } = &dialog.mode else {
            return;
        };
        if let Some(op) = rows.get(index).and_then(|row| row.operation.clone()) {
            let scope = dialog.scope.clone();
            self.close_send(form, window, cx);
            self.publish(&scope, op, window, cx);
        }
    }

    fn edit_send(
        &mut self,
        form: EntityId,
        edit: MixerEdit,
        live: Option<GesturePreview>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dialog) = self
            .send_dialog
            .as_ref()
            .filter(|dialog| dialog.form == form && dialog.ready(self, window, cx))
        else {
            return;
        };
        let scope = dialog.scope.clone();
        let stamp = Rc::new(self.state.as_ref().unwrap().stamp.clone());
        let mut request = Request::new(self, &scope, edit, None).with_preview(live);
        request.send = Some(stamp.clone());
        if let Some(editor) = self.send_dialog.as_mut().and_then(SendDialog::editor_mut) {
            editor.pending = Some(stamp);
            cx.emit(request);
            cx.notify();
        }
    }

    fn open_send_targets(&mut self, form: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        if !self
            .send_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.form == form && dialog.ready(self, window, cx))
        {
            return;
        }
        self.cancel_send_amount(cx);
        let dialog = self.send_dialog.as_mut().unwrap();
        let focus = dialog.focus.targets.clone();
        let Some(editor) = dialog.editor_mut() else {
            return;
        };
        editor.active_target = editor
            .rows
            .iter()
            .position(|row| row.selected && row.operation.is_some())
            .or_else(|| editor.rows.iter().position(|row| row.operation.is_some()));
        if let Some(index) = editor.active_target {
            editor.target_scroll.scroll_to_item(index);
        }
        editor.destination_open = true;
        focus.focus(window, cx);
        cx.notify();
    }

    fn close_send_targets(
        &mut self,
        form: EntityId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(dialog) = self
            .send_dialog
            .as_mut()
            .filter(|dialog| dialog.form == form && dialog.host == window.window_handle())
        else {
            return false;
        };
        let focus = dialog.focus.destination.clone();
        let targets_focused = dialog.focus.targets.is_focused(window);
        let Some(editor) = dialog.editor_mut().filter(|editor| editor.destination_open) else {
            return false;
        };
        editor.destination_open = false;
        if targets_focused {
            focus.focus(window, cx);
        }
        cx.notify();
        true
    }

    fn choose_send_target(
        &mut self,
        form: EntityId,
        index: usize,
        rendered_scope: &Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(editor) = self
            .send_dialog
            .as_ref()
            .filter(|dialog| {
                dialog.form == form
                    && rendered_scope.current(self, window, cx)
                    && dialog.ready(self, window, cx)
            })
            .and_then(SendDialog::editor)
            .filter(|editor| editor.destination_open)
        else {
            return;
        };
        let Some(row) = editor.rows.get(index).filter(|row| row.operation.is_some()) else {
            return;
        };
        // An alias can resolve to the current key while its authored text
        // still needs repair. Submit that choice through portable validation.
        let changed = !row.selected || row.label != editor.entry.name;
        let operation = row.operation.clone().unwrap();
        self.close_send_targets(form, window, cx);
        if changed {
            self.edit_send(form, operation, None, window, cx);
        }
    }

    fn send_target_key(
        &mut self,
        form: EntityId,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(dialog) = self
            .send_dialog
            .as_mut()
            .filter(|dialog| dialog.form == form && dialog.focus.targets.is_focused(window))
        else {
            return false;
        };
        let scope = dialog.scope.clone();
        let Some(editor) = dialog.editor_mut().filter(|editor| editor.destination_open) else {
            return false;
        };
        let available = |index: &usize| editor.rows[*index].operation.is_some();
        let next = match key {
            "down" => (editor.active_target.map_or(0, |index| index + 1)..editor.rows.len())
                .find(available),
            "up" => (0..editor.active_target.unwrap_or(editor.rows.len()))
                .rev()
                .find(available),
            "home" => (0..editor.rows.len()).find(available),
            "end" => (0..editor.rows.len()).rev().find(available),
            "enter" | "space" => {
                if let Some(index) = editor.active_target {
                    self.choose_send_target(form, index, &scope, window, cx);
                }
                return true;
            }
            _ => return false,
        };
        if let Some(next) = next {
            editor.active_target = Some(next);
            editor.target_scroll.scroll_to_item(next);
            cx.notify();
        }
        true
    }
}
