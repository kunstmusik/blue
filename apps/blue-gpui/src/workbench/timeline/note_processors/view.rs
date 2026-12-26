use super::*;
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use gpui_kit::component::input::{Input, InputEvent};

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
    Button::new(id)
        .outline()
        .compact()
        .h(unit(22.))
        .px(unit(6.))
        .py_0()
        .blue_label(label)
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
        let add = button("processors-add", "+ Add")
            .debug_selector(|| "processors-add".into())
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
                                    draft.append([kind.authored()], window, cx)
                                });
                            }),
                        )
                    })
            });
        let owner = cx.weak_entity();
        let import = button("processors-import", "Import")
            .debug_selector(|| "processors-import".into())
            .dropdown_menu(move |menu, window, cx| {
                let menu = processor_menu(menu, window);
                let Some(entity) = owner.upgrade() else {
                    return menu;
                };
                entity.read(cx).presets.iter().fold(menu, |menu, preset| {
                    let owner = owner.clone();
                    let name = preset.name.clone();
                    let label = name.clone();
                    menu.item(
                        crate::style::popup::identified(
                            name.clone(),
                            format!("processors-import-{label}"),
                        )
                        .on_click(move |_, window, cx| {
                            _ = owner.update(cx, |draft, cx| {
                                if let Some(preset) =
                                    draft.presets.iter().find(|preset| preset.name == name)
                                {
                                    draft.append(preset.processors.clone(), window, cx);
                                }
                            });
                        }),
                    )
                })
            });
        let chosen = self.selected.and_then(|index| self.rows.get(index));
        let controls = div()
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
                    let disabled = match action {
                        Action::Remove | Action::Copy | Action::Cut => chosen.is_none(),
                        Action::Up => !self.selected.is_some_and(|index| index > 0),
                        Action::Down => !self
                            .selected
                            .is_some_and(|index| index + 1 < self.rows.len()),
                        Action::Paste => cx.try_global::<Clipboard>().is_none(),
                        Action::Clear => self.rows.is_empty(),
                        _ => false,
                    };
                    button(action.id(), action.label())
                        .debug_selector(move || action.id().into())
                        .disabled(disabled)
                        .on_click(
                            cx.listener(move |form, _, window, cx| form.action(action, window, cx)),
                        )
                }),
            )
            .when(!self.presets.is_empty(), |controls| controls.child(import))
            .child(
                button(Action::Preset.id(), Action::Preset.label())
                    .debug_selector(|| "processors-save-as".into())
                    .disabled(self.rows.is_empty() && self.preset.is_none())
                    .on_click(
                        cx.listener(|form, _, window, cx| form.action(Action::Preset, window, cx)),
                    ),
            )
            .children(self.preset.as_ref().map(|input| {
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(unit(4.))
                    .child(
                        div()
                            .w(unit(96.))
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
                            .disabled(
                                self.rows.is_empty() || input.read(cx).value().trim().is_empty(),
                            )
                            .on_click(
                                cx.listener(|form, _, window, cx| form.save_preset(window, cx)),
                            ),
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
                    .on_click(cx.listener(move |form, _, window, cx| {
                        if form.current(window, cx)
                            && !form.busy(cx)
                            && let Some(index) = form.rows.iter().position(|row| row.id == id)
                        {
                            form.selected = Some(index);
                            form.error = None;
                            cx.notify();
                        }
                    }))
            }));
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
                    .py(unit(12.))
                    .border_b_1()
                    .border_color(rgb(palette::BORDER))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .font_weight(FontWeight::BOLD)
                            .blue_text(TextRole::Title2)
                            .child(self.title.clone()),
                    )
                    .child(
                        button("processors-close", "×")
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
                    .children(chosen.map(|row| row.render(cx)))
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
    }
}

impl Draft {
    fn action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        if !self.current(window, cx) || self.busy(cx) {
            return;
        }
        self.error = None;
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
                    self.preset = None;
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
