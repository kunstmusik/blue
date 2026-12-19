//! Editable definitions for the roll bound to the Properties form.
mod stepper;
mod view;

use super::*;
use blue_data::project::{PianoFieldDefinition, PianoFieldType};
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};

const COLUMNS: [FieldColumn; 4] = [
    FieldColumn::Name,
    FieldColumn::Min,
    FieldColumn::Max,
    FieldColumn::Default,
];

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum FieldColumn {
    Name,
    Min,
    Max,
    Default,
}

impl FieldColumn {
    fn display(self, field: &PianoFieldDefinition) -> String {
        match self {
            Self::Name => field.field_name.replace(['\r', '\n', '\t'], ""),
            Self::Min => field.min_value.to_string(),
            Self::Max => field.max_value.to_string(),
            Self::Default => field.default_value.to_string(),
        }
    }
}

struct FieldRow {
    inputs: [Entity<InputState>; 4],
    clean: [Rope; 4],
    type_focus: FocusHandle,
    remove_focus: FocusHandle,
    _events: [Subscription; 4],
}

impl FieldRow {
    fn new(
        index: usize,
        definition: &PianoFieldDefinition,
        window: &mut Window,
        cx: &mut Context<PianoRollEditor>,
    ) -> Self {
        let display = COLUMNS.map(|column| column.display(definition));
        let inputs = display
            .each_ref()
            .map(|value| cx.new(|cx| InputState::new(window, cx).default_value(value.clone())));
        let events = COLUMNS.map(|column| {
            cx.subscribe_in(
                &inputs[column as usize],
                window,
                move |editor, input, event, window, cx| {
                    editor.property_input_event(
                        PropertyInput::Additional(index, column),
                        input,
                        event,
                        window,
                        cx,
                    );
                },
            )
        });
        Self {
            inputs,
            clean: display.each_ref().map(|value| Rope::from(value.as_str())),
            type_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            remove_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            _events: events,
        }
    }

    fn reset(
        &mut self,
        definition: &PianoFieldDefinition,
        window: &mut Window,
        cx: &mut Context<PianoRollEditor>,
    ) {
        for column in COLUMNS {
            let index = column as usize;
            let text = column.display(definition);
            let clean = Rope::from(text.as_str());
            let input = &self.inputs[index];
            if input.read(cx).text() != &clean || input.read(cx).is_composing() {
                input.update(cx, |input, cx| {
                    let selection = input.selections();
                    let offset = input.scroll_offset();
                    input.set_value(text, window, cx);
                    input.set_selections(selection, cx);
                    input.set_scroll_offset(offset, cx);
                });
            }
            self.clean[index] = clean;
        }
    }

    fn pending(&self, column: FieldColumn, cx: &App) -> bool {
        let index = column as usize;
        let input = self.inputs[index].read(cx);
        input.is_composing() || input.text() != &self.clean[index]
    }
}

pub(super) struct FieldTable {
    rows: Vec<FieldRow>,
    add_focus: FocusHandle,
    horizontal: ScrollHandle,
    revealed: Rc<Cell<Option<FieldReveal>>>,
    menu: Option<FieldMenu>,
    remove_press: Option<RemovePress>,
}

impl FieldTable {
    pub(super) fn new(
        fields: &[PianoFieldDefinition],
        window: &mut Window,
        cx: &mut Context<PianoRollEditor>,
    ) -> Self {
        Self {
            rows: Self::rows(fields, window, cx),
            add_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            horizontal: ScrollHandle::new(),
            revealed: Rc::default(),
            menu: None,
            remove_press: None,
        }
    }

    fn rows(
        fields: &[PianoFieldDefinition],
        window: &mut Window,
        cx: &mut Context<PianoRollEditor>,
    ) -> Vec<FieldRow> {
        fields
            .iter()
            .enumerate()
            .map(|(index, field)| FieldRow::new(index, field, window, cx))
            .collect()
    }

    pub(super) fn reset(
        &mut self,
        before: &[PianoFieldDefinition],
        after: &[PianoFieldDefinition],
        window: &mut Window,
        cx: &mut Context<PianoRollEditor>,
    ) {
        // A rename can keep its text entity. An insertion, removal or move
        // replaces ordinal-bound controls so focus cannot drift to a sibling.
        let order_changed = before
            .iter()
            .zip(after)
            .filter(|(a, b)| a.field_name != b.field_name)
            .take(2)
            .count()
            == 2;
        if before.len() != after.len() || order_changed {
            let field_focused = self.rows.iter().any(|row| {
                row.type_focus.is_focused(window)
                    || row.remove_focus.is_focused(window)
                    || row
                        .inputs
                        .iter()
                        .any(|input| input.focus_handle(cx).is_focused(window))
            });
            self.rows = Self::rows(after, window, cx);
            if field_focused {
                window.focus(&self.add_focus, cx);
            }
        } else {
            for (row, definition) in self.rows.iter_mut().zip(after) {
                row.reset(definition, window, cx);
            }
        }
        self.request_reveal();
    }

