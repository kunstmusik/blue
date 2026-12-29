//! Revision-bound timing settings for the active Notes editor.
mod controls;
mod ruler;

use super::*;
use blue_data::project::PianoRollZoom;
use gpui_kit::component::{WindowExt, dialog::DialogId, menu::PopupMenu};
use ruler::RulerForm;

#[derive(Clone)]
struct TimingScope {
    binding: Rc<PianoRollBinding>,
    generation: u64,
    prompt_epoch: Option<u64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TimingButton {
    ToggleSnap,
    Ruler,
}

enum TimingAction {
    ToggleSnap {
        mouse: bool,
    },
    OpenSteps,
    SetStep {
        epoch: u64,
        value: &'static str,
    },
    OpenRuler,
    ApplyRuler(ruler::RulerValues),
    Zoom {
        direction: PianoRollZoom,
        host: AnyWindowHandle,
        root: EntityId,
    },
}

pub(crate) struct PianoTimingRequest {
    scope: TimingScope,
    action: TimingAction,
}

impl PianoTimingRequest {
    pub(crate) fn is_zoom(&self) -> bool {
        matches!(self.action, TimingAction::Zoom { .. })
    }
}

impl EventEmitter<PianoTimingRequest> for PianoRollEditor {}

struct TimingPress {
    button: TimingButton,
    frame: GridFrame,
    rem: Pixels,
    generation: u64,
    _activation: Subscription,
}

struct StepMenu {
    epoch: u64,
    view: Entity<PopupMenu>,
    _dismiss: Subscription,
    _activation: Subscription,
}

struct RulerDialog {
    id: DialogId,
    owner: AnyWindowHandle,
    content: Option<EntityId>,
    scope: TimingScope,
    form: Entity<RulerForm>,
}

pub(super) struct TimingState {
    generation: u64,
    focus: FocusHandle,
    toggle_focus: FocusHandle,
    ruler_focus: FocusHandle,
    step_epoch: u64,
    step_focus: FocusHandle,
    press: Option<TimingPress>,
    step_menu: Option<StepMenu>,
    ruler: Option<RulerDialog>,
}

impl TimingState {
    pub(super) fn new(cx: &mut App) -> Self {
        Self {
            generation: 0,
            focus: cx.focus_handle(),
            toggle_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            ruler_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            step_epoch: 0,
            step_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            press: None,
            step_menu: None,
            ruler: None,
        }
    }

    pub(super) fn cancel(&mut self, cx: &mut App) -> bool {
        self.generation += 1;
        let press = self.press.take().is_some();
        let menu = self.step_menu.take().is_some();
        let Some(dialog) = self.ruler.take() else {
            return press || menu;
        };
        // Cancel can run from a project or dock observer without its Window.
        // Close this dialog by ID after the current callback exits.
        cx.defer(move |cx| {
            let _ = dialog.owner.update(cx, |_, window, cx| {
                if crate::window_content_id(window, cx) == dialog.content {
                    window.close_dialog_by_id(dialog.id, cx);
                }
            });
        });
        true
    }
}

impl PianoRollEditor {
    fn timing_binding(&self, cx: &App) -> Option<&Rc<PianoRollBinding>> {
        let binding = self.binding.as_ref()?;
        (self.tab == RollTab::Notes
            && self.dock.geometry(cx).is_some()
            && self.properties_editable(binding, cx))
        .then_some(binding)
    }

    fn timing_scope(&self, cx: &App) -> Option<TimingScope> {
        Some(TimingScope {
            binding: self.timing_binding(cx)?.clone(),
            generation: self.timing.generation,
            prompt_epoch: self.prompt_epoch,
        })
    }

    fn timing_scope_is_current(&self, scope: &TimingScope, cx: &App) -> bool {
        self.timing.generation == scope.generation
            && self.prompt_epoch == scope.prompt_epoch
            && self
                .timing_binding(cx)
                .is_some_and(|binding| Rc::ptr_eq(binding, &scope.binding))
    }

    fn emit_timing(
        &self,
        scope: TimingScope,
        action: TimingAction,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if window.is_window_active() && self.timing_scope_is_current(&scope, cx) {
            cx.emit(PianoTimingRequest { scope, action });
        }
    }

