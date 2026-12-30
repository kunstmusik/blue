//! Compact numeric controls. The grid and step count reflect committed dimensions.
use super::*;
use crate::style::{BlueTypography, TextRole};
use blue_data::project::PatternGridProjection;
use gpui_kit::component::{
    Sizable, Size as InputSize,
    input::{Input, InputEvent, InputState, Rope},
};

#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(super) enum Dimension {
    Beats,
    Subdivisions,
}

impl Dimension {
    pub(super) const ALL: [Self; 2] = [Self::Beats, Self::Subdivisions];

    fn value(self, grid: &PatternGridProjection) -> usize {
        match self {
            Self::Beats => grid.beats,
            Self::Subdivisions => grid.subdivisions,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Beats => "Beats",
            Self::Subdivisions => "Sub",
        }
    }

    fn accessibility_label(self) -> &'static str {
        match self {
            Self::Beats => "Beats",
            Self::Subdivisions => "Subdivisions per beat",
        }
    }

    fn selector(self) -> &'static str {
        match self {
            Self::Beats => "pattern-beats",
            Self::Subdivisions => "pattern-subdivisions",
        }
    }

    pub(super) fn edit(self, value: usize) -> PatternGridEdit {
        match self {
            Self::Beats => PatternGridEdit::SetBeats { beats: value },
            Self::Subdivisions => PatternGridEdit::SetSubdivisions {
                subdivisions: value,
            },
        }
    }
}

pub(super) struct DimensionInput {
    pub(super) state: Entity<InputState>,
    pub(super) canonical: usize,
    pub(super) clean: Rope,
    _event: Subscription,
}

impl DimensionInput {
    fn new(
        dimension: Dimension,
        canonical: usize,
        window: &mut Window,
        cx: &mut Context<PatternEditor>,
    ) -> Self {
        let text = canonical.to_string();
        let clean = Rope::from(text.as_str());
        let state = cx.new(|cx| InputState::new(window, cx).default_value(text));
        let event = crate::workbench::listeners::listen(
            cx,
            &state,
            window,
            move |editor, state, event, window, cx| {
                let Some(field) = editor
                    .dimension_input(dimension)
                    .filter(|f| &f.state == state)
                else {
                    return;
                };
                match event {
                    InputEvent::Change | InputEvent::Focus => {
                        if matches!(event, InputEvent::Focus) {
                            editor.reveal_input(state, window, cx);
                        }
                        editor.text_changed(false, cx);
                        cx.notify();
                    }
                    InputEvent::Blur | InputEvent::PressEnter { .. }
                        if !state.read(cx).is_composing() =>
                    {
                        let blur = matches!(event, InputEvent::Blur);
                        if blur && state.focus_handle(cx).is_focused(window) {
                            return;
                        }
                        if state.read(cx).text() != &field.clean {
                            editor.request_text_commit(cx);
                        }
                        if blur {
                            cx.notify();
                        }
                    }
                    _ => {}
                }
            },
        );
        Self {
            state,
            canonical,
            clean,
            _event: event,
        }
    }

    fn replace(&self, value: String, window: &mut Window, cx: &mut App) {
        self.state.update(cx, |input, cx| {
            let selection = input.selections();
            let offset = input.scroll_offset();
            input.set_value(value, window, cx);
            input.set_selections(selection, cx);
            input.set_scroll_offset(offset, cx);
        });
    }

    fn rebind(&mut self, canonical: usize, window: &mut Window, cx: &mut App) {
        let input = self.state.read(cx);
        if canonical != self.canonical || input.text() != &self.clean || input.is_composing() {
            let text = canonical.to_string();
            self.clean = Rope::from(text.as_str());
            self.canonical = canonical;
            self.replace(text, window, cx);
        }
    }
}

pub(super) fn dimension_number(text: &Rope) -> Option<usize> {
    let value = text.to_string().trim().parse().ok()?;
    (1..=64).contains(&value).then_some(value)
}

impl PatternEditor {
    pub(super) fn dimension_input(&self, dimension: Dimension) -> Option<&DimensionInput> {
        self.dimensions
            .as_ref()
            .map(|fields| &fields[dimension as usize])
    }

    pub(super) fn sync_dimensions(
        &mut self,
        retain: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !retain {
            if self.focused_dimension(window, cx).is_some() {
                self.focus_grid(window, cx);
            }
            self.dimensions = None;
        }
        let Some(binding) = &self.binding else { return };
        if let Some(fields) = &mut self.dimensions {
            for (dimension, field) in Dimension::ALL.into_iter().zip(fields) {
                field.rebind(dimension.value(&binding.grid), window, cx);
            }
        } else {
            self.dimensions = Some(Dimension::ALL.map(|dimension| {
                DimensionInput::new(dimension, dimension.value(&binding.grid), window, cx)
            }));
        }
    }

