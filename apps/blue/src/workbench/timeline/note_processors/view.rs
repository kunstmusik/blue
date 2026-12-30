mod inspector;
use super::*;
use crate::style::{BlueButton, action_icon, compact_action};
use crate::style::{BlueTypography, TextRole};
use gpui_kit::assets::IconName as ActionIcon;
use gpui_kit::component::input::{Input, InputEvent};
use inspector::{MenuTarget, import_menu};

#[derive(Clone, Copy)]
enum Action {
    Remove,
    Up,
    Down,
    Copy,
    Cut,
    Paste,
    Clear,
    Preset,
}

impl Action {
    fn id(self) -> &'static str {
        match self {
            Self::Remove => "processors-remove",
            Self::Up => "processors-up",
            Self::Down => "processors-down",
            Self::Copy => "processors-copy",
            Self::Cut => "processors-cut",
            Self::Paste => "processors-paste",
            Self::Clear => "processors-clear",
            Self::Preset => "processors-save-as",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Remove => "Remove",
            Self::Up => "Up",
            Self::Down => "Down",
            Self::Copy => "Copy",
            Self::Cut => "Cut",
            Self::Paste => "Paste",
            Self::Clear => "Clear",
            Self::Preset => "Save As…",
        }
    }
}

pub(super) fn button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    compact_action(id).blue_label(label)
}

pub(super) fn dialog_button(id: &'static str, label: &'static str) -> Button {
    button(id, label).h(unit(30.)).px(unit(12.))
}

// These triggers are half-way down a centered dialog. A taller Kit
// popover can open under the pointer and preselect a different processor
// before the first arrow key. Keep room for the trigger on either side.
fn processor_menu(
    menu: gpui_kit::component::menu::PopupMenu,
    window: &Window,
) -> gpui_kit::component::menu::PopupMenu {
    crate::menus::bounded_popup(menu, window).max_h(window.viewport_size().height * 0.45)
}

