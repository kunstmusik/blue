use super::*;
use crate::style::popup;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use gpui_kit::{
    component::{
        Disableable, Icon, IconName,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        checkbox::Checkbox,
        input::Input,
        menu::DropdownMenu,
        popover::Popover,
    },
    prelude::FluentBuilder,
};

const TIME_BASES: [(ObjectTimeBase, &str, &str); 8] = [
    (ObjectTimeBase::Beats, "Csound Beats", "Csound Beats"),
    (ObjectTimeBase::Bbt, "BBT", "BBT (Bar.Beat.Ticks)"),
    (ObjectTimeBase::Bbst, "BBST", "BBST (Bar.Beat.16th.Ticks)"),
    (
        ObjectTimeBase::Bbf,
        "BBF",
        "BBF (Bar.Beat.Fraction, hundredths)",
    ),
    (ObjectTimeBase::Time, "Time", "Time (HH:MM:SS.mmm)"),
    (ObjectTimeBase::Seconds, "Seconds", "Seconds (decimal)"),
    (ObjectTimeBase::Smpte, "SMPTE", "SMPTE (HH:MM:SS:FF)"),
    (ObjectTimeBase::Frame, "Sample Frames", "Sample Frames"),
];

const BEHAVIORS: [(TimeBehavior, &str); 4] = [
    (TimeBehavior::Scale, "Scale"),
    (TimeBehavior::Repeat, "Repeat"),
    (TimeBehavior::RepeatClassic, "Repeat (Classic)"),
    (TimeBehavior::None, "None"),
];

#[derive(Clone)]
enum MenuChoice {
    Edit(ObjectPropertyEdit),
    Format(Field, ObjectTimeBase),
}

impl Field {
    fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Start => "Start Time",
            Self::Duration => "Subjective Duration",
            Self::Repeat => "Repeat Point",
        }
    }

    fn selector(self) -> &'static str {
        match self {
            Self::Name => "score-properties-name",
            Self::Start => "score-properties-start",
            Self::Duration => "score-properties-duration",
            Self::Repeat => "score-properties-repeat",
        }
    }

    fn format_selector(self) -> &'static str {
        match self {
            Self::Start => "score-properties-start-format",
            Self::Duration => "score-properties-duration-format",
            Self::Repeat => "score-properties-repeat-format",
            Self::Name => unreachable!("name has no time format"),
        }
    }
}

impl Render for ScoreObjectProperties {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = div()
            .id("score-properties")
            .debug_selector(|| "score-properties".into())
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(palette::BACKGROUND))
            .text_color(rgb(palette::FOREGROUND))
            .blue_text(TextRole::Body);
        // Flush shared editor text before a new field captures its revision.
        // Do this outside the inspector borrow: settlement refreshes this view.
        let panel = panel.when_some(
            self.owner.clone().filter(|_| !self.suspended),
            |panel, owner| {
                let host = self.host;
                let prepare = move |window: &mut Window, cx: &mut App| {
                    if window.window_handle() != host
                        || !owner
                            .update(cx, |shell, cx| shell.settle_project_text(window, cx))
                            .unwrap_or(false)
                    {
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                };
                let pointer = prepare.clone();
                panel
                    .capture_any_mouse_down(move |_, window, cx| pointer(window, cx))
                    .capture_key_down(move |event, window, cx| {
                        if event.keystroke.key != "escape" {
                            prepare(window, cx);
                        }
                    })
            },
        );
        let chain = || self.processors.as_ref().map(|inline| inline.draft.clone());
        let Some(binding) = &self.binding else {
            if let Some(chain) = chain() {
                return panel.overflow_y_scroll().child(chain);
            }
            return panel
                .items_center()
                .justify_center()
                .text_center()
                .px(unit(16.))
                .text_color(rgb(palette::MUTED))
                .child("No score object selected");
        };
        let checked = binding.repeat_enabled();
        panel
            .overflow_y_scroll()
            .py(unit(8.))
            .when(self.suspended, |panel| {
                panel.child(
                    div()
                        .debug_selector(|| "score-properties-suspended".into())
                        .px(unit(12.))
                        .py(unit(4.))
                        .text_color(rgb(palette::MUTED))
                        .child(PROJECT_DRAFT_MESSAGE),
                )
            })
            .children([
                row(
                    Field::Name.label(),
                    self.text_input(Field::Name, false, window, cx),
                ),
                row(
                    Field::Start.label(),
                    self.time_input(Field::Start, binding.time(Field::Start), false, window, cx),
                ),
                row(
                    Field::Duration.label(),
                    self.time_input(
                        Field::Duration,
                        binding.time(Field::Duration),
                        false,
                        window,
                        cx,
                    ),
                ),
                row(
                    "End Time",
                    div()
                        .debug_selector(|| "score-properties-end".into())
                        .py(unit(4.))
                        .truncate()
                        .child(self.end.clone()),
                ),
                row(
                    "Color",
                    self.color_control(binding.properties.background_color, window, cx),
                ),
            ])
            .when(
                !matches!(
                    binding.properties.kind,
                    blue_data::project::ObjectPropertiesKind::Comment
                        | blue_data::project::ObjectPropertiesKind::AudioFile
                ),
                |form| {
                    form.children([
                        row(
                            "Time Behavior",
                            self.behavior_control(binding.properties.time_behavior, cx),
                        ),
                        row(
                            "Use Repeat Point",
                            self.repeat_toggle(binding.repeats(), checked, cx),
                        ),
                        row(
                            Field::Repeat.label(),
                            self.time_input(
                                Field::Repeat,
                                binding.time(Field::Repeat),
                                !checked,
                                window,
                                cx,
                            ),
                        ),
                    ])
                },
            )
            .children(chain())
    }
}

