//! Local form buffers anchored to one revision of the inspected roll.
mod draft_input;
pub(super) use draft_input::text_buffer;
mod fields;
mod form;
mod scales;
pub(crate) use fields::PianoFieldRequest;
pub(super) use scales::ScalePress;
pub(crate) use scales::{PianoScaleCompletion, PianoScaleRequest};

use super::*;
use draft_input::{DraftInput, DraftState};
use fields::{FieldColumn, FieldTable};
use gpui_kit::component::input::{InputEvent, InputState, Rope};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum RollTab {
    Notes,
    Properties,
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Field {
    Instrument,
    Template,
    Frequency,
    Transposition,
}

const FIELDS: [Field; 4] = [
    Field::Instrument,
    Field::Template,
    Field::Frequency,
    Field::Transposition,
];

const SCALE_ROW: usize = 2;
const PITCH_ROW: usize = 4;

impl Field {
    fn row(self) -> usize {
        match self {
            Self::Instrument => 0,
            Self::Template => 1,
            Self::Frequency => 3,
            Self::Transposition => 5,
        }
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum PropertyInput {
    Core(Field),
    Additional(usize, FieldColumn),
}

struct PropertyError {
    field: PropertyInput,
    message: &'static str,
}

#[derive(Clone, Copy, PartialEq)]
struct FormViewport {
    size: Size<Pixels>,
    rem: Pixels,
    focused_row: Option<usize>,
}

pub(super) struct SettingsDraft {
    binding: Rc<PianoRollBinding>,
    inputs: [DraftInput; 4],
    pitch_method: i64,
    radio_focus: [FocusHandle; 3],
    scale_focus: FocusHandle,
    form_viewport: Rc<Cell<Option<FormViewport>>>,
    fields: FieldTable,
    last_changed: Option<PropertyInput>,
    error: Option<String>,
    _radio_events: [Subscription; 3],
    _scale_focus_event: Subscription,
}

#[derive(PartialEq)]
struct Values {
    text: [Rope; 4],
    field_text: Vec<[Rope; 4]>,
    pitch_method: i64,
}

pub(crate) struct PianoPropertiesRequest {
    binding: Rc<PianoRollBinding>,
    generation: u64,
    values: Values,
    show_notes: bool,
    pitch_after_settlement: Option<i64>,
}

impl PianoPropertiesRequest {
    pub(crate) fn show_notes(&self) -> bool {
        self.show_notes
    }

    pub(crate) fn pitch_after_settlement(&self) -> Option<i64> {
        self.pitch_after_settlement
    }
}

impl EventEmitter<PianoPropertiesRequest> for PianoRollEditor {}

impl SettingsDraft {
    fn value(roll: &PianoRollProjection, field: Field) -> String {
        match field {
            Field::Instrument => roll.instrument_id.clone(),
            Field::Template => roll.template.clone(),
            Field::Frequency => roll.base_frequency.to_string(),
            Field::Transposition => roll.transposition.to_string(),
        }
    }

    fn new(
        binding: Rc<PianoRollBinding>,
        window: &mut Window,
        cx: &mut Context<PianoRollEditor>,
    ) -> Self {
        let inputs = FIELDS.map(|field| {
            DraftInput::new(
                PropertyInput::Core(field),
                Self::value(&binding.roll, field),
                window,
                cx,
            )
        });
        let radio_focus = std::array::from_fn(|_| cx.focus_handle());
        let radio_events = radio_focus.each_ref().map(|focus| {
            cx.on_focus(focus, window, |editor, window, cx| {
                if editor.tab == RollTab::Properties
                    && editor
                        .properties
                        .as_ref()
                        .is_some_and(|draft| draft.radio_is_focused(window))
                {
                    editor.property_scroll.scroll_to_item(PITCH_ROW);
                    cx.notify();
                }
            })
        });
        let scale_focus = cx.focus_handle().tab_index(0).tab_stop(true);
        let scale_focus_event = cx.on_focus(&scale_focus, window, |editor, window, cx| {
            if editor.tab == RollTab::Properties
                && editor
                    .properties
                    .as_ref()
                    .is_some_and(|draft| draft.scale_focus.is_focused(window))
            {
                editor.property_scroll.scroll_to_item(SCALE_ROW);
                cx.notify();
            }
        });
        let pitch_method = binding.roll.pch_generation_method;
        let fields = FieldTable::new(&binding.roll.field_definitions, window, cx);
        Self {
            binding,
            inputs,
            pitch_method,
            radio_focus,
            scale_focus,
            form_viewport: Rc::new(Cell::new(None)),
            fields,
            last_changed: None,
            error: None,
            _radio_events: radio_events,
            _scale_focus_event: scale_focus_event,
        }
    }

    fn reset(
        &mut self,
        binding: Rc<PianoRollBinding>,
        window: &mut Window,
        cx: &mut Context<PianoRollEditor>,
    ) {
        for (input, field) in self.inputs.iter_mut().zip(FIELDS) {
            input.reset(Self::value(&binding.roll, field), window, cx);
        }
        self.pitch_method = binding.roll.pch_generation_method;
        self.fields.reset(
            &self.binding.roll.field_definitions,
            &binding.roll.field_definitions,
            window,
            cx,
        );
        self.binding = binding;
        self.last_changed = None;
        self.error = None;
    }

    fn pending(&self, cx: &App) -> bool {
        self.core_edit_pending(cx) || self.fields.first_pending(cx).is_some()
    }

    fn values(&self, cx: &App) -> Values {
        Values {
            text: self.inputs.each_ref().map(|input| input.text(cx).clone()),
            field_text: self.fields.values(cx),
            pitch_method: self.pitch_method,
        }
    }

    fn input(&self, field: PropertyInput) -> Option<&DraftInput> {
        match field {
            PropertyInput::Core(field) => Some(&self.inputs[field as usize]),
            PropertyInput::Additional(index, column) => self.fields.input(index, column),
        }
    }

    fn field_pending(&self, field: PropertyInput, cx: &App) -> bool {
        self.input(field).is_some_and(|input| input.pending(cx))
    }

    fn core_edit_pending(&self, cx: &App) -> bool {
        self.pitch_method != self.binding.roll.pch_generation_method
            || FIELDS
                .into_iter()
                .any(|field| self.field_pending(PropertyInput::Core(field), cx))
    }

    fn radio_is_focused(&self, window: &Window) -> bool {
        self.radio_focus
            .iter()
            .any(|focus| focus.is_focused(window))
    }

    fn focused_row(&self, window: &Window, cx: &App) -> Option<usize> {
        FIELDS
            .into_iter()
            .find(|&field| {
                self.inputs[field as usize]
                    .focus_handle(cx)
                    .is_focused(window)
            })
            .map(Field::row)
            .or_else(|| self.scale_focus.is_focused(window).then_some(SCALE_ROW))
            .or_else(|| self.radio_is_focused(window).then_some(PITCH_ROW))
    }

    fn operation(&self, cx: &App) -> Result<Option<PianoRollEdit>, PropertyError> {
        if let Some((row, column)) = self.fields.first_pending(cx) {
            if self.core_edit_pending(cx) {
                return Err(PropertyError {
                    field: PropertyInput::Additional(row, column),
                    message: "Finish or cancel the current field edit before changing another property.",
                });
            }
            return self
                .fields
                .operation(row, &self.binding.roll.field_definitions[row], cx);
        }
        if let Some(field) = FIELDS
            .into_iter()
            .find(|&field| self.inputs[field as usize].is_composing(cx))
        {
            return Err(PropertyError {
                field: PropertyInput::Core(field),
                message: "Finish composing the Piano Roll text before applying the edit.",
            });
        }
        let roll = &self.binding.roll;
        let changed_text = |field: Field| self.inputs[field as usize].changed_text(cx);
        let instrument_id =
            changed_text(Field::Instrument).unwrap_or_else(|| roll.instrument_id.clone());
        let template = changed_text(Field::Template).unwrap_or_else(|| roll.template.clone());
        let base_frequency = match changed_text(Field::Frequency) {
            Some(text) => text
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|value| value.is_finite() && *value > 0.)
                .ok_or(PropertyError {
                    field: PropertyInput::Core(Field::Frequency),
                    message: "Enter a positive, finite base frequency.",
                })?,
            None => roll.base_frequency,
        };
        let transposition = match changed_text(Field::Transposition) {
            Some(text) => i64::from(text.trim().parse::<i32>().map_err(|_| PropertyError {
                field: PropertyInput::Core(Field::Transposition),
                message: "Enter a signed 32-bit integer for transposition.",
            })?),
            None => roll.transposition,
        };
        if instrument_id == roll.instrument_id
            && template == roll.template
            && base_frequency == roll.base_frequency
            && self.pitch_method == roll.pch_generation_method
            && transposition == roll.transposition
        {
            return Ok(None);
        }
        Ok(Some(PianoRollEdit::SetProperties {
            instrument_id,
            template,
            base_frequency,
            pch_generation_method: self.pitch_method,
            transposition,
        }))
    }
}

impl PianoRollEditor {
    #[cfg(test)]
    pub(crate) fn focused_property_row(&self, window: &Window, cx: &App) -> Option<usize> {
        self.properties.as_ref()?.focused_row(window, cx)
    }

    #[cfg(test)]
    pub(crate) fn focused_pitch_choice(&self, window: &Window) -> Option<usize> {
        self.properties
            .as_ref()?
            .radio_focus
            .iter()
            .position(|focus| focus.is_focused(window))
    }

    pub(crate) fn has_property_error(&self) -> bool {
        self.template_error()
            || self
                .properties
                .as_ref()
                .is_some_and(|draft| draft.error.is_some())
    }

    pub(crate) fn has_property_draft(&self, cx: &App) -> bool {
        self.template_pending(cx)
            || self
                .properties
                .as_ref()
                .is_some_and(|draft| draft.pending(cx))
    }

    pub(crate) fn prepare_properties(&self, cx: &App) -> Result<Option<PianoRollChange>, String> {
        if self.template_pending(cx) {
            return self.prepare_template(cx);
        }
        let Some(draft) = self.properties.as_ref().filter(|draft| draft.pending(cx)) else {
            return Ok(None);
        };
        if !self.properties_editable(&draft.binding, cx) {
            return Err("The Piano Roll changed or is unavailable for editing.".into());
        }
        Ok(draft
            .operation(cx)
            .map_err(|error| error.message.to_owned())?
            .map(|op| draft.binding.patch(op)))
    }

    pub(crate) fn finish_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_template(window, cx);
        if let Some((draft, binding)) = self.properties.as_mut().zip(self.binding.clone()) {
            draft.reset(binding, window, cx);
            self.property_generation += 1;
            cx.notify();
        }
    }

    pub(crate) fn show_property_error(
        &mut self,
        error: String,
        focus: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.template_pending(cx) {
            self.show_template_error(error, focus, window, cx);
            return;
        }
        if let Some(draft) = self.properties.as_mut() {
            let field = draft
                .operation(cx)
                .err()
                .map(|error| error.field)
                .or_else(|| {
                    draft
                        .last_changed
                        .filter(|&field| draft.field_pending(field, cx))
                })
                .or_else(|| {
                    FIELDS
                        .into_iter()
                        .map(PropertyInput::Core)
                        .find(|&field| draft.field_pending(field, cx))
                })
                .or_else(|| {
                    draft
                        .fields
                        .first_pending(cx)
                        .map(|(row, column)| PropertyInput::Additional(row, column))
                });
            draft.error = Some(error);
            if self.tab == RollTab::Properties && focus {
                if let Some(field) = field
                    && let Some(input) = draft.input(field)
                {
                    window.focus(&input.focus_handle(cx), cx);
                    match field {
                        PropertyInput::Core(field) => {
                            self.property_scroll.scroll_to_item(field.row())
                        }
                        PropertyInput::Additional(..) => draft.fields.request_reveal(),
                    }
                } else {
                    let index = usize::try_from(draft.pitch_method)
                        .ok()
                        .filter(|&index| index < draft.radio_focus.len())
                        .unwrap_or(0);
                    window.focus(&draft.radio_focus[index], cx);
                    self.property_scroll.scroll_to_item(PITCH_ROW);
                }
            }
            cx.notify();
        }
    }

    pub(crate) fn property_request_is_current(
        &self,
        request: &PianoPropertiesRequest,
        cx: &App,
    ) -> bool {
        self.tab == RollTab::Properties
            && request.generation == self.property_generation
            && self.current_binding(&request.binding, cx)
            && self.project.read(cx).can_read_piano_notes()
            && self.project.read(cx).prompt_epoch() == self.prompt_epoch
            && self.properties.as_ref().is_some_and(|draft| {
                Rc::ptr_eq(&draft.binding, &request.binding) && request.values == draft.values(cx)
            })
    }

    pub(super) fn sync_properties(
        &mut self,
        same_placement: bool,
        prompt_changed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !same_placement || prompt_changed {
            self.property_generation += 1;
        }
        if !same_placement {
            self.template = None;
            self.properties = None;
            self.property_scroll = ScrollHandle::new();
        }
        let Some(binding) = self.binding.clone() else {
            self.tab = RollTab::Notes;
            return;
        };
        if let Some(draft) = self.properties.as_mut() {
            if !Rc::ptr_eq(&draft.binding, &binding) && !draft.pending(cx) {
                draft.reset(binding, window, cx);
                self.property_generation += 1;
            }
        } else if self.tab == RollTab::Properties {
            self.properties = Some(SettingsDraft::new(binding, window, cx));
        }
    }

    pub(super) fn properties_editable(&self, binding: &Rc<PianoRollBinding>, cx: &App) -> bool {
        !self.inspector_pending
            && self.current_binding(binding, cx)
            && self.project.read(cx).can_set_range(cx)
            && self.project.read(cx).prompt_epoch() == self.prompt_epoch
    }

    fn property_input_event(
        &mut self,
        field: PropertyInput,
        input_id: EntityId,
        event: &InputEvent,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.tab != RollTab::Properties {
            return;
        }
        let Some(draft) = &mut self.properties else {
            return;
        };
        let Some(input) = draft.input(field).filter(|input| input.id() == input_id) else {
            return;
        };
        match event {
            InputEvent::Focus if input.focus_handle(cx).is_focused(window) => {
                if window.last_input_was_keyboard() && !input.is_composing(cx) {
                    input.select_all(cx);
                }
                match field {
                    PropertyInput::Core(field) => self.property_scroll.scroll_to_item(field.row()),
                    PropertyInput::Additional(..) => draft.fields.request_reveal(),
                }
                cx.notify();
            }
            InputEvent::Change => {
                let changed = draft.field_pending(field, cx);
                if changed {
                    draft.last_changed = Some(field);
                }
                draft.error = None;
                if changed {
                    self.invalidate_scale();
                    self.invalidate_fields();
                }
                cx.notify();
            }
            InputEvent::Blur | InputEvent::PressEnter { .. }
                if !input.is_composing(cx)
                    // Textarea inserts a newline on Shift+Enter.
                    && !(matches!(&input.state, DraftState::Text(_))
                        && matches!(event, InputEvent::PressEnter { shift: true, secondary: false }))
                    && (!matches!(event, InputEvent::Blur)
                        || !input.focus_handle(cx).is_focused(window))
                    && draft.pending(cx) =>
            {
                self.request_properties(false, None, cx);
            }
            _ => {}
        }
    }

    fn request_properties(
        &self,
        show_notes: bool,
        pitch_after_settlement: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        let Some(draft) = self.properties.as_ref() else {
            return;
        };
        if !self.current_binding(&draft.binding, cx)
            || !self.project.read(cx).can_read_piano_notes()
            || self.project.read(cx).prompt_epoch() != self.prompt_epoch
        {
            return;
        }
        cx.emit(PianoPropertiesRequest {
            binding: draft.binding.clone(),
            generation: self.property_generation,
            values: draft.values(cx),
            show_notes,
            pitch_after_settlement,
        });
    }

    /// A direct switch between rolls keeps the active tab. Reconcile the new
    /// projection here too in case its observer runs after the panel reveal.
    pub(crate) fn focus_revealed_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.host != window.window_handle() {
            return;
        }
        self.sync_project(window, cx);
        self.rehost_inputs(window, cx);
        if let Some(focus) = self.visible_tab_focus(cx) {
            window.activate_window();
            window.focus(&focus, cx);
        }
    }

    fn visible_tab_focus(&self, cx: &App) -> Option<FocusHandle> {
        match self.tab {
            RollTab::Notes => Some(self.focus.clone()),
            RollTab::Properties => {
                let draft = self.properties.as_ref()?;
                self.properties_editable(&draft.binding, cx)
                    .then(|| draft.inputs[Field::Instrument as usize].focus_handle(cx))
            }
        }
    }

    pub(crate) fn show_properties(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.template_pending(cx) {
            self.request_template(true, cx);
            return;
        }
        if self.tab != RollTab::Properties {
            self.cancel(cx);
            self.tab = RollTab::Properties;
            if self.binding.is_some() {
                self.sync_properties(true, false, window, cx);
                if self.focus.is_focused(window)
                    && let Some(focus) = self.visible_tab_focus(cx)
                {
                    window.focus(&focus, cx);
                }
            }
            cx.notify();
        }
    }

    fn request_notes_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.tab == RollTab::Properties {
            if self.has_property_draft(cx) {
                self.request_properties(true, None, cx);
            } else {
                self.show_notes_after_properties(window, cx);
            }
        }
    }

    pub(crate) fn show_notes_after_properties(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tab == RollTab::Properties {
            self.tab = RollTab::Notes;
            self.property_generation += 1;
            self.invalidate_scale();
            self.invalidate_fields();
            self.scroll.measured.set(None);
            self.measured_frame.borrow_mut().take();
            window.focus(&self.focus, cx);
            cx.notify();
        }
    }

    fn choose_pitch_method(
        &mut self,
        method: i64,
        generation: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(draft) = self.properties.as_ref() else {
            return;
        };
        if self.tab != RollTab::Properties
            || !window.is_window_active()
            || self.property_generation != generation
            || !self.properties_editable(&draft.binding, cx)
        {
            return;
        }
        if draft.pending(cx) {
            self.request_properties(false, Some(method), cx);
            return;
        }
        if draft.pitch_method == method {
            let focus = &draft.radio_focus[method as usize];
            window.focus(focus, cx);
            return;
        }
        let draft = self.properties.as_mut().unwrap();
        draft.pitch_method = method;
        draft.error = None;
        cx.notify();
        self.request_properties(false, Some(method), cx);
    }

    pub(crate) fn apply_pitch_after_properties(
        &mut self,
        method: i64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.choose_pitch_method(method, self.property_generation, window, cx);
    }

    pub(super) fn watch_property_keys(cx: &mut Context<Self>) -> Subscription {
        let view = cx.weak_entity();
        cx.intercept_keystrokes(move |event, window, cx| {
            let key = &event.keystroke;
            let shift = key.modifiers.shift;
            let plain = Modifiers {
                shift,
                ..Default::default()
            };
            if key.modifiers != plain
                || !matches!(key.key.as_str(), "escape" | "enter" | "tab")
                || (key.key == "escape" && shift)
            {
                return;
            }
            let _ = view.update(cx, |editor, cx| {
                if window.window_handle() != editor.host {
                    return;
                }
                if key.key == "tab" || shift {
                    // These are one-row controls. Kit would indent on Tab or
                    // replace a marked composition with LF on Shift+Enter.
                    let draft = editor
                        .properties
                        .as_ref()
                        .filter(|_| editor.tab == RollTab::Properties);
                    let property = draft.and_then(|draft| {
                        draft
                            .inputs
                            .iter()
                            .find(|input| input.textarea_has_focus(window, cx))
                            .or_else(|| draft.fields.focused_name(window, cx))
                    });
                    let composing = if let Some(input) = editor.focused_template(window, cx) {
                        input.read(cx).is_composing()
                    } else if let Some(input) = property {
                        input.is_composing(cx)
                    } else {
                        return;
                    };
                    cx.stop_propagation();
                    if composing {
                        return;
                    }
                    if key.key == "tab" {
                        if shift {
                            window.focus_prev(cx);
                        } else {
                            window.focus_next(cx);
                        }
                    } else if draft.is_some_and(|draft| draft.pending(cx)) {
                        editor.request_properties(false, None, cx);
                    }
                    return;
                }
                if key.key == "escape" && editor.cancel_timing_press() {
                    cx.stop_propagation();
                    return;
                }
                if editor.template_key(&key.key, window, cx) {
                    cx.stop_propagation();
                    return;
                }
                if key.key == "escape"
                    && (editor.scale_press.take().is_some() || editor.cancel_field_press(None))
                {
                    cx.stop_propagation();
                    return;
                }
                let Some(draft) = editor.properties.as_ref() else {
                    return;
                };
                if editor.tab != RollTab::Properties
                    || !editor.project.read(cx).can_read_piano_notes()
                {
                    return;
                }
                let has_text_focus = draft.inputs.iter().any(|input| {
                    input.focus_handle(cx).is_focused(window) && !input.is_composing(cx)
                }) || draft.fields.text_is_focused(window, cx);
                if key.key == "escape"
                    && (has_text_focus || draft.radio_is_focused(window))
                    && draft.pending(cx)
                {
                    editor.finish_properties(window, cx);
                    cx.stop_propagation();
                } else if key.key == "enter" && has_text_focus {
                    if draft.pending(cx) {
                        editor.request_properties(false, None, cx);
                    }
                    cx.stop_propagation();
                }
            });
        })
    }
}