    pub(super) fn input(&self, row: usize, column: FieldColumn) -> Option<&Entity<InputState>> {
        Some(&self.rows.get(row)?.inputs[column as usize])
    }

    pub(super) fn pending(&self, row: usize, column: FieldColumn, cx: &App) -> bool {
        self.rows
            .get(row)
            .is_some_and(|row| row.pending(column, cx))
    }

    pub(super) fn first_pending(&self, cx: &App) -> Option<(usize, FieldColumn)> {
        self.rows.iter().enumerate().find_map(|(index, row)| {
            COLUMNS
                .into_iter()
                .find(|&column| row.pending(column, cx))
                .map(|column| (index, column))
        })
    }

    pub(super) fn values(&self, cx: &App) -> Vec<[Rope; 4]> {
        self.rows
            .iter()
            .map(|row| {
                row.inputs
                    .each_ref()
                    .map(|input| input.read(cx).text().clone())
            })
            .collect()
    }

    pub(super) fn text_is_focused(&self, window: &Window, cx: &App) -> bool {
        self.rows.iter().flat_map(|row| &row.inputs).any(|input| {
            input.focus_handle(cx).is_focused(window) && !input.read(cx).is_composing()
        })
    }

    pub(super) fn request_reveal(&self) {
        self.revealed.set(None);
    }

    pub(super) fn operation(
        &self,
        index: usize,
        current: &PianoFieldDefinition,
        cx: &App,
    ) -> Result<Option<PianoRollEdit>, PropertyError> {
        if let Some((other, column)) =
            self.rows
                .iter()
                .enumerate()
                .skip(index + 1)
                .find_map(|(row, value)| {
                    COLUMNS
                        .into_iter()
                        .find(|&column| value.pending(column, cx))
                        .map(|column| (row, column))
                })
        {
            return Err(PropertyError {
                field: PropertyInput::Additional(other, column),
                message: "Finish or cancel the current field edit before changing another field.",
            });
        }
        let row = &self.rows[index];
        let mut definition = current.clone();
        for column in COLUMNS {
            let input = row.inputs[column as usize].read(cx);
            let error = |message| PropertyError {
                field: PropertyInput::Additional(index, column),
                message,
            };
            if input.is_composing() {
                return Err(error(
                    "Finish composing the Piano Roll field before applying the edit.",
                ));
            }
            if input.text() == &row.clean[column as usize] {
                continue;
            }
            let value = input.text().to_string();
            if column == FieldColumn::Name {
                definition.field_name = value;
                continue;
            }
            let value = value
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite())
                .ok_or_else(|| error("Enter a finite value for this Piano Roll field."))?;
            match column {
                FieldColumn::Min => definition.min_value = value,
                FieldColumn::Max => definition.max_value = value,
                FieldColumn::Default => definition.default_value = value,
                FieldColumn::Name => unreachable!(),
            }
        }
        Ok((definition != *current).then_some(PianoRollEdit::UpdateField { index, definition }))
    }
}

#[derive(Clone)]
enum FieldAction {
    Add,
    Remove(usize),
    OpenType(usize),
    Step {
        index: usize,
        column: FieldColumn,
        delta: f64,
    },
    SetType(usize, PianoFieldType),
}

pub(crate) struct PianoFieldRequest {
    action: FieldAction,
    binding: Rc<PianoRollBinding>,
    generation: u64,
    property_generation: u64,
    prompt_epoch: Option<u64>,
}

impl PianoFieldRequest {
    pub(crate) fn opens_type_menu(&self) -> bool {
        matches!(self.action, FieldAction::OpenType(_))
    }
}

impl EventEmitter<PianoFieldRequest> for PianoRollEditor {}

struct FieldMenu {
    index: usize,
    view: Entity<PopupMenu>,
    _dismiss: Subscription,
    _activation: Subscription,
}

struct RemovePress {
    index: usize,
    frame: GridFrame,
    rem: Pixels,
    vertical: Point<Pixels>,
    horizontal: Point<Pixels>,
    _activation: Subscription,
}

