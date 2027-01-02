//! The inspector buffers one field against the selected placement and revision.
//! Workbench owns selection, dock lifetime and command publication.
mod form;
use super::timeline::note_processors::Inline;
use crate::color_picker::{ColorChosen, ColorPicker, parse_hex};
use blue_data::project::{
    ObjectProperties, ObjectPropertiesPatch, ObjectPropertyEdit, ObjectTime, ObjectTimeBase,
    ProjectOperation, TimeBehavior, Transport,
};
use gpui_kit::{
    component::input::{InputEvent, InputState},
    *,
};

pub(super) const PROJECT_DRAFT_MESSAGE: &str =
    "Finish the project text edit or press Escape in the property field.";

pub(super) struct PropertiesBinding {
    pub(super) properties: ObjectProperties,
    pub(super) transport: Transport,
}

impl PropertiesBinding {
    fn same_target(&self, other: &Self) -> bool {
        self.properties.id == other.properties.id
            && self.transport.patch.document == other.transport.patch.document
    }

    fn same_revision(&self, other: &Self) -> bool {
        self.same_target(other) && self.transport.patch.revision == other.transport.patch.revision
    }

    fn operation(&self, op: ObjectPropertyEdit) -> ProjectOperation {
        ProjectOperation::ObjectProperties(ObjectPropertiesPatch {
            document: self.transport.patch.document.clone(),
            revision: self.transport.patch.revision,
            target: self.properties.id.clone(),
            op,
        })
    }

    fn repeats(&self) -> bool {
        matches!(
            self.properties.time_behavior,
            TimeBehavior::Repeat | TimeBehavior::RepeatClassic
        )
    }

    fn repeat_enabled(&self) -> bool {
        self.repeats() && self.properties.repeat_point.is_some()
    }

    fn time(&self, field: Field) -> ObjectTime {
        match field {
            Field::Start => self.properties.start,
            Field::Duration => self.properties.duration,
            Field::Repeat => self.properties.repeat_point.unwrap_or(ObjectTime {
                beats: 0.,
                time_base: ObjectTimeBase::Beats,
            }),
            Field::Name => unreachable!("name is not a time"),
        }
    }

    fn format(&self, beats: f64, base: ObjectTimeBase, duration: bool) -> String {
        self.transport
            .format_object_time(beats, base, duration)
            .unwrap_or_else(|_| beats.to_string())
    }

    fn display_time(&self, field: Field, smpte: bool) -> ObjectTime {
        let mut time = self.time(field);
        if smpte {
            time.time_base = ObjectTimeBase::Smpte;
        }
        time
    }

    fn field_text(&self, field: Field, smpte: bool) -> String {
        if field == Field::Name {
            return self.properties.name.clone();
        }
        let time = self.display_time(field, smpte);
        self.format(time.beats, time.time_base, field.is_duration())
    }

