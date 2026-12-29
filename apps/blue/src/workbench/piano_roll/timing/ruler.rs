//! A local ruler draft shares the window's modal focus and never writes on blur.
use super::*;
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use gpui_kit::{
    base::Disableable,
    component::{
        Icon, IconName, Sizable, Size as InputSize,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        dialog::DialogEntrance,
        menu::{DropdownMenu, PopupMenuItem},
    },
    prelude::FluentBuilder,
};

const TITLE: &str = "PianoRoll Ruler Configuration";

#[derive(Clone, Copy)]
enum RulerExit {
    Apply,
    ConfirmKey,
    Cancel,
}

const FORMATS: [(&str, &str); 8] = [
    ("BEATS", "Beats"),
    ("BBT", "BBT"),
    ("BBST", "BBST"),
    ("BBF", "BBF"),
    ("TIME", "Time"),
    ("SMPTE", "SMPTE"),
    ("SECONDS", "Seconds"),
    ("FRAME", "Samples"),
];

#[derive(Clone)]
pub(super) struct RulerValues {
    global: bool,
    primary: String,
    secondary_enabled: bool,
    secondary: String,
}

impl RulerValues {
    pub(super) fn operation(&self) -> PianoRollEdit {
        PianoRollEdit::SetRuler {
            use_global_ruler: self.global,
            primary_time_display: self.primary.clone(),
            secondary_ruler_enabled: self.secondary_enabled,
            secondary_time_display: self.secondary.clone(),
        }
    }
}

pub(super) struct RulerForm {
    editor: WeakEntity<PianoRollEditor>,
    scope: TimingScope,
    values: RulerValues,
    cancel_focus: FocusHandle,
}

impl PianoRollEditor {
    pub(super) fn open_ruler(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.timing.ruler.is_some() || window.has_active_dialog(cx) {
            return;
        }
        let Some(scope) = self.timing_scope(cx) else {
            return;
        };
        let roll = &scope.binding.roll;
        let editor = cx.weak_entity();
        let form = cx.new(|cx| RulerForm {
            cancel_focus: cx.focus_handle().tab_index(0).tab_stop(true),
            editor: editor.clone(),
            scope: scope.clone(),
            values: RulerValues {
                global: roll.use_global_ruler,
                primary: roll.primary_time_display.clone(),
                secondary_enabled: roll.secondary_ruler_enabled,
                secondary: roll.secondary_time_display.clone(),
            },
        });
        // Restore focus to Notes on every way out of the modal.
        window.focus(&self.focus, cx);
        let form_view = form.clone();
        let form_id = form.entity_id();
        let id = window.open_dialog(cx, move |dialog, window, _| {
            let apply = editor.clone();
            let cancel = editor.clone();
            let close = editor.clone();
            crate::style::dialog(dialog)
                .title(TITLE)
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(384.).to_pixels(window.rem_size()))
                .close_button(false)
                .p(unit(16.))
                .bg(rgb(palette::POPOVER))
                .border_color(rgba(palette::MENU_BORDER))
                .on_ok(move |_, window, cx| {
                    let _ = apply.update(cx, |editor, cx| {
                        editor.finish_ruler(form_id, RulerExit::ConfirmKey, window, cx);
                    });
                    false
                })
                .on_cancel(move |_, window, cx| {
                    let _ = cancel.update(cx, |editor, cx| {
                        editor.finish_ruler(form_id, RulerExit::Cancel, window, cx);
                    });
                    false
                })
                .on_close(move |_, _, cx| {
                    let _ = close.update(cx, |editor, cx| {
                        editor.forget_ruler(form_id, cx);
                    });
                })
                .child(form_view.clone())
        });
        self.timing.ruler = Some(RulerDialog {
            id,
            owner: window.window_handle(),
            content: crate::window_content_id(window, cx),
            scope,
            form,
        });
        cx.notify();
    }

    pub(crate) fn has_open_ruler(&self) -> bool {
        self.timing.ruler.is_some()
    }

    #[cfg(test)]
    pub(crate) fn ruler_cancel_focus(&self, cx: &App) -> Option<FocusHandle> {
        Some(
            self.timing
                .ruler
                .as_ref()?
                .form
                .read(cx)
                .cancel_focus
                .clone(),
        )
    }

    fn ruler_is_current(&self, scope: &TimingScope, form: EntityId, cx: &App) -> bool {
        self.timing_scope_is_current(scope, cx)
            && self
                .timing
                .ruler
                .as_ref()
                .is_some_and(|dialog| dialog.form.entity_id() == form)
    }

    fn forget_ruler(&mut self, form_id: EntityId, cx: &mut Context<Self>) {
        if self
            .timing
            .ruler
            .as_ref()
            .is_some_and(|dialog| dialog.form.entity_id() == form_id)
        {
            self.timing.ruler = None;
            cx.notify();
        }
    }

    fn finish_ruler(
        &mut self,
        form_id: EntityId,
        exit: RulerExit,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(dialog) = self
            .timing
            .ruler
            .as_ref()
            .filter(|dialog| dialog.form.entity_id() == form_id)
        else {
            return;
        };
        let form = dialog.form.read(cx);
        let apply = match exit {
            RulerExit::Apply => true,
            RulerExit::ConfirmKey => !form.cancel_focus.is_focused(window),
            RulerExit::Cancel => false,
        };
        let scope = dialog.scope.clone();
        let action = apply.then(|| TimingAction::ApplyRuler(form.values.clone()));
        let id = dialog.id;
        self.forget_ruler(form_id, cx);
        // Closing by ID here lets both keyboard and pointer actions restore
        // the Notes focus before an accepted edit refreshes the projection.
        window.close_dialog_by_id(id, cx);
        if self.timing_scope_is_current(&scope, cx) {
            window.focus(&self.focus, cx);
        }
        if let Some(action) = action {
            self.emit_timing(scope, action, window, cx);
        }
    }
}