#[derive(Clone, Copy, PartialEq)]
struct FieldReveal {
    control: FieldControl,
    viewport: Size<Pixels>,
    rem: Pixels,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum FieldControl {
    Cell(usize, FieldColumn),
    Type(usize),
    Remove(usize),
    Add,
}

impl PianoRollEditor {
    pub(in crate::workbench::piano_roll) fn invalidate_fields(&mut self) -> bool {
        self.field_generation += 1;
        self.properties.as_mut().is_some_and(|draft| {
            let menu = draft.fields.menu.take().is_some();
            let press = draft.fields.remove_press.take().is_some();
            menu || press
        })
    }

    fn press_field_remove(
        &mut self,
        index: usize,
        generation: (u64, u64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if generation != (self.field_generation, self.property_generation)
            || !window.is_window_active()
            || self.field_binding(cx).is_none()
        {
            return;
        }
        let Some(frame) = self.frame(window, cx) else {
            return;
        };
        let Some(draft) = &mut self.properties else {
            return;
        };
        draft.fields.remove_press = Some(RemovePress {
            index,
            frame,
            rem: window.rem_size(),
            vertical: self.property_scroll.offset(),
            horizontal: draft.fields.horizontal.offset(),
            _activation: cx.observe_window_activation(window, |editor, window, _| {
                if !window.is_window_active() {
                    editor.cancel_field_press(None);
                }
            }),
        });
    }

    pub(super) fn cancel_field_press(&mut self, index: Option<usize>) -> bool {
        self.properties.as_mut().is_some_and(|draft| {
            if draft
                .fields
                .remove_press
                .as_ref()
                .is_some_and(|press| index.is_none_or(|index| press.index == index))
            {
                draft.fields.remove_press.take();
                true
            } else {
                false
            }
        })
    }

    fn release_field_remove(
        &mut self,
        index: usize,
        generation: (u64, u64),
        event: &ClickEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if let ClickEvent::Mouse(event) = event {
            let Some(draft) = &mut self.properties else {
                return;
            };
            let Some(press) = draft.fields.remove_press.take() else {
                return;
            };
            if event.down.button != MouseButton::Left
                || event.up.button != MouseButton::Left
                || press.index != index
                || press.rem != window.rem_size()
                || press.vertical != self.property_scroll.offset()
                || press.horizontal != draft.fields.horizontal.offset()
                || self.frame(window, cx).as_ref() != Some(&press.frame)
            {
                return;
            }
        }
        self.emit_field_request(FieldAction::Remove(index), generation, window, cx);
    }

    pub(super) fn field_form_scrolled(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self
            .properties
            .as_ref()
            .and_then(|draft| draft.fields.menu.as_ref())
        {
            if menu.view.focus_handle(cx).contains_focused(window, cx) {
                window.blur(cx);
            }
            self.invalidate_fields();
            cx.notify();
        }
    }

    fn field_binding(&self, cx: &App) -> Option<&Rc<PianoRollBinding>> {
        let draft = self.properties.as_ref()?;
        (self.tab == RollTab::Properties
            && self.dock.geometry(cx).is_some()
            && self.properties_editable(&draft.binding, cx))
        .then_some(&draft.binding)
    }

    fn emit_field_request(
        &self,
        action: FieldAction,
        generation: (u64, u64),
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if generation != (self.field_generation, self.property_generation)
            || !window.is_window_active()
        {
            return;
        }
        let Some(binding) = self.field_binding(cx) else {
            return;
        };
        cx.emit(PianoFieldRequest {
            action,
            binding: binding.clone(),
            generation: generation.0,
            property_generation: generation.1,
            prompt_epoch: self.prompt_epoch,
        });
    }

    pub(crate) fn field_request_is_current(&self, request: &PianoFieldRequest, cx: &App) -> bool {
        request.generation == self.field_generation
            && request.property_generation == self.property_generation
            && request.prompt_epoch == self.prompt_epoch
            && self
                .field_binding(cx)
                .is_some_and(|binding| Rc::ptr_eq(binding, &request.binding))
    }

    fn field_binding_after_settlement(
        &self,
        request: &PianoFieldRequest,
        cx: &App,
    ) -> Option<&Rc<PianoRollBinding>> {
        let binding = self.field_binding(cx)?;
        (same_target(binding, &request.binding)
            && self.prompt_epoch == request.prompt_epoch
            && !self.has_property_draft(cx)
            // Settlement can edit one definition's text, but cannot move rows.
            && binding.roll.field_definitions.len() == request.binding.roll.field_definitions.len())
        .then_some(binding)
    }

    pub(crate) fn field_patch_after_settlement(
        &self,
        request: &PianoFieldRequest,
        cx: &App,
    ) -> Option<PianoRollPatch> {
        let binding = self.field_binding_after_settlement(request, cx)?;
        let fields = &binding.roll.field_definitions;
        let op = match &request.action {
            FieldAction::Add => {
                let field_name = (fields.len() + 1..)
                    .map(|i| format!("field{i}"))
                    .find(|name| fields.iter().all(|field| field.field_name != *name))?;
                PianoRollEdit::AddField {
                    definition: PianoFieldDefinition {
                        field_name,
                        field_type: PianoFieldType::Continuous,
                        min_value: 0.,
                        max_value: 1.,
                        default_value: 1.,
                    },
                }
            }
            &FieldAction::Remove(index) => {
                fields.get(index)?;
                PianoRollEdit::RemoveField { index }
            }
            FieldAction::SetType(index, kind) => {
                let index = *index;
                let current = fields.get(index)?;
                if current.field_type == *kind {
                    return None;
                }
                let mut definition = current.clone();
                definition.field_type = *kind;
                PianoRollEdit::UpdateField { index, definition }
            }
            FieldAction::OpenType(_) | FieldAction::Step { .. } => return None,
        };
        Some(binding.patch(op))
    }

    pub(crate) fn open_field_type_after_settlement(
        &mut self,
        request: &PianoFieldRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let FieldAction::OpenType(index) = request.action else {
            return;
        };
        let Some(binding) = self.field_binding_after_settlement(request, cx) else {
            return;
        };
        let Some(field) = binding.roll.field_definitions.get(index) else {
            return;
        };
        let selected = field.field_type;
        let Some(trigger_focus) = self
            .properties
            .as_ref()
            .and_then(|draft| draft.fields.rows.get(index))
            .map(|row| row.type_focus.clone())
        else {
            return;
        };
        let generation = (self.field_generation, self.property_generation);
        let editor = cx.weak_entity();
        let menu = PopupMenu::build(window, cx, move |menu, _, _| {
            [
                (
                    PianoFieldType::Continuous,
                    "Continuous",
                    "piano-roll-field-kind-continuous",
                ),
                (
                    PianoFieldType::Discrete,
                    "Discrete",
                    "piano-roll-field-kind-discrete",
                ),
            ]
            .into_iter()
            .fold(
                menu.action_context(trigger_focus),
                |menu, (kind, label, selector)| {
                    let checked = kind == selected;
                    let editor = editor.clone();
                    menu.item(
                        PopupMenuItem::element(move |_, _| {
                            div().debug_selector(move || selector.into()).child(label)
                        })
                        .accessibility_label(label)
                        .checked(checked)
                        .on_click(move |_, window, cx| {
                            let _ = editor.update(cx, |editor, cx| {
                                editor.emit_field_request(
                                    FieldAction::SetType(index, kind),
                                    generation,
                                    window,
                                    cx,
                                );
                            });
                        }),
                    )
                },
            )
        });
        let dismiss = cx.subscribe_in(
            &menu,
            window,
            move |editor, menu, _: &DismissEvent, window, cx| {
                if editor
                    .properties
                    .as_ref()
                    .and_then(|draft| draft.fields.menu.as_ref())
                    .is_some_and(|active| active.view == *menu)
                {
                    editor.close_field_menu(index, window, cx);
                }
            },
        );
        let activation = cx.observe_window_activation(window, |editor, window, cx| {
            if !window.is_window_active() && editor.invalidate_fields() {
                cx.notify();
            }
        });
        // A controlled popover can already have focused its fallback before
        // this view publishes the real menu. Send keys to the menu itself.
        window.focus(&menu.focus_handle(cx), cx);
        let draft = self.properties.as_mut().unwrap();
        draft.fields.menu = Some(FieldMenu {
            index,
            view: menu,
            _dismiss: dismiss,
            _activation: activation,
        });
        cx.notify();
    }

    fn close_field_menu(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(draft) = &mut self.properties
            && let Some(menu) = draft
                .fields
                .menu
                .as_ref()
                .filter(|menu| menu.index == index)
        {
            let restore = menu.view.focus_handle(cx).contains_focused(window, cx);
            draft.fields.menu = None;
            if restore && let Some(row) = draft.fields.rows.get(index) {
                window.focus(&row.type_focus, cx);
            }
            cx.notify();
        }
    }
}
