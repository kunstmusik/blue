//! The active table cell holds a revision-bound draft. Workbench consumes it
//! when editing finishes and owns the durable command, including its errors.
use super::Orchestra;
use blue_data::project::{ArrangementEdit, ArrangementPatch, BlueX7Edit, ProjectOperation};
use gpui_kit::{
    component::input::{InputEvent, TextareaState},
    *,
};
use std::rc::Rc;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::workbench) enum FieldKind {
    Id,
    Name,
    BlueX7Name,
    BlueX7Control(usize, i64),
}

pub(in crate::workbench) struct FinishField(pub EntityId);

impl EventEmitter<FinishField> for Orchestra {}

pub(super) struct Field {
    input: Entity<TextareaState>,
    kind: FieldKind,
    base: ArrangementPatch,
    initial: String,
    domain: Option<(i64, i64)>,
    announced_dirty: bool,
    _input: Subscription,
    _keys: Subscription,
}

impl Field {
    fn target(&self) -> &str {
        match &self.base.op {
            ArrangementEdit::Renumber { target, .. }
            | ArrangementEdit::Rename { target, .. }
            | ArrangementEdit::BlueX7 { target, .. } => target,
            _ => unreachable!("inline field must own an assignment"),
        }
    }

    fn dirty(&self, cx: &App) -> bool {
        self.input.read(cx).text() != self.initial.as_str()
    }
}

impl Orchestra {
    pub(in crate::workbench) fn field_input(
        &self,
        kind: FieldKind,
        target: &str,
    ) -> Option<&Entity<TextareaState>> {
        let field = self.field.as_ref()?;
        (field.kind == kind && field.target() == target).then_some(&field.input)
    }

    pub(in crate::workbench) fn has_blue_x7_field(&self) -> bool {
        self.field.as_ref().is_some_and(|field| {
            matches!(
                field.kind,
                FieldKind::BlueX7Name | FieldKind::BlueX7Control(..)
            )
        })
    }

    pub(super) fn finish_blue_x7_press(&self, cx: &mut Context<Self>) -> bool {
        let active = self.has_blue_x7_field();
        if active {
            self.finish_field(cx);
        }
        active
    }

    pub(in crate::workbench) fn current_field(&self) -> Option<EntityId> {
        self.field.as_ref().map(|field| field.input.entity_id())
    }

    pub(in crate::workbench) fn field_focused(&self, window: &Window, cx: &App) -> bool {
        self.field
            .as_ref()
            .is_some_and(|field| field.input.focus_handle(cx).is_focused(window))
    }

    pub(in crate::workbench) fn field_composing(&self, cx: &App) -> bool {
        self.field
            .as_ref()
            .is_some_and(|field| field.input.read(cx).is_composing())
    }

    pub(in crate::workbench) fn field_dirty(&self, cx: &App) -> bool {
        self.field.as_ref().is_some_and(|field| field.dirty(cx))
            || self.surface.read(cx).field_dirty(cx)
    }

