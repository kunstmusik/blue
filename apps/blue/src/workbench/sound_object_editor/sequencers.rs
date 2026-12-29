//! JMask and Tracker drafts belong to one placement and one committed revision.
mod jmask;
mod tracker;

use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
pub(in crate::workbench) use tracker::TrackerColumns;

use super::*;
use crate::style::{palette, unit};
use gpui_kit::{
    component::{
        Disableable,
        button::{Button, ButtonVariants},
        input::Textarea,
    },
    prelude::FluentBuilder,
};

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum Field {
    Seed,
    ParameterName(usize),
    JMask(jmask::Key),
    Steps,
    StepsPerBeat,
    Cell {
        track: usize,
        step: usize,
        column: usize,
    },
}

struct DraftField {
    key: Field,
    original: String,
    input: Entity<TextareaState>,
    clean: String,
    _events: Subscription,
    _changed: Subscription,
}

impl DraftField {
    fn changed(&self, cx: &App) -> bool {
        let input = self.input.read(cx);
        input.is_composing() || input.text() != self.clean.as_str()
    }
}

pub(super) struct State {
    pub(super) binding: Rc<SoundObjectBinding>,
    fields: Vec<DraftField>,
    jmask: Option<jmask::Draft>,
    pub(super) jmask_focus: FocusHandle,
    jmask_drag: Option<jmask::Drag>,
    tracker_scroll: UniformListScrollHandle,
    tracker_keyboard: Option<tracker::KeyboardState>,
}

impl State {
    pub(super) fn jmask_gesture_active(&self, window: &Window) -> bool {
        self.jmask_focus.is_focused(window) && self.jmask_drag.is_some()
    }

    pub(super) fn changed(&self, cx: &App) -> bool {
        self.jmask.as_ref().is_some_and(|draft| draft.changed)
            || self.fields.iter().any(|field| field.changed(cx))
    }

    fn field(&self, key: Field) -> Option<&DraftField> {
        if let Some(draft) = &self.jmask {
            return draft
                .field_index(key)
                .and_then(|index| self.fields.get(index));
        }
        self.fields.iter().find(|field| field.key == key)
    }

    fn content(&self, cx: &App) -> Result<SoundObjectContent, String> {
        let mut content = match &self.jmask {
            Some(draft) => SoundObjectContent::JMask {
                settings: draft.settings.clone(),
            },
            None => self.binding.content.clone(),
        };
        for field in &self.fields {
            if field.input.read(cx).is_composing() {
                return Err("Finish composing the field first.".into());
            }
            if !field.changed(cx) {
                continue;
            }
            let value = field.input.read(cx).text().to_string();
            // An imported multiline value must not be silently flattened by an input.
            if field.original != field.clean {
                return Err("This imported value cannot be edited in this field without changing its layout.".into());
            }
            match &mut content {
                SoundObjectContent::JMask { settings } => {
                    jmask::write_field(settings, field.key, &value)?;
                }
                SoundObjectContent::TrackerObject { grid } => {
                    tracker::write_field(grid, field.key, &value)?;
                }
                _ => unreachable!("sequencer state requires JMask or Tracker"),
            }
        }
        Ok(content)
    }
}

fn is_sequencer(content: &SoundObjectContent) -> bool {
    matches!(
        content,
        SoundObjectContent::JMask { .. } | SoundObjectContent::TrackerObject { .. }
    )
}

impl SoundObjectEditor {
    pub(super) fn sync_sequencer(
        &mut self,
        next: Option<&Rc<SoundObjectBinding>>,
        editable_changed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(view) = &self.sequencer else {
            return false;
        };
        if next.is_some_and(|next| Rc::ptr_eq(next, &view.binding))
            && self.inputs_host == window.window_handle()
        {
            if editable_changed {
                cx.notify();
            }
            return true;
        }
        if view.changed(cx)
            && !next.is_some_and(|next| {
                next.document == view.binding.document
                    && next.target == view.binding.target
                    && view.content(cx).is_ok_and(|value| value == next.content)
            })
        {
            // Retain the draft for recovery if an unrelated change makes it stale.
            cx.notify();
        } else {
            self.reset(window, cx, None);
        }
        true
    }

