//! Split Snap control and the Notes toolbar's Ruler trigger.
use super::*;
use crate::workbench::snap::snap_label;
use gpui_kit::{
    base::Disableable,
    component::{
        Icon, IconName,
        button::{Button, ButtonVariants},
        menu::PopupMenuItem,
        popover::Popover,
    },
    prelude::FluentBuilder,
};

const GROUPS: [(&str, &[&str]); 4] = [
    (
        "Musical",
        &[
            "BAR",
            "HALF",
            "BEAT",
            "EIGHTH",
            "SIXTEENTH",
            "THIRTY_SECOND",
            "SIXTY_FOURTH",
        ],
    ),
    (
        "Triplets",
        &["QUARTER_TRIPLET", "EIGHTH_TRIPLET", "SIXTEENTH_TRIPLET"],
    ),
    ("Time", &["ONE_SECOND", "HUNDRED_MS", "TEN_MS", "ONE_MS"]),
    ("SMPTE", &["FRAME"]),
];

impl PianoRollEditor {
    pub(in crate::workbench::piano_roll) fn timing_controls(
        &self,
        roll: &PianoRollProjection,
        cx: &Context<Self>,
    ) -> Div {
        let scope = self.timing_scope(cx);
        let enabled = roll.snap_enabled;
        let foreground = rgb(if enabled {
            palette::FOREGROUND
        } else {
            palette::MUTED
        });
        let border = rgba(if enabled {
            palette::SELECTION_EDGE
        } else {
            palette::DIVIDER
        });
        let label = format!("Snap: {}", snap_label(&roll.snap_value).1);
        let select = self.timing.step_menu.as_ref().map(|menu| menu.view.clone());
        let epoch = self.timing.step_menu.as_ref().map(|menu| menu.epoch);
        let generation = self.timing.generation;
        let trigger = toolbar_button(("piano-roll-snap-menu", generation))
            .track_focus(&self.timing.step_focus)
            .h(unit(20.))
            .w(unit(21.))
            .disabled(scope.is_none())
            .text_color(foreground)
            .accessibility_label("Piano roll snap step")
            .tooltip("Configure snap value")
            .child(
                Icon::new(IconName::ChevronDown)
                    .size(unit(12.))
                    .text_color(foreground),
            );
        let popover = Popover::new(("piano-roll-snap-popover", generation))
            .anchor(Anchor::TopLeft)
            .appearance(false)
            .overlay_closable(false)
            .p_0()
            .open(select.is_some())
            .trigger(trigger)
            .on_open_change({
                let view = cx.weak_entity();
                move |open, window, cx| {
                    let _ = view.update(cx, |editor, cx| {
                        if *open && let Some(scope) = scope.clone() {
                            editor.emit_timing(scope, TimingAction::OpenSteps, window, cx);
                        } else if !*open && let Some(epoch) = epoch {
                            editor.close_steps(epoch, window, cx);
                        }
                    });
                }
            })
            .when_some(select, |popover, menu| {
                popover
                    .track_focus(&menu.focus_handle(cx))
                    .content(move |_, _, _| menu.clone())
            });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(unit(8.))
            .track_focus(&self.timing.focus)
            .child(
                div()
                    .h(unit(22.))
                    .flex()
                    .flex_none()
                    .items_center()
                    .rounded(unit(4.))
                    .border_1()
                    .border_color(border)
                    .when(enabled, |el| el.bg(rgba(palette::SELECTION)))
                    .child(self.timing_button(TimingButton::ToggleSnap, &label, foreground, cx))
                    .child(
                        div()
                            .debug_selector(|| "piano-roll-snap-menu".into())
                            .flex_none()
                            .h_full()
                            .border_l_1()
                            .border_color(border)
                            .child(popover),
                    ),
            )
            .child(
                div()
                    .h(unit(22.))
                    .flex_none()
                    .rounded(unit(4.))
                    .border_1()
                    .border_color(rgba(palette::DIVIDER))
                    .bg(rgb(palette::SURFACE))
                    .child(self.timing_button(
                        TimingButton::Ruler,
                        "Ruler",
                        rgb(palette::FOREGROUND),
                        cx,
                    )),
            )
    }

    fn timing_button(
        &self,
        button: TimingButton,
        label: &str,
        color: Rgba,
        cx: &Context<Self>,
    ) -> Div {
        let (id, title) = match button {
            TimingButton::ToggleSnap => ("piano-roll-snap-toggle", "Toggle Piano Roll snap"),
            TimingButton::Ruler => (
                "piano-roll-ruler-config",
                "Configure ruler display settings",
            ),
        };
        let generation = self.timing.generation;
        let disabled = self.timing_binding(cx).is_none();
        div()
            .debug_selector(move || id.into())
            .when(!disabled, |el| {
                el.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |editor, _, window, cx| {
                        editor.press_timing_button(button, generation, window, cx);
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(move |editor, _, _, _| {
                        if editor
                            .timing
                            .press
                            .as_ref()
                            .is_some_and(|press| press.button == button)
                        {
                            editor.timing.press = None;
                        }
                    }),
                )
            })
            .child(
                toolbar_button((id, generation))
                    .track_focus(match button {
                        TimingButton::ToggleSnap => &self.timing.toggle_focus,
                        TimingButton::Ruler => &self.timing.ruler_focus,
                    })
                    .h(unit(20.))
                    .px(unit(if button == TimingButton::Ruler {
                        8.
                    } else {
                        6.
                    }))
                    .disabled(disabled)
                    .tooltip(title)
                    .when(button == TimingButton::ToggleSnap, |button| {
                        button.aria_selected(
                            self.binding
                                .as_ref()
                                .is_some_and(|binding| binding.roll.snap_enabled),
                        )
                    })
                    .child(
                        div()
                            .text_size(unit(13.))
                            .line_height(unit(16.))
                            .font_weight(FontWeight::NORMAL)
                            .text_color(color)
                            .whitespace_nowrap()
                            .child(label.to_owned()),
                    )
                    .on_click(cx.listener(move |editor, event, window, cx| {
                        editor.release_timing_button(button, generation, event, window, cx);
                    })),
            )
    }