    pub(in crate::workbench) fn prepare_field(
        &self,
        cx: &App,
    ) -> Result<Option<ProjectOperation>, &'static str> {
        let Some(field) = self.field.as_ref().filter(|field| field.dirty(cx)) else {
            return Ok(None);
        };
        let mut base = field.base.clone();
        let value = field.input.read(cx).text().to_string();
        match &mut base.op {
            ArrangementEdit::Renumber { id, .. } => *id = value,
            ArrangementEdit::Rename { name, .. } => *name = value,
            ArrangementEdit::BlueX7 {
                edit: BlueX7Edit::SetControl { value: fixed, .. },
                ..
            } => {
                let FieldKind::BlueX7Control(_, offset) = field.kind else {
                    unreachable!()
                };
                let (min, max) = field.domain.expect("BlueX7 numeric field has a domain");
                *fixed = value
                    .trim()
                    .parse::<i64>()
                    .map_err(|_| "Enter an integer or press Escape to cancel the edit.")?
                    .clamp(min + offset, max + offset)
                    - offset;
            }
            _ => unreachable!("inline field only holds an instrument field"),
        }
        Ok(Some(ProjectOperation::Arrangement(base)))
    }

    pub(in crate::workbench) fn cancel_field(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(field) = self.field.take() else {
            return;
        };
        if field.input.focus_handle(cx).is_focused(window) {
            window.blur(cx);
        }
        cx.notify();
    }

    pub(in crate::workbench) fn begin_field(
        &mut self,
        kind: FieldKind,
        target: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(input) = self.field_input(kind, target) {
            input.update(cx, |input, cx| input.focus(window, cx));
            return true;
        }
        let project = self.project.read(cx);
        if self.field.is_some() || !project.can_set_range(cx) {
            return false;
        }
        let Some(row) = project.instruments().iter().find(|row| row.id == target) else {
            return false;
        };
        let document = project.history().unwrap().document();
        let mut domain = None;
        let (value, op) = match kind {
            FieldKind::Id => (
                row.arrangement_id.clone(),
                ArrangementEdit::Renumber {
                    target: row.id.clone(),
                    id: row.arrangement_id.clone(),
                },
            ),
            FieldKind::Name | FieldKind::BlueX7Name => (
                row.name.clone(),
                ArrangementEdit::Rename {
                    target: row.id.clone(),
                    name: row.name.clone(),
                },
            ),
            FieldKind::BlueX7Control(index, offset) => {
                if project.selected_instrument() != Some(target) {
                    return false;
                }
                let Ok(voice) = document.blue_x7(target) else {
                    return false;
                };
                let Some(control) = voice.controls.get(index) else {
                    return false;
                };
                if control.automated {
                    return false;
                }
                domain = Some((control.min, control.max));
                let value = self.blue_x7.field_value(&voice, control);
                (
                    value.map_or_else(String::new, |value| (value + offset).to_string()),
                    ArrangementEdit::BlueX7 {
                        target: target.into(),
                        edit: BlueX7Edit::SetControl {
                            key: control.key.clone(),
                            value: control.value,
                        },
                    },
                )
            }
        };
        let base = document.arrangement_patch(op);
        let input = cx.new(|cx| {
            // A textarea constrained to one row keeps legacy tabs and line
            // breaks in the draft. InputState would strip them on creation.
            let mut input = TextareaState::new(window, cx)
                .rows(1)
                .soft_wrap(false)
                .submit_on_enter(true)
                .default_value(value.clone());
            input.set_scrollbar_renderer(Some(Rc::new(|_, _, _| div().into_any_element())));
            if matches!(kind, FieldKind::Name | FieldKind::BlueX7Name) {
                input = input.placeholder("(unnamed)");
            }
            input
        });
        let id = input.entity_id();
        let host = window.window_handle();
        let root = crate::window_content_id(window, cx);
        let input_events = crate::workbench::listeners::listen(
            cx,
            &input,
            window,
            move |this, input, event, window, cx| {
                if crate::window_content_id(window, cx) != root || this.current_field() != Some(id)
                {
                    return;
                }
                match event {
                    InputEvent::Change => {
                        let field = this.field.as_mut().unwrap();
                        let dirty = field.dirty(cx);
                        if field.announced_dirty != dirty {
                            field.announced_dirty = dirty;
                            cx.notify();
                        }
                    }
                    InputEvent::PressEnter { .. } | InputEvent::Blur
                        if !input.read(cx).is_composing() =>
                    {
                        this.finish_field(cx);
                    }
                    _ => {}
                }
            },
        );
        let orchestra = cx.weak_entity();
        let keys = cx.intercept_keystrokes(move |event, window, cx| {
            let key = event.keystroke.key.as_str();
            let mods = event.keystroke.modifiers;
            if mods
                != (Modifiers {
                    shift: mods.shift,
                    ..Default::default()
                })
                || !matches!(
                    (key, mods.shift),
                    ("tab", _) | ("escape", false) | ("enter", true)
                )
                || window.window_handle() != host
                || crate::window_content_id(window, cx) != root
            {
                return;
            }
            let _ = orchestra.update(cx, |this, cx| {
                if this.current_field() != Some(id) || !this.field_focused(window, cx) {
                    return;
                }
                // A one-row textarea must not indent or insert a newline
                // over a marked composition. Escape belongs to the IME.
                if this.field_composing(cx) {
                    if key != "escape" {
                        cx.stop_propagation();
                    }
                    return;
                }
                cx.stop_propagation();
                match (key, mods.shift) {
                    ("escape", _) => this.cancel_field(window, cx),
                    ("tab", true) => window.focus_prev(cx),
                    ("tab", false) => window.focus_next(cx),
                    _ => this.finish_field(cx),
                }
            });
        });
        self.field = Some(Field {
            input: input.clone(),
            kind,
            base,
            initial: value,
            domain,
            announced_dirty: false,
            _input: input_events,
            _keys: keys,
        });
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_selected_range(0..input.text().len(), cx);
        });
        cx.notify();
        true
    }

    pub(super) fn finish_field(&self, cx: &mut Context<Self>) {
        let Some(field) = &self.field else {
            return;
        };
        if field.input.read(cx).is_composing() {
            return;
        }
        // Only the owner can move focus after consuming this EntityId.
        // A forced blur here would deliver a second request on rejection.
        cx.emit(FinishField(field.input.entity_id()));
    }
}