impl RulerForm {
    fn current(&self, window: &Window, cx: &Context<Self>) -> bool {
        window.is_window_active()
            && self.editor.upgrade().is_some_and(|editor| {
                editor
                    .read(cx)
                    .ruler_is_current(&self.scope, cx.entity_id(), cx)
            })
    }

    fn format_menu(&self, primary: bool, disabled: bool, cx: &Context<Self>) -> Div {
        let value = if primary {
            &self.values.primary
        } else {
            &self.values.secondary
        };
        let id = if primary {
            "piano-roll-ruler-primary"
        } else {
            "piano-roll-ruler-secondary"
        };
        let label = if primary {
            "Primary ruler format"
        } else {
            "Secondary ruler format"
        };
        let selected = value.clone();
        let name = FORMATS
            .iter()
            .find(|(key, _)| *key == value)
            .map_or("Beats", |(_, label)| *label);
        let view = cx.weak_entity();
        let trigger = Button::new(id)
            .ghost()
            .compact()
            .w_full()
            .h(unit(24.))
            .px(unit(8.))
            .py_0()
            .min_w_0()
            .disabled(disabled)
            .accessibility_label(label)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .min_w_0()
                    .blue_text(TextRole::Body)
                    .font_weight(FontWeight::NORMAL)
                    .child(div().truncate().child(name))
                    .child(
                        Icon::new(IconName::ChevronDown)
                            .size(unit(14.))
                            .text_color(rgb(palette::MUTED)),
                    ),
            );
        div()
            .debug_selector(move || id.into())
            .flex_1()
            .min_w_0()
            .h(unit(26.))
            .rounded(unit(4.))
            .border_1()
            .border_color(rgba(palette::DIVIDER))
            .bg(rgb(palette::SURFACE))
            .when(disabled, |el| el.opacity(0.5))
            .child(trigger.dropdown_menu(move |menu, popup_window, _| {
                let menu = crate::menus::bounded_popup(menu, popup_window);
                FORMATS.into_iter().fold(menu, |menu, (value, label)| {
                    let view = view.clone();
                    menu.item(
                        PopupMenuItem::element(move |_, _| {
                            crate::style::popup::label(label)
                                .debug_selector(move || format!("piano-roll-ruler-format-{value}"))
                        })
                        .accessibility_label(label)
                        .checked(value == selected)
                        .on_click(move |_, window, cx| {
                            let _ = view.update(cx, |form, cx| {
                                if form.current(window, cx)
                                    && !form.values.global
                                    && (primary || form.values.secondary_enabled)
                                {
                                    if primary {
                                        form.values.primary = value.into();
                                    } else {
                                        form.values.secondary = value.into();
                                    }
                                    cx.notify();
                                }
                            });
                        }),
                    )
                })
            }))
    }

    fn footer(&self, cx: &Context<Self>) -> Div {
        let apply = self.editor.clone();
        let cancel = self.editor.clone();
        let form_id = cx.entity_id();
        div()
            .flex()
            .flex_none()
            .justify_end()
            .gap(unit(8.))
            .pt(unit(8.))
            .border_t_1()
            .border_color(rgba(palette::DIVIDER))
            .child(
                div()
                    .debug_selector(|| "piano-roll-ruler-cancel".into())
                    .rounded(unit(4.))
                    .border_1()
                    .border_color(rgba(palette::DIVIDER))
                    .bg(rgb(palette::ACTIVE_LINE))
                    .child(
                        footer_button("piano-roll-ruler-cancel", "Cancel")
                            .track_focus(&self.cancel_focus)
                            .on_click(move |_, window, cx| {
                                let _ = cancel.update(cx, |editor, cx| {
                                    editor.finish_ruler(form_id, RulerExit::Cancel, window, cx)
                                });
                            }),
                    ),
            )
            .child(
                div()
                    .debug_selector(|| "piano-roll-ruler-ok".into())
                    .rounded(unit(4.))
                    .bg(rgba(palette::SELECTION))
                    .child(footer_button("piano-roll-ruler-ok", "OK").on_click(
                        move |_, window, cx| {
                            let _ = apply.update(cx, |editor, cx| {
                                editor.finish_ruler(form_id, RulerExit::Apply, window, cx)
                            });
                        },
                    )),
            )
            .when(!self.current_for_display(cx), |el| el.opacity(0.5))
    }

    fn current_for_display(&self, cx: &Context<Self>) -> bool {
        self.editor.upgrade().is_some_and(|editor| {
            editor
                .read(cx)
                .ruler_is_current(&self.scope, cx.entity_id(), cx)
        })
    }
}