    pub(crate) fn timing_request_is_current(
        &self,
        request: &PianoTimingRequest,
        window: &Window,
        cx: &App,
    ) -> bool {
        self.timing_scope_is_current(&request.scope, cx)
            && match request.action {
                TimingAction::SetStep { epoch, .. } => self.timing.step_epoch == epoch,
                TimingAction::Zoom { host, root, .. } => {
                    self.zoom_focus(window, cx) == Some(root)
                        && host == window.window_handle()
                        && self.zoom_idle(cx)
                }
                _ => true,
            }
    }

    fn zoom_focus(&self, window: &Window, cx: &App) -> Option<EntityId> {
        if self.tab == RollTab::Notes
            && self.host == window.window_handle()
            && window.is_window_active()
            && self.focus.is_focused(window)
            && self.frame(window, cx).is_some()
        {
            crate::window_content_id(window, cx)
        } else {
            None
        }
    }

    fn zoom_idle(&self, cx: &App) -> bool {
        self.gesture.is_none()
            && self.pending.is_none()
            && self.menu.is_none()
            && !self.field_lane.resizing()
            && self.timing.press.is_none()
            && self.timing.ruler.is_none()
            && self.timing.step_menu.is_none()
            && !self.has_property_draft(cx)
    }

    fn zoom_request(
        &self,
        direction: PianoRollZoom,
        root: EntityId,
        window: &Window,
        cx: &App,
    ) -> Option<PianoTimingRequest> {
        if !self.zoom_idle(cx) {
            return None;
        }
        Some(PianoTimingRequest {
            scope: self.timing_scope(cx)?,
            action: TimingAction::Zoom {
                direction,
                host: window.window_handle(),
                root,
            },
        })
    }

    #[cfg(test)]
    pub(crate) fn zoom_request_for_test(
        &self,
        direction: PianoRollZoom,
        window: &Window,
        cx: &App,
    ) -> Option<PianoTimingRequest> {
        self.zoom_request(direction, self.zoom_focus(window, cx)?, window, cx)
    }

    pub(super) fn cancel_timing_press(&mut self) -> bool {
        self.timing.press.take().is_some()
    }