    fn text_edit(
        &self,
        field: Field,
        text: &str,
        smpte: bool,
    ) -> Result<Option<ObjectPropertyEdit>, String> {
        if field == Field::Name {
            return Ok((text != self.properties.name)
                .then(|| ObjectPropertyEdit::Rename { name: text.into() }));
        }
        if field == Field::Repeat && !self.repeat_enabled() {
            return Ok(None);
        }
        let time = self.display_time(field, smpte);
        let beats = self
            .transport
            .parse_object_time(text, time.time_base, field.is_duration())
            .map_err(|_| "Enter a valid time in the selected format.".to_string())?;
        if field == Field::Duration && beats <= 0. {
            return Err("Enter a positive duration.".into());
        }
        Ok((beats != time.beats).then(|| field.time_edit(beats, time.time_base)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
enum Field {
    Name,
    Start,
    Duration,
    Repeat,
}

impl Field {
    const ALL: [Self; 4] = [Self::Name, Self::Start, Self::Duration, Self::Repeat];

    fn is_duration(self) -> bool {
        matches!(self, Self::Duration | Self::Repeat)
    }

    fn time_edit(self, beats: f64, time_base: ObjectTimeBase) -> ObjectPropertyEdit {
        match self {
            Self::Start => ObjectPropertyEdit::SetStart { beats, time_base },
            Self::Duration => ObjectPropertyEdit::SetDuration { beats, time_base },
            Self::Repeat if beats <= 0. => ObjectPropertyEdit::DisableRepeatPoint,
            Self::Repeat => ObjectPropertyEdit::SetRepeatPoint { beats, time_base },
            Self::Name => unreachable!("name is not a time"),
        }
    }
}

struct FieldInput {
    state: Entity<InputState>,
    canonical: String,
    // SMPTE is a presentation of clock time, with no persisted XML base.
    smpte: bool,
    _events: Subscription,
}

struct FieldError {
    field: Field,
    value: SharedString,
    message: String,
}

struct ColorDraft {
    picker: Entity<ColorPicker>,
    _hex: Subscription,
    _chosen: Subscription,
}

pub(super) struct ScoreObjectProperties {
    owner: Option<WeakEntity<super::Workbench>>,
    pub(super) roll_error: bool,
    pub(super) processors: Option<Inline>,
    host: AnyWindowHandle,
    suspended: bool,
    binding: Option<PropertiesBinding>,
    inputs: Option<[FieldInput; 4]>,
    end: String,
    pending: Option<Field>,
    error: Option<FieldError>,
    color: Option<ColorDraft>,
    // Menus may remain alive after their trigger, even if the same placement
    // and revision are shown again after closing and reopening the dock.
    interaction: u64,
    _escape: Subscription,
    activation: Subscription,
}

impl EventEmitter<ProjectOperation> for ScoreObjectProperties {}

impl ScoreObjectProperties {
    pub(super) fn new(
        owner: Option<WeakEntity<super::Workbench>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let view = cx.weak_entity();
        let own_window = window.window_handle();
        let escape = cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.key == "escape" && !event.keystroke.modifiers.shift {
                let _ = view.update(cx, |this, cx| {
                    if window.window_handle() == this.host
                        && (this.color.is_some()
                            || this.pending.is_some_and(|field| {
                                this.input(field).state.focus_handle(cx).is_focused(window)
                                    && !this.input(field).state.read(cx).is_composing()
                            }))
                    {
                        this.cancel_activity(window, cx);
                        cx.stop_propagation();
                    }
                });
            }
        });
        let activation = Self::watch_activation(window, cx);
        Self {
            owner,
            host: own_window,
            suspended: false,
            binding: None,
            inputs: None,
            end: String::new(),
            pending: None,
            error: None,
            color: None,
            interaction: 0,
            roll_error: false,
            processors: None,
            _escape: escape,
            activation,
        }
    }

    fn watch_activation(window: &mut Window, cx: &mut Context<Self>) -> Subscription {
        cx.observe_window_activation(window, |this, window, cx| {
            if window.window_handle() == this.host
                && !window.is_window_active()
                && this.color.take().is_some()
            {
                this.interaction += 1;
                cx.notify();
            }
        })
    }

    pub(super) fn is_hosted_in(&self, window: &Window) -> bool {
        self.host == window.window_handle()
    }

    pub(super) fn focused_field(&self, window: &Window, cx: &App) -> Option<&PropertiesBinding> {
        if !self.is_hosted_in(window) || self.suspended || self.color.is_some() || self.has_draft()
        {
            return None;
        }
        let field = self
            .inputs
            .as_ref()?
            .iter()
            .find(|field| field.state.focus_handle(cx).is_focused(window))?;
        let input = field.state.read(cx);
        (input.is_editable() && !input.is_composing() && input.value().as_ref() == field.canonical)
            .then_some(self.binding.as_ref()?)
    }

    pub(super) fn set_host(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.host != window.window_handle() {
            self.host = window.window_handle();
            self.color = None;
            self.interaction += 1;
            self.activation = Self::watch_activation(window, cx);
            // Kit's field focus and blur listeners belong to the constructor window.
            self.inputs = self.inputs.take().map(|inputs| {
                std::array::from_fn(|index| inputs[index].rehost(Field::ALL[index], window, cx))
            });
            cx.notify();
        }
    }

    pub(super) fn set_projection(
        &mut self,
        binding: Option<PropertiesBinding>,
        project_draft_pending: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Only a genuinely concurrent property edit in another frame
        // needs suspension. A text edit alone must leave the form usable.
        let suspended = project_draft_pending
            && self.has_draft()
            && self
                .binding
                .as_ref()
                .zip(binding.as_ref())
                .is_some_and(|(old, new)| old.same_revision(new));
        if suspended != self.suspended {
            self.suspended = suspended;
            self.color = None;
            self.interaction += 1;
            cx.notify();
        }
        if self.binding.is_none() && binding.is_none()
            || self
                .binding
                .as_ref()
                .zip(binding.as_ref())
                .is_some_and(|(old, new)| old.same_revision(new))
        {
            return;
        }
        let same_target = self
            .binding
            .as_ref()
            .zip(binding.as_ref())
            .is_some_and(|(old, new)| old.same_target(new));
        self.clear_activity();
        self.inputs = binding.as_ref().map(|binding| {
            // Preserve focus when publishing on the same object. New objects
            // start with new input entities, so queued IME/blur events cannot
            // put text from the old object in the new object's field.
            let inputs = self.inputs.take().filter(|_| same_target);
            if let Some(mut inputs) = inputs {
                for (field, input) in Field::ALL.into_iter().zip(&mut inputs) {
                    if !matches!(field, Field::Name)
                        && binding.time(field).time_base != ObjectTimeBase::Time
                    {
                        input.smpte = false;
                    }
                    input.rebind(binding.field_text(field, input.smpte), window, cx);
                }
                inputs
            } else {
                Field::ALL.map(|field| {
                    FieldInput::new(field, binding.field_text(field, false), window, cx)
                })
            }
        });
        self.binding = binding;
        self.update_end();
        cx.notify();
    }

    fn update_end(&mut self) {
        self.end = self.binding.as_ref().map_or_else(String::new, |binding| {
            let start = binding.display_time(Field::Start, self.input(Field::Start).smpte);
            binding.format(
                start.beats + binding.properties.duration.beats,
                start.time_base,
                false,
            )
        });
    }

    pub(super) fn is_suspended(&self) -> bool {
        self.suspended
    }

    pub(super) fn processor_ready(&self) -> bool {
        self.processors.is_some()
            && self.pending.is_none()
            && self.color.is_none()
            && !self.suspended
            && !self.roll_error
    }

    pub(super) fn has_draft(&self) -> bool {
        self.pending.is_some() || self.processors.as_ref().is_some_and(Inline::pending)
    }

    pub(super) fn prepare_draft(&self, cx: &App) -> Result<Option<ProjectOperation>, String> {
        if self.processors.as_ref().is_some_and(Inline::pending) {
            return Err(
                "Finish editing Note Processors or press Escape in the processor field.".into(),
            );
        }
        match self.pending {
            Some(field) => self.prepare_field(field, cx),
            None => Ok(None),
        }
    }

    pub(super) fn matches_draft(&self, submitted: &ProjectOperation, cx: &App) -> bool {
        matches!(
            (submitted, self.prepare_draft(cx)),
            (
                ProjectOperation::ObjectProperties(submitted),
                Ok(Some(ProjectOperation::ObjectProperties(prepared)))
            ) if *submitted == prepared
        )
    }

    pub(super) fn show_draft_error(&mut self, message: String, cx: &mut Context<Self>) {
        self.error = self.pending.map(|field| FieldError {
            field,
            value: self.input(field).state.read(cx).value(),
            message,
        });
        cx.notify();
    }

    pub(super) fn refocus_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.color = None;
        self.interaction += 1;
        if let Some(field) = self.pending {
            self.input(field).state.focus_handle(cx).focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn cancel_activity(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(field) = self.pending {
            self.input(field).restore(window, cx);
        }
        self.clear_activity();
        self.suspended = false;
        cx.notify();
    }

    fn clear_activity(&mut self) {
        self.pending = None;
        self.error = None;
        self.color = None;
        self.interaction += 1;
    }

    fn input(&self, field: Field) -> &FieldInput {
        &self.inputs.as_ref().expect("bound inputs")[field as usize]
    }

    fn prepare_field(&self, field: Field, cx: &App) -> Result<Option<ProjectOperation>, String> {
        let Some(binding) = &self.binding else {
            return Ok(None);
        };
        let input = self.input(field);
        let state = input.state.read(cx);
        if state.is_composing() {
            return Err("Finish composing the text before committing the property.".into());
        }
        let value = state.value();
        if value.as_ref() == input.canonical {
            return Ok(None);
        }
        Ok(binding
            .text_edit(field, &value, input.smpte)?
            .map(|op| binding.operation(op)))
    }

    fn field_event(
        &mut self,
        field: Field,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if window.window_handle() != self.host
            || self.inputs.is_none()
            || &self.input(field).state != input
            || (self.suspended && self.pending != Some(field))
        {
            return;
        }
        match event {
            InputEvent::Change => {
                if let Some(previous) = self.pending.filter(|previous| *previous != field) {
                    self.input(previous).restore(window, cx);
                }
                let changed = self.pending.replace(field) != Some(field);
                // Kit also emits Change after Enter with no change in text.
                let corrected = self.error.as_ref().is_some_and(|error| {
                    error.field != field || error.value != input.read(cx).value()
                });
                if corrected {
                    self.error = None;
                }
                if corrected || changed {
                    cx.notify();
                }
            }
            InputEvent::PressEnter { .. } | InputEvent::Blur
                if !self.suspended
                    && self.pending == Some(field)
                    && !input.read(cx).is_composing()
                    && (!matches!(event, InputEvent::Blur)
                        || !input.focus_handle(cx).is_focused(window)) =>
            {
                match self.prepare_field(field, cx) {
                    Ok(Some(operation)) => {
                        // The owning project may have become blocked before
                        // the projection reaches this window. Await acceptance.
                        cx.emit(operation);
                    }
                    Ok(None) => self.cancel_activity(window, cx),
                    Err(message) => self.show_draft_error(message, cx),
                }
                cx.notify();
            }
            _ => {}
        }
    }

    fn choose(&mut self, interaction: u64, op: ObjectPropertyEdit, cx: &mut Context<Self>) {
        if !self.suspended
            && interaction == self.interaction
            && let Some(binding) = &self.binding
        {
            cx.emit(binding.operation(op));
        }
    }

    fn choose_format(
        &mut self,
        interaction: u64,
        field: Field,
        time_base: ObjectTimeBase,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.suspended || interaction != self.interaction || self.pending == Some(field) {
            return;
        }
        let Some(binding) = &self.binding else { return };
        if field == Field::Repeat && !binding.repeat_enabled() {
            return;
        }
        let time = binding.time(field);
        let smpte = time_base == ObjectTimeBase::Smpte;
        let input = &mut self.inputs.as_mut().expect("bound inputs")[field as usize];
        if input.smpte != smpte {
            input.smpte = smpte;
            input.rebind(binding.field_text(field, smpte), window, cx);
            self.update_end();
            self.color = None;
            self.interaction += 1;
            cx.notify();
        }
        // SMPTE is the TIME storage coordinate with a frame-based display.
        // Switching from beats must convert the authored base, too.
        if time_base != time.time_base && !(smpte && time.time_base == ObjectTimeBase::Time) {
            self.choose(self.interaction, field.time_edit(time.beats, time_base), cx);
        }
    }

    fn open_color(&mut self, interaction: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self.suspended || interaction != self.interaction || self.color.is_some() {
            return;
        }
        let Some(binding) = &self.binding else { return };
        let value = color_text(binding.properties.background_color);
        let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
        let picker = cx.new(|cx| ColorPicker::new(input.clone(), window, cx));
        let hex = crate::workbench::listeners::listen(
            cx,
            &input,
            window,
            move |this, input, event, _, cx| {
                if matches!(event, InputEvent::PressEnter { .. })
                    && !input.read(cx).is_composing()
                    && let Some(color) = parse_hex(input.read(cx).value().as_ref())
                {
                    this.accept_color(interaction, color, cx);
                }
            },
        );
        let chosen = crate::workbench::listeners::listen(
            cx,
            &picker,
            window,
            move |this, _, color: &ColorChosen, _, cx| {
                this.accept_color(interaction, color.0, cx);
            },
        );
        self.color = Some(ColorDraft {
            picker,
            _hex: hex,
            _chosen: chosen,
        });
        cx.notify();
    }

    fn accept_color(&mut self, interaction: u64, color: u32, cx: &mut Context<Self>) {
        if interaction != self.interaction || self.color.take().is_none() {
            return;
        }
        let opaque = i64::from(0xff000000 | color);
        self.choose(
            interaction,
            ObjectPropertyEdit::SetColor { color: opaque },
            cx,
        );
        self.interaction += 1;
        cx.notify();
    }
}

impl FieldInput {
    fn new(
        field: Field,
        canonical: String,
        window: &mut Window,
        cx: &mut Context<ScoreObjectProperties>,
    ) -> Self {
        let state = cx.new(|cx| InputState::new(window, cx).default_value(canonical.clone()));
        let events = crate::workbench::listeners::listen(
            cx,
            &state,
            window,
            move |this, input, event, window, cx| {
                this.field_event(field, input, event, window, cx);
            },
        );
        Self {
            state,
            canonical,
            smpte: false,
            _events: events,
        }
    }

    fn rehost(
        &self,
        field: Field,
        window: &mut Window,
        cx: &mut Context<ScoreObjectProperties>,
    ) -> Self {
        let input = self.state.read(cx);
        let value = input.value();
        let selections = input.selections();
        let offset = input.scroll_offset();
        let mut next = Self::new(field, self.canonical.clone(), window, cx);
        next.smpte = self.smpte;
        next.state.update(cx, |input, cx| {
            if input.value() != value {
                input.set_value(value, window, cx);
            }
            input.set_selections(selections, cx);
            input.set_scroll_offset(offset, cx);
        });
        next
    }

    fn rebind(&mut self, canonical: String, window: &mut Window, cx: &mut App) {
        if self.canonical == canonical {
            self.restore(window, cx);
        } else {
            self.canonical = canonical;
            self.state.update(cx, |input, cx| {
                input.set_value(self.canonical.clone(), window, cx);
            });
        }
    }

    fn restore(&self, window: &mut Window, cx: &mut App) {
        let input = self.state.read(cx);
        if input.value().as_ref() != self.canonical || input.is_composing() {
            self.state.update(cx, |input, cx| {
                input.set_value(self.canonical.clone(), window, cx);
            });
        }
    }
}

fn color_text(argb: i32) -> String {
    format!("#{:06x}", argb as u32 & 0xffffff)
}

#[cfg(test)]
mod tests;