impl Render for Draft {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let owner = cx.weak_entity();
        let inline = self.inline.is_some();
        let target = MenuTarget::capture(self);
        let id = if inline {
            "inline-processors-add"
        } else {
            "processors-add"
        };
        let add = compact_action(id)
            .child(action_icon(ActionIcon::Plus))
            .when(!inline, |button| button.blue_label("Add"))
            .accessibility_label("Add processor")
            .debug_selector(move || id.into())
            .when(inline, |button| {
                button
                    .w(unit(26.))
                    .px_0()
                    .tooltip("Add processor")
                    .disabled(self.inline_pending())
            })
            .dropdown_menu(move |menu, window, _| {
                let menu = processor_menu(menu, window);
                NoteProcessorKind::ALL
                    .iter()
                    .copied()
                    .fold(menu, |menu, kind| {
                        let label = kind.label();
                        let owner = owner.clone();
                        menu.item(
                            crate::style::popup::identified(
                                label,
                                format!("processors-add-{label}"),
                            )
                            .on_click(move |_, window, cx| {
                                _ = owner.update(cx, |draft, cx| {
                                    if target.matches(draft) {
                                        draft.append([kind.authored()], window, cx)
                                    }
                                });
                            }),
                        )
                    })
            });
        let owner = cx.weak_entity();
        let import = button("processors-import", "Import")
            .debug_selector(|| "processors-import".into())
            .dropdown_menu(move |menu, window, cx| import_menu(menu, window, cx, &owner, target));
        let chosen = self.selected.and_then(|index| self.rows.get(index));
        let controls = if inline {
            self.inline_controls(add, cx)
        } else {
            div()
                .flex()
                .flex_none()
                .flex_wrap()
                .gap(unit(4.))
                .child(add)
                .children(
                    [
                        Action::Remove,
                        Action::Up,
                        Action::Down,
                        Action::Copy,
                        Action::Cut,
                        Action::Paste,
                        Action::Clear,
                    ]
                    .into_iter()
                    .map(|action| {
                        let disabled = action.disabled(self, cx);
                        button(action.id(), action.label())
                            .debug_selector(move || action.id().into())
                            .disabled(disabled)
                            .on_click(cx.listener(move |form, _, window, cx| {
                                form.action(action, window, cx)
                            }))
                    }),
                )
                .when(!self.presets.is_empty(), |controls| controls.child(import))
                .child(
                    button(Action::Preset.id(), Action::Preset.label())
                        .debug_selector(|| "processors-save-as".into())
                        .disabled(self.rows.is_empty() && self.preset.is_none())
                        .on_click(cx.listener(|form, _, window, cx| {
                            form.action(Action::Preset, window, cx)
                        })),
                )
        }
        .children(self.preset.as_ref().map(|input| {
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(unit(4.))
                .child(
                    div()
                        .w(unit(96.))
                        .min_w_0()
                        .debug_selector(|| "processors-preset-name".into())
                        .child(
                            Styled::h(Input::new(input), unit(22.))
                                .px(unit(6.))
                                .py(unit(1.))
                                .aria_label("Chain name")
                                .blue_text(TextRole::Body),
                        ),
                )
                .child(
                    button("processors-preset-ok", "OK")
                        .debug_selector(|| "processors-preset-ok".into())
                        .disabled(self.rows.is_empty() || input.read(cx).value().trim().is_empty())
                        .on_click(cx.listener(|form, _, window, cx| form.save_preset(window, cx))),
                )
        }));
        let row_list = div()
            .id("score-processor-list")
            .flex_none()
            .max_h(unit(144.))
            .overflow_y_scroll()
            .rounded(unit(4.))
            .bg(rgb(palette::LIST_BACKGROUND))
            .border_1()
            .border_color(rgb(palette::BORDER))
            .when(self.rows.is_empty(), |list| {
                list.child(
                    div()
                        .px(unit(8.))
                        .py(unit(5.))
                        .text_color(rgb(palette::MUTED))
                        .child("No processors"),
                )
            })
            .children(self.rows.iter().enumerate().map(|(index, row)| {
                let label = row.original.kind().label();
                let id = row.id;
                let selected = self.selected == Some(index);
                div()
                    .id(("processor-row", id))
                    .debug_selector(move || format!("processor-row-{index}"))
                    .cursor_pointer()
                    .px(unit(8.))
                    .py(unit(4.))
                    .text_color(rgb(palette::FOREGROUND))
                    .hover(|style| style.bg(rgb(palette::ACTIVE_LINE)))
                    .when(selected, |row| row.bg(rgba(palette::PROPERTY_SELECTED)))
                    .child(label)
                    .when(inline, |row| {
                        row.on_mouse_down(
                            MouseButton::Right,
                            cx.listener(move |draft, _, window, cx| {
                                // Kit builds the list menu as this press bubbles.
                                draft.select_row(id, window, cx);
                            }),
                        )
                    })
                    .on_click(
                        cx.listener(move |draft, _, window, cx| draft.select_row(id, window, cx)),
                    )
            }));
        if inline {
            return div()
                .id("inline-note-processors")
                .debug_selector(|| "inline-note-processors".into())
                .flex()
                .flex_col()
                .flex_none()
                .min_w_0()
                .gap(unit(4.))
                .mt(unit(8.))
                .px(unit(12.))
                .py(unit(8.))
                .border_t_1()
                .border_color(rgb(palette::BORDER))
                .blue_text(TextRole::Body)
                .on_key_down(cx.listener(|form, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape"
                        && event.keystroke.modifiers == Modifiers::default()
                        && form.inline_pending()
                        && !form.busy(cx)
                    {
                        form.reset_inline(window, cx);
                        cx.stop_propagation();
                    }
                }))
                .child(div().blue_text(TextRole::Headline).child("Note Processors"))
                .child(controls)
                .child(self.inline_list(row_list, cx))
                .children(
                    chosen.map(|row| {
                        row.render(self.preset.is_some() || !self.current(window, cx), cx)
                    }),
                )
                .children(self.error.as_ref().map(|message| {
                    div()
                        .flex_none()
                        .debug_selector(|| "inline-processors-error".into())
                        .text_color(rgb(palette::DANGER))
                        .child(message.clone())
                }))
                .into_any_element();
        }
        div()
            .debug_selector(|| "score-note-processor-dialog".into())
            .flex()
            .flex_col()
            .min_w_0()
            .max_h(crate::window_frame::dialog_height(
                window.viewport_size().height * 0.82,
                px(2.),
                window,
            ))
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::FOREGROUND))
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(unit(16.))
                    .pb(unit(8.))
                    .border_b_1()
                    .border_color(rgb(palette::BORDER))
                    .child(
                        div()
                            .id("processor-target")
                            .role(Role::Label)
                            .aria_label(self.title.clone())
                            .min_w_0()
                            .child(self.title.clone())
                            .flex_1()
                            .truncate(),
                    )
                    .child(
                        compact_action("processors-close")
                            .child(action_icon(ActionIcon::X))
                            .ghost()
                            .accessibility_label("Close")
                            .on_click(cx.listener(|form, _, window, cx| form.cancel(window, cx))),
                    ),
            )
            .child(
                div()
                    .id("note-processors-content")
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(unit(6.))
                    .p(unit(16.))
                    .child(controls)
                    .child(row_list)
                    .children(chosen.map(|row| row.render(false, cx)))
                    .children(self.error.as_ref().map(|message| {
                        div()
                            .flex_none()
                            .debug_selector(|| "processors-error".into())
                            .text_color(rgb(palette::DANGER))
                            .child(message.clone())
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_end()
                    .gap(unit(8.))
                    .px(unit(16.))
                    .py(unit(12.))
                    .border_t_1()
                    .border_color(rgb(palette::BORDER))
                    .child(
                        dialog_button("processors-cancel", "Cancel")
                            .track_focus(&self.cancel_focus)
                            .debug_selector(|| "processors-cancel".into())
                            .on_click(cx.listener(|form, _, window, cx| form.cancel(window, cx))),
                    )
                    .child(
                        dialog_button("processors-save", "Save")
                            .primary()
                            .disabled(self.preset.is_some())
                            .track_focus(&self.save_focus)
                            .debug_selector(|| "processors-save".into())
                            .on_click(cx.listener(|form, _, window, cx| form.save(window, cx))),
                    ),
            )
            .into_any_element()
    }
}

impl Draft {
    fn select_row(&mut self, id: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.current(window, cx)
            && !self.busy(cx)
            && !self.inline_pending()
            && let Some(index) = self.rows.iter().position(|row| row.id == id)
        {
            self.selected = Some(index);
            if self.inline.is_some() {
                self.save_focus.focus(window, cx);
            }
            self.error = None;
            cx.notify();
        }
    }

    fn action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        if !self.current(window, cx) || self.busy(cx) || self.inline_pending() {
            return;
        }
        self.error = None;
        if self.inline.is_some() && !matches!(action, Action::Copy | Action::Preset) {
            self.inline_action(action, window, cx);
            return;
        }
        match action {
            Action::Remove => self.remove(),
            Action::Up => self.move_row(false),
            Action::Down => self.move_row(true),
            Action::Copy | Action::Cut => {
                if let Some(row) = self.selected.and_then(|index| self.rows.get(index)) {
                    match row.value(cx) {
                        Ok(value) => {
                            cx.set_global(Clipboard(value));
                            if matches!(action, Action::Cut) {
                                self.remove();
                            }
                        }
                        Err(error) => self.error = Some(error),
                    }
                }
            }
            Action::Paste => {
                if let Some(current) = cx.try_global::<Clipboard>() {
                    let insert = self.selected.map_or(self.rows.len(), |index| index + 1);
                    let row = fields::Row::new(self.next_id, current.0.clone(), window, cx);
                    self.next_id += 1;
                    self.rows.insert(insert, row);
                    self.selected = Some(insert);
                }
            }
            Action::Clear => {
                self.rows.clear();
                self.selected = None;
            }
            Action::Preset => {
                if self.preset.is_some() {
                    self.cancel_preset(window, cx);
                } else {
                    let input = cx.new(|cx| InputState::new(window, cx).placeholder("Chain name"));
                    crate::workbench::listeners::listen(
                        cx,
                        &input,
                        window,
                        |draft, source, event: &InputEvent, window, cx| {
                            if draft.preset.as_ref() != Some(source) {
                                return;
                            }
                            match event {
                                InputEvent::PressEnter { shift: false, .. } => {
                                    draft.save_preset(window, cx)
                                }
                                InputEvent::Change => cx.notify(),
                                _ => {}
                            }
                        },
                    )
                    .detach();
                    input.focus_handle(cx).focus(window, cx);
                    self.preset = Some(input);
                    self.pending(true);
                }
            }
        }
        cx.notify();
    }

    fn remove(&mut self) {
        if let Some(index) = self.selected.take() {
            self.rows.remove(index);
        }
    }

    fn move_row(&mut self, down: bool) {
        if let Some(index) = self.selected {
            let other = if down {
                (index + 1 < self.rows.len()).then_some(index + 1)
            } else {
                index.checked_sub(1)
            };
            if let Some(other) = other {
                self.rows.swap(index, other);
                self.selected = Some(other);
            }
        }
    }
}