    pub(crate) fn prepare_timing_request(
        &mut self,
        request: &PianoTimingRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<PianoRollChange> {
        // Only the synchronous Workbench handler which checked the exact
        // request may rebase across a successful text-draft settlement.
        let binding = self.timing_binding(cx)?;
        if request.scope.prompt_epoch != self.prompt_epoch
            || !same_target(binding, &request.scope.binding)
            || self.has_property_draft(cx)
        {
            return None;
        }
        let operation = match &request.action {
            TimingAction::OpenSteps => {
                self.open_steps(window, cx);
                return None;
            }
            TimingAction::OpenRuler => {
                self.open_ruler(window, cx);
                return None;
            }
            TimingAction::ToggleSnap { mouse } => {
                if *mouse {
                    window.focus(&self.focus, cx);
                }
                PianoRollEdit::SetSnap {
                    enabled: !binding.roll.snap_enabled,
                    value: binding.roll.snap_value.clone(),
                }
            }
            TimingAction::SetStep { value, .. } => PianoRollEdit::SetSnap {
                enabled: binding.roll.snap_enabled,
                value: (*value).into(),
            },
            TimingAction::ApplyRuler(draft) => draft.operation(),
            TimingAction::Zoom { direction, .. } => PianoRollEdit::Zoom {
                direction: *direction,
            },
        };
        Some(binding.patch(operation))
    }

    pub(super) fn watch_timing_keys(cx: &mut Context<Self>) -> Subscription {
        let editor = cx.weak_entity();
        cx.intercept_keystrokes(move |event, window, cx| {
            let key = &event.keystroke;
            let zoom = zoom_direction(key);
            let toggle_snap = key.key.eq_ignore_ascii_case("s")
                && key.modifiers
                    == (Modifiers {
                        alt: true,
                        ..Modifiers::default()
                    });
            if zoom.is_none() && !toggle_snap {
                return;
            }
            let _ = editor.update(cx, |editor, cx| {
                if editor.resource.is_some() {
                    if editor.zoom_focus(window, cx).is_some() {
                        cx.stop_propagation();
                        if editor.zoom_idle(cx)
                            && let Some(binding) = editor.binding.clone()
                            && editor.valid_target(&binding, true, window, cx)
                        {
                            let op = match zoom {
                                Some(direction) => PianoRollEdit::Zoom { direction },
                                None => PianoRollEdit::SetSnap {
                                    enabled: !binding.roll.snap_enabled,
                                    value: binding.roll.snap_value.clone(),
                                },
                            };
                            editor.change_resource(
                                &binding,
                                super::ResourceChange::Edit(op),
                                window,
                                cx,
                            );
                        }
                    }
                    return;
                }
                if let Some(direction) = zoom {
                    if let Some(root) = editor.zoom_focus(window, cx) {
                        // A focused roll owns these keys even at a bound or
                        // during a gesture. Do not fall through to app zoom.
                        cx.stop_propagation();
                        if let Some(request) = editor.zoom_request(direction, root, window, cx) {
                            cx.emit(request);
                        }
                    }
                    return;
                }
                if window.window_handle() != editor.host {
                    return;
                }
                if editor.timing.ruler.is_some()
                    || editor.timing.step_menu.is_some()
                    || (!editor.focus.is_focused(window)
                        && !editor.timing.focus.contains_focused(window, cx))
                {
                    return;
                }
                if let Some(scope) = editor.timing_scope(cx) {
                    editor.emit_timing(
                        scope,
                        TimingAction::ToggleSnap { mouse: false },
                        window,
                        cx,
                    );
                    cx.stop_propagation();
                }
            });
        })
    }

    fn press_timing_button(
        &mut self,
        button: TimingButton,
        generation: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.prevent_default();
        self.timing.press = None;
        if self.timing.generation != generation
            || !window.is_window_active()
            || self.timing_binding(cx).is_none()
        {
            return;
        }
        let Some(frame) = self.frame(window, cx) else {
            return;
        };
        self.timing.press = Some(TimingPress {
            button,
            frame,
            rem: window.rem_size(),
            generation,
            _activation: cx.observe_window_activation(window, |editor, window, _| {
                if !window.is_window_active() {
                    editor.timing.press = None;
                }
            }),
        });
    }

    fn release_timing_button(
        &mut self,
        button: TimingButton,
        generation: u64,
        event: &ClickEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if generation != self.timing.generation {
            return;
        }
        if let ClickEvent::Mouse(event) = event {
            let Some(press) = self.timing.press.take() else {
                return;
            };
            if press.button != button
                || press.generation != generation
                || press.rem != window.rem_size()
                || cx.theme().font_size != press.rem
                || self.frame(window, cx).as_ref() != Some(&press.frame)
                || event.down.button != MouseButton::Left
                || event.up.button != MouseButton::Left
            {
                return;
            }
        }
        let Some(scope) = self.timing_scope(cx) else {
            return;
        };
        let action = match button {
            TimingButton::ToggleSnap => TimingAction::ToggleSnap {
                mouse: matches!(event, ClickEvent::Mouse(_)),
            },
            TimingButton::Ruler => TimingAction::OpenRuler,
        };
        self.emit_timing(scope, action, window, cx);
    }
}

fn zoom_direction(key: &Keystroke) -> Option<PianoRollZoom> {
    let modifiers = key.modifiers;
    if modifiers.alt || !(modifiers.control || modifiers.platform) {
        return None;
    }
    match key.key.as_str() {
        "=" | "+" => Some(PianoRollZoom::HorizontalIn),
        "-" if !modifiers.shift => Some(PianoRollZoom::HorizontalOut),
        "down" if !modifiers.shift => Some(PianoRollZoom::VerticalIn),
        "up" if !modifiers.shift => Some(PianoRollZoom::VerticalOut),
        _ if key.key_char.as_deref() == Some("+") => Some(PianoRollZoom::HorizontalIn),
        _ => None,
    }
}
