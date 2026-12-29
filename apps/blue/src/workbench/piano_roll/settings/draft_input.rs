use super::*;
use gpui_kit::{
    base::input::{InputBaseState, InputModeKind},
    component::input::{TabSize, TextareaState},
};

/// Show one row without the single-line widget's destructive paste filtering.
/// Match the Electron editor's eight-space tab stops. Navigation is handled
/// by the roll's key interceptor, independently of indentation.
pub(in crate::workbench::piano_roll) fn text_buffer(
    text: String,
    window: &mut Window,
    cx: &mut Context<PianoRollEditor>,
) -> Entity<TextareaState> {
    cx.new(|cx| {
        let mut input = TextareaState::new(window, cx)
            .rows(1)
            .tab_size(TabSize {
                tab_size: 8,
                ..Default::default()
            })
            .soft_wrap(false)
            .submit_on_enter(true)
            .default_value(text);
        input.set_scrollbar_renderer(Some(Rc::new(|_, _, _| div().into_any_element())));
        input
    })
}

pub(super) enum DraftState {
    Text(Entity<TextareaState>),
    Number(Entity<InputState>),
}

pub(super) struct DraftInput {
    pub(super) state: DraftState,
    clean: Rope,
    _events: Subscription,
}

impl DraftInput {
    pub(super) fn new(
        field: PropertyInput,
        value: String,
        window: &mut Window,
        cx: &mut Context<PianoRollEditor>,
    ) -> Self {
        let clean = Rope::from(value.as_str());
        let (state, events) = match field {
            PropertyInput::Core(Field::Instrument | Field::Template)
            | PropertyInput::Additional(_, FieldColumn::Name) => {
                let input = text_buffer(value, window, cx);
                let events = subscribe(field, &input, window, cx);
                (DraftState::Text(input), events)
            }
            _ => {
                let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
                let events = subscribe(field, &input, window, cx);
                (DraftState::Number(input), events)
            }
        };
        Self {
            state,
            clean,
            _events: events,
        }
    }

    pub(super) fn id(&self) -> EntityId {
        match &self.state {
            DraftState::Text(input) => input.entity_id(),
            DraftState::Number(input) => input.entity_id(),
        }
    }

    pub(super) fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.state {
            DraftState::Text(input) => input.focus_handle(cx),
            DraftState::Number(input) => input.focus_handle(cx),
        }
    }

    pub(super) fn text<'a>(&self, cx: &'a App) -> &'a Rope {
        match &self.state {
            DraftState::Text(input) => input.read(cx).text(),
            DraftState::Number(input) => input.read(cx).text(),
        }
    }

    pub(super) fn is_composing(&self, cx: &App) -> bool {
        match &self.state {
            DraftState::Text(input) => input.read(cx).is_composing(),
            DraftState::Number(input) => input.read(cx).is_composing(),
        }
    }

    pub(super) fn changed_text(&self, cx: &App) -> Option<String> {
        let text = self.text(cx);
        (text != &self.clean).then(|| text.to_string())
    }

    pub(super) fn pending(&self, cx: &App) -> bool {
        self.text(cx) != &self.clean || self.is_composing(cx)
    }

    pub(super) fn textarea_has_focus(&self, window: &Window, cx: &App) -> bool {
        matches!(&self.state, DraftState::Text(_)) && self.focus_handle(cx).is_focused(window)
    }

    pub(super) fn select_all(&self, cx: &mut App) {
        fn select<M: InputModeKind>(input: &Entity<InputBaseState<M>>, cx: &mut App) {
            input.update(cx, |input, cx| {
                input.set_selected_range(0..input.text().len(), cx)
            });
        }
        match &self.state {
            DraftState::Text(input) => select(input, cx),
            DraftState::Number(input) => select(input, cx),
        }
    }

    pub(super) fn reset(&mut self, value: String, window: &mut Window, cx: &mut App) {
        let clean = Rope::from(value.as_str());
        if self.text(cx) != &clean || self.is_composing(cx) {
            match &self.state {
                DraftState::Text(input) => reset_input(input, value, window, cx),
                DraftState::Number(input) => reset_input(input, value, window, cx),
            }
        }
        self.clean = clean;
    }
}

fn subscribe<M: InputModeKind>(
    field: PropertyInput,
    input: &Entity<InputBaseState<M>>,
    window: &Window,
    cx: &mut Context<PianoRollEditor>,
) -> Subscription {
    crate::workbench::listeners::listen(
        cx,
        input,
        window,
        move |editor, input, event, window, cx| {
            editor.property_input_event(field, input.entity_id(), event, window, cx);
        },
    )
}

fn reset_input<M: InputModeKind>(
    input: &Entity<InputBaseState<M>>,
    value: String,
    window: &mut Window,
    cx: &mut App,
) {
    input.update(cx, |input, cx| {
        let selection = input.selections();
        let offset = input.scroll_offset();
        input.set_value(value, window, cx);
        input.set_selections(selection, cx);
        input.set_scroll_offset(offset, cx);
    });
}