impl ScoreObjectProperties {
    fn text_input(&self, field: Field, disabled: bool, window: &Window, cx: &App) -> Div {
        let disabled = disabled
            || self.processors.as_ref().is_some_and(Inline::pending)
            || (self.roll_error && !self.has_draft())
            || (self.suspended && self.pending != Some(field));
        let input = &self.input(field).state;
        let error = self.error.as_ref().filter(|error| error.field == field);
        let border = if error.is_some() {
            palette::DANGER
        } else if input.focus_handle(cx).is_focused(window) {
            palette::FOCUS
        } else {
            palette::SURFACE_EDGE
        };
        div()
            .flex()
            .flex_col()
            .gap(unit(2.))
            .child(
                control()
                    .debug_selector(move || field.selector().into())
                    .h(unit(26.))
                    .border_color(rgb(border))
                    .child(
                        Input::new(input)
                            .h_full()
                            .appearance(false)
                            .aria_label(field.label())
                            .disabled(disabled)
                            .blue_text(TextRole::Body),
                    ),
            )
            .when_some(error, |el, error| {
                el.child(
                    div()
                        .debug_selector(|| "score-properties-error".into())
                        .blue_text(TextRole::Subheadline)
                        .text_color(rgb(palette::DANGER))
                        .child(error.message.clone()),
                )
            })
    }

    fn time_input(
        &self,
        field: Field,
        time: ObjectTime,
        disabled: bool,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let interaction = self.interaction;
        let view = cx.weak_entity();
        let active_base = if self.input(field).smpte {
            ObjectTimeBase::Smpte
        } else {
            time.time_base
        };
        let selected = TIME_BASES
            .iter()
            .find(|(base, ..)| *base == active_base)
            .map_or("", |(_, label, _)| *label);
        let options = TIME_BASES
            .map(|(base, _, label)| (label, base == active_base, MenuChoice::Format(field, base)));
        div()
            .flex()
            .flex_col()
            .gap(unit(2.))
            .child(menu(
                field.format_selector(),
                format!("{} format", field.label()),
                selected,
                disabled || self.suspended,
                options,
                interaction,
                view,
            ))
            .child(self.text_input(field, disabled, window, cx))
    }

    fn behavior_control(&self, value: TimeBehavior, cx: &Context<Self>) -> Div {
        let selected = BEHAVIORS
            .iter()
            .find(|(behavior, _)| *behavior == value)
            .map_or("Not supported", |(_, label)| *label);
        menu(
            "score-properties-behavior",
            "Time Behavior",
            selected,
            self.suspended,
            BEHAVIORS.map(|(behavior, label)| {
                (
                    label,
                    behavior == value,
                    MenuChoice::Edit(ObjectPropertyEdit::SetTimeBehavior { behavior }),
                )
            }),
            self.interaction,
            cx.weak_entity(),
        )
    }

    fn repeat_toggle(&self, enabled: bool, checked: bool, cx: &Context<Self>) -> Div {
        let interaction = self.interaction;
        let view = cx.weak_entity();
        div()
            .h(unit(14.))
            .flex()
            .items_center()
            .debug_selector(|| "score-properties-repeat-enabled".into())
            .child(
                Checkbox::new("score-properties-repeat-enabled")
                    .checked(checked)
                    .disabled(!enabled || self.suspended)
                    .accessibility_label("Use Repeat Point")
                    .on_change(move |checked, _, cx| {
                        let op = if *checked {
                            ObjectPropertyEdit::EnableRepeatPoint
                        } else {
                            ObjectPropertyEdit::DisableRepeatPoint
                        };
                        let _ = view.update(cx, |this, cx| this.choose(interaction, op, cx));
                    }),
            )
    }