    pub(super) fn open_steps(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.timing.step_menu.is_some() {
            return;
        }
        let Some(scope) = self.timing_scope(cx) else {
            return;
        };
        self.timing.step_epoch += 1;
        let epoch = self.timing.step_epoch;
        let selected = scope.binding.roll.snap_value.clone();
        let editor = cx.weak_entity();
        let trigger = self.timing.step_focus.clone();
        let menu = PopupMenu::build(window, cx, move |mut menu, window, cx| {
            menu = menu
                .action_context(trigger)
                .min_w(unit(140.).to_pixels(window.rem_size()));
            for (index, (label, values)) in GROUPS.into_iter().enumerate() {
                if index == 2 {
                    menu = menu.separator();
                }
                let submenu = PopupMenu::build(window, cx, |menu, window, _| {
                    values.iter().fold(
                        menu.min_w(unit(140.).to_pixels(window.rem_size())),
                        |menu, &value| {
                            menu.item(step_item(
                                value,
                                &selected,
                                editor.clone(),
                                scope.clone(),
                                epoch,
                            ))
                        },
                    )
                });
                menu = menu.item(PopupMenuItem::submenu(label, submenu));
            }
            menu.item(step_item(
                "SAMPLE",
                &selected,
                editor.clone(),
                scope.clone(),
                epoch,
            ))
            .separator()
            .item(step_item("AUTO", &selected, editor, scope, epoch))
        });
        let dismiss = crate::workbench::listeners::listen(
            cx,
            &menu,
            window,
            move |editor, menu, _: &DismissEvent, window, cx| {
                if editor
                    .timing
                    .step_menu
                    .as_ref()
                    .is_some_and(|open| open.view == *menu)
                {
                    editor.close_steps(epoch, window, cx);
                }
            },
        );
        let activation = cx.observe_window_activation(window, move |editor, window, cx| {
            if !window.is_window_active()
                && editor
                    .timing
                    .step_menu
                    .as_ref()
                    .is_some_and(|menu| menu.epoch == epoch)
            {
                editor.timing.cancel(cx);
                cx.notify();
            }
        });
        window.focus(&menu.focus_handle(cx), cx);
        self.timing.step_menu = Some(StepMenu {
            epoch,
            view: menu,
            _dismiss: dismiss,
            _activation: activation,
        });
        cx.notify();
    }

    pub(in crate::workbench::piano_roll) fn hide_timing_controls(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = &self.timing.step_menu else {
            return;
        };
        let epoch = menu.epoch;
        let editor = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let _ = editor.update(cx, |editor, cx| {
                if editor
                    .timing
                    .step_menu
                    .as_ref()
                    .is_some_and(|menu| menu.epoch == epoch)
                {
                    editor.timing.step_menu = None;
                    window.focus(&editor.focus, cx);
                    cx.notify();
                }
            });
        });
    }

    fn close_steps(&mut self, epoch: u64, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .timing
            .step_menu
            .as_ref()
            .is_some_and(|menu| menu.epoch == epoch)
            && let Some(open) = self.timing.step_menu.take()
        {
            if open.view.focus_handle(cx).contains_focused(window, cx) {
                window.focus(&self.timing.step_focus, cx);
            }
            cx.notify();
        }
    }
}

fn toolbar_button(id: impl Into<ElementId>) -> Button {
    Button::new(id)
        .ghost()
        .compact()
        .rounded_none()
        .min_w_0()
        .py_0()
}

fn step_item(
    value: &'static str,
    selected: &str,
    editor: WeakEntity<PianoRollEditor>,
    scope: TimingScope,
    epoch: u64,
) -> PopupMenuItem {
    let label = snap_label(value).1;
    PopupMenuItem::element(move |_, _| {
        div()
            .debug_selector(move || format!("piano-roll-snap-{value}"))
            .child(label)
    })
    .accessibility_label(label)
    .checked(value == selected)
    .on_click(move |_, window, cx| {
        let _ = editor.update(cx, |editor, cx| {
            if editor
                .timing
                .step_menu
                .as_ref()
                .is_some_and(|menu| menu.epoch == epoch)
            {
                editor.emit_timing(
                    scope.clone(),
                    TimingAction::SetStep { epoch, value },
                    window,
                    cx,
                );
            }
        });
    })
}