    pub(super) fn restore_dirty_dimensions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(fields) = &mut self.dimensions else {
            return;
        };
        for field in fields {
            field.rebind(field.canonical, window, cx);
        }
    }

    pub(super) fn focused_dimension(&self, window: &Window, cx: &App) -> Option<Dimension> {
        Dimension::ALL.into_iter().find(|&dimension| {
            self.dimension_input(dimension)
                .is_some_and(|field| field.state.focus_handle(cx).is_focused(window))
        })
    }

    pub(super) fn cancel_focused_dimension(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(dimension) = self.focused_dimension(window, cx) else {
            return false;
        };
        let field = self.dimension_input(dimension).unwrap();
        if field.state.read(cx).is_composing() {
            return false;
        }
        if field.state.read(cx).text() != &field.clean {
            field.replace(field.canonical.to_string(), window, cx);
        }
        self.focus_grid(window, cx);
        true
    }

    pub(super) fn step_dimension(
        &mut self,
        binding: &PatternBinding,
        dimension: Dimension,
        delta: isize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.valid_binding(binding, cx) || self.text_readonly(cx) {
            return;
        }
        let Some(field) = self.dimension_input(dimension) else {
            return;
        };
        let input = field.state.read(cx);
        if input.is_composing() {
            return;
        }
        let current = dimension_number(input.text()).unwrap_or(field.canonical);
        let Some(value) = current
            .checked_add_signed(delta)
            .filter(|v| (1..=64).contains(v))
        else {
            return;
        };
        if self.has_other_draft(dimension, cx) {
            self.request_grid_edit(binding, dimension.edit(value), cx);
        } else {
            field.replace(value.to_string(), window, cx);
            self.text_changed(false, cx);
            self.request_text_commit(cx);
        }
    }

    pub(super) fn dimension_controls(
        &self,
        binding: &Rc<PatternBinding>,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let grid = &binding.grid;
        let target = binding.grid.id.clone();
        let revision = binding.revision;
        use crate::workbench::score_preview;
        div()
            .flex()
            .items_center()
            .gap(unit(12.))
            .flex_none()
            .px(unit(12.))
            .h(unit(30.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .children(Dimension::ALL.into_iter().filter_map(|dimension| {
                let field = self.dimension_input(dimension)?;
                let id = dimension.selector();
                let readonly = self.text_readonly(cx);
                let focused = field.state.focus_handle(cx).is_focused(window);
                let input = div()
                    .debug_selector(move || id.into())
                    .relative()
                    .group(id)
                    .w(unit(48.))
                    .h(unit(22.))
                    .rounded(unit(4.))
                    .border_1()
                    .border_color(rgb(if focused {
                        palette::FOCUS
                    } else {
                        palette::SURFACE_EDGE
                    }))
                    .bg(rgb(palette::BACKGROUND))
                    .child(
                        Input::new(&field.state)
                            .h_full()
                            .with_size(InputSize::XSmall)
                            .appearance(false)
                            .px(unit(6.))
                            .py_0()
                            .blue_text(TextRole::Body)
                            .aria_label(dimension.accessibility_label())
                            .readonly(readonly),
                    )
                    .when(!readonly, |el| {
                        el.child(self.dimension_stepper(dimension, field, binding, focused, cx))
                    });
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap(unit(6.))
                        .child(dimension.label())
                        .child(input),
                )
            }))
            .child(
                div()
                    .debug_selector(|| "pattern-step-count".into())
                    .child(crate::style::count(
                        grid.beats.saturating_mul(grid.subdivisions),
                        "step",
                    )),
            )
            .child(
                score_preview::button("pattern-score-test", &target, revision)
                    .when(!binding.placed(), |b| {
                        b.disabled(true)
                            .tooltip("Test requires a placed PatternObject")
                    })
                    .ml_auto()
                    .on_click(cx.listener(move |_, _, window, cx| {
                        score_preview::Request::emit(
                            score_preview::EditorKind::Pattern,
                            &target,
                            revision,
                            window,
                            cx,
                        );
                    })),
            )
    }

    fn dimension_stepper(
        &self,
        dimension: Dimension,
        field: &DimensionInput,
        binding: &Rc<PatternBinding>,
        focused: bool,
        cx: &Context<Self>,
    ) -> Div {
        let group = dimension.selector();
        let value = dimension_number(field.state.read(cx).text()).unwrap_or(field.canonical);
        div()
            .absolute()
            .top(unit(2.))
            .right(unit(4.))
            .w(unit(15.))
            .h(unit(16.))
            .flex()
            .flex_col()
            .rounded(unit(2.))
            .border_1()
            .border_color(rgb(palette::CONTROL_EDGE))
            .bg(rgb(palette::SIDEBAR))
            .overflow_hidden()
            .when(!focused, |el| {
                el.invisible().group_hover(group, |style| style.visible())
            })
            .children(
                [
                    (1, "increment", "Increase", IconName::ChevronUp),
                    (-1, "decrement", "Decrease", IconName::ChevronDown),
                ]
                .into_iter()
                .map(|(delta, suffix, label, icon)| {
                    let selector = format!("{group}-{suffix}");
                    let binding = binding.clone();
                    let enabled = value
                        .checked_add_signed(delta)
                        .is_some_and(|v| (1..=64).contains(&v));
                    div()
                        .debug_selector(move || selector.clone())
                        .flex_1()
                        .min_h_0()
                        .child(
                            Button::new(SharedString::from(format!(
                                "{group}-{suffix}-{}-{}-{value}",
                                binding.grid.id, binding.revision
                            )))
                            .ghost()
                            .compact()
                            .rounded_none()
                            .size_full()
                            .min_w_0()
                            .p_0()
                            .tab_stop(false)
                            .disabled(!enabled)
                            .accessibility_label(format!(
                                "{label} {}",
                                dimension.accessibility_label()
                            ))
                            .child(
                                Icon::new(icon)
                                    .size(unit(8.))
                                    .text_color(rgb(palette::MUTED)),
                            )
                            .on_click(cx.listener(
                                move |s, _, window, cx| {
                                    s.step_dimension(&binding, dimension, delta, window, cx);
                                },
                            )),
                        )
                }),
            )
    }
}