impl Render for RulerForm {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let global = self.values.global;
        let enabled = self.values.secondary_enabled;
        let current = self.current_for_display(cx);
        div()
            .debug_selector(|| "piano-roll-ruler-dialog".into())
            .flex()
            .flex_col()
            .gap(unit(16.))
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::FOREGROUND))
            .pt(unit(16.))
            .border_t_1()
            .border_color(rgba(palette::DIVIDER))
            .child(
                div()
                    .debug_selector(|| "piano-roll-ruler-global".into())
                    .child(
                        Checkbox::new("piano-roll-ruler-global")
                            .blue_label("Use Global Ruler Settings")
                            .with_size(InputSize::Small)
                            .checked(global)
                            .disabled(!current)
                            .on_change(cx.listener(|form, &checked, window, cx| {
                                if form.current(window, cx) {
                                    form.values.global = checked;
                                    cx.notify();
                                }
                            })),
                    ),
            )
            .child(
                div()
                    .relative()
                    .mt(unit(8.))
                    .rounded(unit(4.))
                    .border_l_1()
                    .border_r_1()
                    .border_b_1()
                    .border_color(rgba(palette::DIVIDER))
                    .px(unit(12.))
                    .pt(unit(26.))
                    .pb(unit(12.))
                    .flex()
                    .flex_col()
                    .gap(unit(12.))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(unit(-8.))
                            .flex()
                            .items_center()
                            .gap(unit(4.))
                            .child(div().w(unit(12.)).h(px(1.)).bg(rgba(palette::DIVIDER)))
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .child("Local Ruler Settings"),
                            )
                            .child(div().flex_1().h(px(1.)).bg(rgba(palette::DIVIDER))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(unit(8.))
                            .child(div().font_weight(FontWeight::BOLD).child("Primary Ruler"))
                            .child(format_row(self.format_menu(true, global || !current, cx))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(unit(8.))
                            .child(div().font_weight(FontWeight::BOLD).child("Secondary Ruler"))
                            .child(
                                div()
                                    .debug_selector(|| "piano-roll-ruler-secondary-enabled".into())
                                    .child(
                                        Checkbox::new("piano-roll-ruler-secondary-enabled")
                                            .blue_label("Enabled")
                                            .with_size(InputSize::Small)
                                            .checked(enabled)
                                            .disabled(global || !current)
                                            .on_change(cx.listener(
                                                |form, &checked, window, cx| {
                                                    if form.current(window, cx)
                                                        && !form.values.global
                                                    {
                                                        form.values.secondary_enabled = checked;
                                                        cx.notify();
                                                    }
                                                },
                                            )),
                                    ),
                            )
                            .child(format_row(self.format_menu(
                                false,
                                global || !enabled || !current,
                                cx,
                            ))),
                    ),
            )
            .child(self.footer(cx))
    }
}

fn format_row(control: Div) -> Div {
    div()
        .flex()
        .items_center()
        .gap(unit(8.))
        .child(
            div()
                .w(unit(64.))
                .flex_none()
                .text_color(rgb(palette::MUTED))
                .child("Format:"),
        )
        .child(control)
}

fn footer_button(id: &'static str, label: &'static str) -> Button {
    Button::new(id)
        .ghost()
        .compact()
        .h(unit(26.))
        .px(unit(12.))
        .py_0()
        .child(
            div()
                .blue_text(TextRole::Body)
                .font_weight(FontWeight::NORMAL)
                .child(label),
        )
}