    fn color_control(&self, argb: i32, window: &Window, cx: &Context<Self>) -> Div {
        let color = rgb(argb as u32 & 0xffffff);
        let picker = self.color.as_ref().map(|draft| draft.picker.clone());
        let interaction = self.interaction;
        let view = cx.weak_entity();
        let label = color_text(argb);
        let trigger = Button::new("score-properties-color")
            .disabled(self.suspended)
            .ghost()
            .compact()
            .min_w_0()
            .w(unit(24.))
            .h(unit(24.))
            .p_0()
            .rounded(window.rem_size() * crate::style::rem_value(4.))
            .bg(color)
            .custom(
                ButtonCustomVariant::new(cx)
                    .hover(color.into())
                    .active(color.into()),
            )
            .accessibility_label(format!("Score object color {label}"));
        let swatch = Popover::new("score-properties-color-picker")
            .open(picker.is_some())
            .anchor(Anchor::TopRight)
            .offset(window.rem_size() * crate::style::rem_value(8.))
            .p_0()
            .on_open_change(move |open, window, cx| {
                let _ = view.update(cx, |this, cx| {
                    if *open {
                        this.open_color(interaction, window, cx);
                    } else if interaction == this.interaction && this.color.take().is_some() {
                        this.interaction += 1;
                        cx.notify();
                    }
                });
            })
            .trigger(trigger)
            .content(move |_, _, _| div().children(picker.clone()));
        div()
            .flex()
            .items_center()
            .gap(unit(8.))
            .child(
                div()
                    .debug_selector(|| "score-properties-color".into())
                    .flex_none()
                    .rounded(unit(4.))
                    .border_1()
                    .border_color(rgb(palette::CONTROL_EDGE))
                    .child(swatch),
            )
            .child(div().truncate().child(label))
    }
}

fn row(label: &'static str, content: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(unit(8.))
        .px(unit(12.))
        .py(unit(6.))
        .child(
            div()
                .w(unit(112.))
                .min_w(unit(64.))
                .text_right()
                .child(label),
        )
        .child(div().flex_1().min_w(unit(60.)).child(content))
}

fn control() -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .rounded(unit(4.))
        .border_1()
        .border_color(rgb(palette::CONTROL_EDGE))
}

fn menu(
    id: &'static str,
    label: impl Into<SharedString>,
    selected: &'static str,
    disabled: bool,
    options: impl IntoIterator<Item = (&'static str, bool, MenuChoice)> + Clone + 'static,
    interaction: u64,
    view: WeakEntity<ScoreObjectProperties>,
) -> Div {
    // Kit wraps the button in an auto-sized popup trigger. Stretch that
    // wrapper so the full-width button and popup anchor span the field.
    control()
        .flex_col()
        .items_stretch()
        .relative()
        .debug_selector(move || id.into())
        .child(
            Button::new(id)
                .ghost()
                .compact()
                .w_full()
                .min_w_0()
                .min_h(unit(24.))
                .h_auto()
                .px(unit(6.))
                .py(unit(3.))
                .disabled(disabled)
                .accessibility_label(label)
                .child(
                    div().flex().w_full().items_center().pr(unit(16.)).child(
                        div()
                            .min_w_0()
                            .blue_text(TextRole::Body)
                            .font_weight(FontWeight::NORMAL)
                            .line_height(unit(16.))
                            .child(selected),
                    ),
                )
                .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, popup_window, _| {
                    let mut menu = crate::menus::bounded_popup(menu, popup_window);
                    for (label, checked, op) in options.clone() {
                        let view = view.clone();
                        menu = menu.item(popup::item(label).checked(checked).on_click(
                            move |_, window, cx| {
                                if !checked {
                                    let _ = view.update(cx, |this, cx| match op.clone() {
                                        MenuChoice::Edit(op) => this.choose(interaction, op, cx),
                                        MenuChoice::Format(field, base) => {
                                            this.choose_format(
                                                interaction,
                                                field,
                                                base,
                                                window,
                                                cx,
                                            );
                                        }
                                    });
                                }
                            },
                        ));
                    }
                    menu
                }),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right(unit(8.))
                .flex()
                .items_center()
                .child(
                    Icon::new(IconName::ChevronDown)
                        .size(unit(14.))
                        .text_color(rgb(palette::MUTED)),
                ),
        )
}