    pub(super) fn reset_sequencer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let previous = self.sequencer.take();
        let Some(binding) = self
            .project
            .read(cx)
            .inspected_sound_object()
            .filter(|binding| is_sequencer(&binding.content))
        else {
            return false;
        };
        let mut previous = previous.filter(|last| {
            last.binding.document == binding.document && last.binding.target == binding.target
        });
        let (fields, jmask) = match &binding.content {
            SoundObjectContent::JMask { settings } => {
                let mut draft = jmask::Draft::new(settings.clone(), false);
                (draft.fields(), Some(draft))
            }
            SoundObjectContent::TrackerObject { grid } => (tracker::fields(grid), None),
            _ => unreachable!("sequencer binding"),
        };
        let mut tracker_keyboard = None;
        if let SoundObjectContent::TrackerObject { grid } = &binding.content {
            let cell_was_focused = previous.as_ref().is_some_and(|state| {
                state.fields.iter().any(|field| {
                    matches!(field.key, Field::Cell { .. })
                        && field.input.focus_handle(cx).is_focused(window)
                })
            });
            let mut keyboard = previous
                .as_mut()
                .and_then(|state| state.tracker_keyboard.take())
                .unwrap_or_else(|| tracker::KeyboardState::new(cx));
            keyboard.clamp(grid);
            if cell_was_focused {
                keyboard.focus.focus(window, cx);
            }
            tracker_keyboard = Some(keyboard);
        }
        self.presentation += 1;
        self.sequencer = Some(State {
            binding,
            fields: fields
                .into_iter()
                .map(|(key, value)| Self::sequence_input(key, value, window, cx))
                .collect(),
            jmask,
            jmask_focus: cx.focus_handle(),
            jmask_drag: None,
            tracker_keyboard,
            tracker_scroll: previous
                .map_or_else(UniformListScrollHandle::new, |last| last.tracker_scroll),
        });
        true
    }

    fn sequence_input(
        key: Field,
        original: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> DraftField {
        let input = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(1)
                .soft_wrap(false)
                .submit_on_enter(true)
                .default_value(original.clone())
        });
        let clean = input.read(cx).text().to_string();
        let id = input.entity_id();
        let events = crate::workbench::listeners::listen(
            cx,
            &input,
            window,
            move |view, input, event, window, cx| {
                if matches!(event, InputEvent::Change)
                    && view
                        .sequencer
                        .as_ref()
                        .and_then(|state| state.field(key))
                        .is_some_and(|field| field.input.entity_id() == id)
                {
                    view.cancel_object_test(cx);
                }
                if matches!(event, InputEvent::PressEnter { shift: false, .. })
                    && !input.read(cx).is_composing()
                    && view
                        .sequencer
                        .as_ref()
                        .and_then(|view| view.field(key))
                        .is_some_and(|field| field.input.entity_id() == id && field.changed(cx))
                    && let Some(scope) = view.scope(window, cx)
                    && view.current(&scope, window, cx)
                {
                    cx.emit(Request::Apply(scope));
                }
            },
        );
        let changed = cx.observe(&input, |view, input, cx| {
            if input.read(cx).is_composing() {
                view.cancel_object_test(cx);
            }
            cx.notify();
        });
        DraftField {
            key,
            original,
            input,
            clean,
            _events: events,
            _changed: changed,
        }
    }

    pub(super) fn submit_sequence_field(&self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.visible || self.host != window.window_handle() {
            return;
        }
        if let Some(view) = &self.sequencer
            && view.fields.iter().any(|f| {
                !f.input.read(cx).is_composing() && f.input.focus_handle(cx).is_focused(window)
            })
        {
            cx.stop_propagation();
            if view.changed(cx)
                && let Some(scope) = self.scope(window, cx)
                && self.current(&scope, window, cx)
            {
                cx.emit(Request::Apply(scope));
            }
        }
    }

    pub(super) fn cancel_sequence_field(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.visible || self.host != window.window_handle() {
            return false;
        }
        if !self.sequencer.as_ref().is_some_and(|view| {
            view.fields.iter().any(|field| {
                field.changed(cx)
                    && !field.input.read(cx).is_composing()
                    && field.input.focus_handle(cx).is_focused(window)
            })
        }) {
            return false;
        }
        self.reset(window, cx, None);
        true
    }

    pub(super) fn prepare_sequence(
        &self,
        view: &State,
        cx: &App,
    ) -> Result<Option<SoundObjectPatch>, String> {
        if !view.changed(cx) {
            return Ok(None);
        }
        if self.inspector_pending || self.readonly(cx) {
            return Err(
                "The JMask or Tracker placement changed. Cancel the edit to reload it.".into(),
            );
        }
        Ok(Some(view.binding.patch(SoundObjectEdit::SetContent {
            content: view.content(cx)?,
        })))
    }

    fn change_sequence(
        &mut self,
        scope: &Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut SoundObjectContent) -> Result<(), String>,
    ) {
        if !self.current(scope, window, cx) || self.has_draft(cx) {
            return;
        }
        let mut content = scope.binding.content.clone();
        match edit(&mut content) {
            Ok(()) if content != scope.binding.content => {
                cx.emit(Request::CommitContent(scope.clone(), content));
            }
            Ok(()) => {}
            Err(message) => self.report(message, cx),
        }
    }

    pub(super) fn render_sequencer(&self, window: &Window, cx: &Context<Self>) -> Div {
        let state = self.sequencer.as_ref().expect("sequencer state");
        let scope = self.rendered_scope(&state.binding, self.presentation, window, cx);
        let editable = scope
            .as_ref()
            .is_some_and(|scope| self.current(scope, window, cx));
        let dirty = state.changed(cx);
        let changes = self.sequence_controls(&scope, editable, dirty, cx);
        match &state.binding.content {
            SoundObjectContent::JMask { .. } => {
                let test = scope.clone().map(TestScope::Content);
                self.jmask_view(state, scope, editable, dirty, changes, cx)
                    .on_key_down(cx.listener(move |view, event: &KeyDownEvent, window, cx| {
                        if test_shortcut(&event.keystroke)
                            && let Some(scope) = &test
                        {
                            cx.stop_propagation();
                            view.test(scope, window, cx);
                        }
                    }))
            }
            SoundObjectContent::TrackerObject { grid } => {
                self.tracker_view(grid, state, scope, editable, changes, cx)
            }
            _ => unreachable!("sequencer renderer"),
        }
    }

    fn sequence_controls(
        &self,
        scope: &Option<Scope>,
        editable: bool,
        dirty: bool,
        cx: &Context<Self>,
    ) -> Div {
        let apply = scope.clone();
        let test = scope.clone().filter(|_| editable).map(TestScope::Content);
        let presentation = self.presentation;
        div()
            .flex()
            .items_center()
            .gap(unit(4.))
            .when(dirty, |row| {
                row.child(
                    button("sequencer-apply", "Apply")
                        .debug_selector(|| "sequencer-apply".into())
                        .disabled(!editable)
                        .on_click(cx.listener(move |view, _, window, cx| {
                            if let Some(scope) = &apply
                                && view.current(scope, window, cx)
                            {
                                cx.emit(Request::Apply(scope.clone()));
                            }
                        })),
                )
                .child(
                    button("sequencer-cancel", "Cancel")
                        .debug_selector(|| "sequencer-cancel".into())
                        .on_click(cx.listener(move |view, _, window, cx| {
                            if view.visible
                                && view.host == window.window_handle()
                                && view.presentation == presentation
                            {
                                view.reset(window, cx, None);
                            }
                        })),
                )
            })
            .child(self.test_button("sequencer-test", test, cx))
    }
}

fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    Button::new(id)
        .outline()
        .compact()
        .h(unit(22.))
        .px(unit(6.))
        .py_0()
        .blue_label(label)
}

fn toolbar() -> Div {
    div()
        .flex()
        .flex_wrap()
        .flex_none()
        .items_center()
        .gap(unit(6.))
        .px(unit(8.))
        .py(unit(4.))
        .border_b_1()
        .border_color(rgb(palette::BORDER))
        .bg(rgb(palette::PANEL_HEADER))
        .blue_text(TextRole::Callout)
        .text_color(rgb(palette::MUTED))
}

fn input(field: &DraftField, label: &'static str, editable: bool) -> crate::style::CompactTextarea {
    crate::style::compact_textarea(
        Textarea::new(&field.input)
            .readonly(!editable)
            .aria_label(label),
        23.,
    )
}

fn control(
    state: &State,
    key: Field,
    id: impl Into<String>,
    label: &'static str,
    width: f32,
    editable: bool,
) -> Div {
    let id = id.into();
    div()
        .flex()
        .items_center()
        .gap(unit(4.))
        .child(label)
        .children(state.field(key).map(|field| {
            div()
                .debug_selector(move || id.clone())
                .w(unit(width))
                .child(input(field, label, editable))
        }))
}

fn surface(notice: Option<&str>) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .min_h_0()
        .min_w_0()
        .blue_text(TextRole::Callout)
        .children(notice.map(|notice| {
            div()
                .flex_none()
                .px(unit(8.))
                .py(unit(4.))
                .text_color(rgb(palette::DANGER))
                .child(notice.to_owned())
        }))
}
