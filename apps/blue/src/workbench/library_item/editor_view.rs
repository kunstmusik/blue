//! Presentation for the active detached library draft.
mod blue_x7;
mod private_view;
use super::{Content, Item, draft::Draft};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use blue_data::project::{ProjectOpcodeStyle, ResourceFieldKey};
use blue_host::libraries::LibraryType;
use gpui_kit::{
    base::{Disableable, Tab, Tabs},
    component::{
        Icon, IconName,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        input::{self, Editor, GutterStyle, Textarea},
        menu::{DropdownMenu, PopupMenuItem},
    },
    prelude::FluentBuilder,
    *,
};

const INPUT_FILL: u32 = 0x0a0f1a;
const EDITOR_FILL: u32 = 0x0d1524;

impl Item {
    fn editor_action_current(
        &self,
        request: u64,
        generation: Option<u32>,
        window: &Window,
    ) -> bool {
        self.request == request
            && !self.busy
            && self.draft.as_ref().is_some_and(|draft| {
                draft.host == window.window_handle() && draft.generation() == generation
            })
    }

    pub(super) fn discard_failed_reload(
        &mut self,
        request: u64,
        generation: Option<u32>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor_action_current(request, generation, window)
            && self.reload_failed
            && self.draft.as_ref().is_some_and(|d| !d.composing(cx))
        {
            self.clear(cx);
        }
    }

    pub(super) fn editor_view(
        &self,
        content: &Content,
        draft: &Draft,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let xml = self
            .tabs
            .last()
            .filter(|(label, _)| *label == "XML")
            .map(|(_, editor)| editor);
        let request = self.request;
        let lock_actions = self.busy || draft.composing(cx);
        let generation = draft.generation();
        let roll = draft.roll.is_some();
        let score = draft.kind == LibraryType::SoundObject
            && content.preview.object_type == "blue.soundObject.GenericScore";
        let structured = score || draft.structured();
        let source_index = draft.source_index();
        let testable = self.library_test_source().is_some();
        let mut tabs = roll
            .then_some(("piano-roll", "Notes"))
            .into_iter()
            .chain(draft.knobs.as_ref().map(|_| ("interface", "Interface")))
            .chain(
                draft
                    .long
                    .iter()
                    .map(|(key, _)| (field_id(*key), tab_label(content, draft.kind, *key))),
            )
            .chain(draft.private.as_ref().map(|_| ("udo", "UDO")))
            .chain(xml.map(|_| ("xml", "XML")))
            .enumerate()
            .collect::<Vec<_>>();
        // Match the effect editor's Code, UDO, Comments order. Keep the draft's
        // field indices unchanged so parking and save restore the same editor.
        if draft.kind == LibraryType::Effect
            && let Some(comments) = tabs.iter().position(|(_, (id, _))| *id == "comments")
            && let Some(udo) = tabs.iter().position(|(_, (id, _))| *id == "udo")
        {
            tabs.swap(comments, udo);
        }
        let source = source_index
            .and_then(|index| draft.long.get(index))
            .map(|(key, editor)| {
                (
                    field_id(*key),
                    tab_label(content, draft.kind, *key),
                    editor,
                    false,
                )
            })
            .or_else(|| {
                xml.filter(|_| {
                    source_index == Some(draft.long.len() + usize::from(draft.private.is_some()))
                })
                .map(|editor| ("xml", "XML", editor, true))
            });
        let text = div()
            .debug_selector(|| "library-preview-text".into())
            .flex()
            .flex_1()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .bg(rgb(palette::SIDEBAR))
            .child(
                Tabs::new("library-item-editor-tabs")
                    .flex()
                    .flex_none()
                    .flex_wrap()
                    .px(unit(8.))
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .children(tabs.into_iter().map(|(index, (id, label))| {
                        let active = index == draft.index;
                        Tab::new(("library-item-editor-tab", index))
                            .debug_selector(move || format!("library-item-tab-{id}"))
                            .accessibility_label(label)
                            .selected(active)
                            .disabled(lock_actions)
                            .relative()
                            .h(unit(34.))
                            .flex_none()
                            .px(unit(12.))
                            .text_color(rgb(if active {
                                palette::BRIGHT
                            } else {
                                palette::MUTED
                            }))
                            .cursor_pointer()
                            .hover(|tab| tab.text_color(rgb(palette::BRIGHT)))
                            .focus_visible(|tab| tab.bg(rgb(palette::BUTTON)))
                            .child(crate::style::tab_label(label))
                            .when(active, |tab| {
                                tab.child(
                                    div()
                                        .absolute()
                                        .left_0()
                                        .right_0()
                                        .bottom_0()
                                        .h(unit(2.))
                                        .bg(rgb(palette::PRIMARY)),
                                )
                            })
                            .on_mouse_down(MouseButton::Left, |_, window, _| {
                                window.prevent_default();
                            })
                            .on_click(cx.listener(move |item, _, window, cx| {
                                if item.editor_action_current(request, generation, window) {
                                    item.select_tab(index, window, cx);
                                }
                            }))
                    })),
            )
            .when_some(
                draft
                    .private
                    .as_ref()
                    .filter(|_| source_index == Some(draft.long.len())),
                |body, private| {
                    body.child(self.private_view(draft.kind, private, lock_actions, cx))
                },
            )
            .when(draft.index == 0 && draft.knobs.is_some(), |body| {
                body.child(
                    div()
                        .flex_none()
                        .px(unit(8.))
                        .py(unit(4.))
                        .blue_text(TextRole::Callout)
                        .text_color(rgb(palette::MUTED))
                        // The canvas is hidden while busy. Keep its focus
                        // inside the editor, including a read-only Interface.
                        .track_focus(&if lock_actions {
                            self.surface_focus(window, cx)
                                .unwrap_or_else(|| self.focus.clone())
                        } else {
                            self.focus.clone()
                        })
                        .child(if self.busy {
                            "Working…"
                        } else {
                            "Edit manual knobs here. Other controls are read only."
                        }),
                )
                .when_some(
                    self.knob_editor().filter(|_| !lock_actions),
                    |body, editor| body.child(editor),
                )
            })
            .when_some(self.roll_editor(), |body, editor| {
                body.child(
                    div()
                        .debug_selector(|| "library-editor-piano-roll".into())
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .overflow_hidden()
                        .child(editor),
                )
            })
            .when(
                draft.kind == LibraryType::SoundObject
                    && source_index
                        .and_then(|index| draft.long.get(index))
                        .is_some_and(|(key, _)| *key == ResourceFieldKey::Code),
                |body| body.child(self.sound_source_controls(draft, window, cx)),
            )
            .when_some(source, |body, (id, label, editor, readonly)| {
                body.child(
                    div()
                        .debug_selector(move || format!("library-editor-{id}"))
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .overflow_hidden()
                        .when(testable, |el| {
                            el.on_key_down(cx.listener(
                                move |item, event: &KeyDownEvent, window, cx| {
                                    if crate::workbench::sound_object_editor::test_shortcut(
                                        &event.keystroke,
                                    ) {
                                        cx.stop_propagation();
                                        if !event.is_held {
                                            item.start_library_test(request, window, cx);
                                        }
                                    }
                                },
                            ))
                        })
                        .bg(rgb(EDITOR_FILL))
                        .rounded(unit(8.))
                        .border_1()
                        .border_color(rgb(palette::SURFACE_EDGE))
                        .when(draft.kind == LibraryType::Instrument, |editor| {
                            editor.m(unit(12.))
                        })
                        .child(
                            Editor::new(editor)
                                .aria_label(label)
                                .readonly(readonly || self.busy)
                                .appearance(false)
                                .bordered(false)
                                .h(relative(1.))
                                .w_full()
                                .blue_text(TextRole::Body)
                                .bg(rgb(EDITOR_FILL))
                                .gutter_style(GutterStyle::default().with_gap(unit(12.))),
                        ),
                )
            });

        let diagnostics = || {
            self.notice
                .iter()
                .chain(content.warning.iter())
                .enumerate()
                .map(|(index, message)| {
                    div()
                        .id(("library-editor-diagnostic", index))
                        .role(Role::Status)
                        .flex_none()
                        .max_h(unit(64.))
                        .overflow_y_scroll()
                        .px(unit(8.))
                        .py(unit(4.))
                        .text_color(rgb(palette::WARNING))
                        .child(message.clone())
                })
        };
        let body = if draft.kind == LibraryType::SoundObject {
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .min_w_0()
                // Preserve both columns, the Test row and the Notes grid when
                // the library shares the center with a wide side dock.
                .when(roll || score, |body| {
                    body.min_w(unit(360.)).min_h(unit(224.))
                })
                .child(self.editor_fields_view(draft, window, cx))
                .child(text)
        } else {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .min_w_0()
                // Keep a usable declaration table and editor at high zoom.
                .when(draft.private.is_some(), |body| {
                    body.min_w(unit(432.)).min_h(unit(340.))
                })
                .when(draft.automated_voice_fields.is_some(), |body| {
                    body.min_w(unit(230.)).min_h(unit(364.))
                })
                .child(self.editor_fields_view(draft, window, cx))
                .when_some(draft.automated_voice_fields.as_ref(), |body, automated| {
                    // Reserve the field positions while correcting a value.
                    // Inserting a message above a scrolled field can move
                    // the still-focused control out of the viewport.
                    body.child(self.voice_fields(draft, automated, window, cx))
                        .children(diagnostics())
                })
                .child(text)
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .id(("library-editor-viewport", request))
            .debug_selector(|| "library-editor-viewport".into())
            .when(structured, |viewport| {
                viewport.overflow_scroll().track_scroll(&draft.viewport)
            })
            .when(draft.automated_voice_fields.is_some(), |viewport| {
                viewport.track_focus(&self.focus)
            })
            .child(
                div()
                    .debug_selector(|| "library-breadcrumb".into())
                    .flex_none()
                    .h(unit(24.))
                    .flex()
                    .items_center()
                    .px(unit(8.))
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .text_color(rgb(palette::MUTED))
                    .child(div().truncate().child(content.breadcrumb.clone())),
            )
            .child(self.editor_toolbar(self.dirty(cx), lock_actions, cx))
            .when(draft.automated_voice_fields.is_none(), |root| {
                root.children(diagnostics())
            })
            // Focused inputs and Piano Rolls handle their own history first.
            // Only a project definition can fall back to project history.
            .when(content.user_id().is_some(), |root| {
                root.on_action(|_: &input::Undo, _, cx| cx.stop_propagation())
                    .on_action(|_: &input::Redo, _, cx| cx.stop_propagation())
                    .on_action(|_: &crate::UndoProject, _, cx| cx.stop_propagation())
                    .on_action(|_: &crate::RedoProject, _, cx| cx.stop_propagation())
            })
            .when(structured, |root| {
                root.on_action(
                    cx.listener(move |item, _: &crate::SaveProject, window, cx| {
                        if item.editor_action_current(request, generation, window) {
                            if item.knob_editor().is_some_and(|editor| {
                                editor.update(cx, |editor, cx| editor.cancel(cx))
                            }) || item.roll_editor().is_some_and(|editor| {
                                editor.update(cx, |editor, cx| editor.cancel(cx))
                            }) {
                                return;
                            }
                            if item.dirty(cx) {
                                item.save(window, cx);
                            } else if item
                                .content
                                .as_ref()
                                .and_then(super::Content::user_id)
                                .is_none()
                            {
                                cx.propagate();
                            }
                        }
                    }),
                )
            })
            .child(body)
            .into_any_element()
    }

    fn editor_toolbar(&self, dirty: bool, locked: bool, cx: &Context<Self>) -> Div {
        let request = self.request;
        let generation = self.draft.as_ref().and_then(Draft::generation);
        let conflict = self.has_library_conflict();
        let status = if self.busy {
            "Working…"
        } else if conflict {
            "Conflict — reload or preserve your draft"
        } else if dirty {
            "Unsaved changes"
        } else {
            "Saved"
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .h(unit(34.))
            .gap(unit(8.))
            .px(unit(8.))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE))
            .child(
                toolbar_button("library-save", "Save", locked || !dirty || conflict).on_click(
                    cx.listener(move |item, _, window, cx| {
                        if item.editor_action_current(request, generation, window) {
                            item.save(window, cx);
                        }
                    }),
                ),
            )
            .child(
                toolbar_button("library-revert", "Revert", locked || !dirty || conflict).on_click(
                    cx.listener(move |item, _, window, cx| {
                        if item.editor_action_current(request, generation, window) {
                            item.revert(window, cx);
                        }
                    }),
                ),
            )
            .when(conflict, |bar| {
                bar.child(
                    toolbar_button("library-resolve-conflict", "Resolve conflict", locked)
                        .on_click(cx.listener(move |item, _, window, cx| {
                            if item.editor_action_current(request, generation, window) {
                                item.show_library_conflict(window, cx);
                            }
                        })),
                )
            })
            .child(
                div()
                    .id("library-status")
                    .role(Role::Status)
                    .debug_selector(|| "library-item-status".into())
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .blue_text(TextRole::Callout)
                    .text_color(rgb(palette::MUTED))
                    .child(status),
            )
            .when(self.reload_failed && dirty, |bar| {
                bar.child(
                    toolbar_button("library-discard", "Discard Draft", locked).on_click(
                        cx.listener(move |item, _, window, cx| {
                            item.discard_failed_reload(request, generation, window, cx);
                        }),
                    ),
                )
            })
            .when(!self.parked.is_empty(), |bar| {
                bar.child(
                    toolbar_button("library-next-draft", "Next Draft", locked).on_click(
                        cx.listener(move |item, _, window, cx| {
                            if item.editor_action_current(request, generation, window) {
                                item.show_next_draft(window, cx);
                            }
                        }),
                    ),
                )
            })
    }

    fn editor_fields_view(&self, draft: &Draft, window: &Window, cx: &Context<Self>) -> AnyElement {
        use ResourceFieldKey as Key;

        let field = |key, label| input(draft, key, label, self.busy, window, cx);
        let behavior = draft.short_value(Key::SoundBehavior, cx);
        let header = div()
            .flex()
            .flex_none()
            .gap(unit(12.))
            .px(unit(12.))
            .py(unit(8.))
            .bg(rgb(palette::SIDEBAR))
            .border_b_1()
            .border_color(rgb(palette::SURFACE_EDGE));
        match draft.kind {
            LibraryType::Instrument => header
                .items_center()
                .child(label("Name"))
                .when_some(field(Key::Name, "Instrument name"), |header, input| {
                    header.child(input.flex_1())
                })
                .into_any_element(),
            LibraryType::Effect => header
                .flex_wrap()
                .items_center()
                .when_some(field(Key::Name, "Effect name"), |header, input| {
                    header.child(input.flex_1().min_w(unit(90.)))
                })
                .children(
                    [
                        (Key::EffectInputs, "In", "Input channels", 56.),
                        (Key::EffectOutputs, "Out", "Output channels", 56.),
                        (Key::EffectStyle, "Style", "Style (CLASSIC or MODERN)", 75.),
                    ]
                    .into_iter()
                    .filter_map(|(key, caption, name, width)| {
                        Some(
                            div()
                                .flex()
                                .items_center()
                                .gap(unit(4.))
                                .child(label(caption))
                                .child(field(key, name)?.w(unit(width))),
                        )
                    }),
                )
                .into_any_element(),
            LibraryType::Udo => {
                let inputs = if draft.udo_style == Some(ProjectOpcodeStyle::Modern) {
                    "Input Arguments"
                } else {
                    "In Types"
                };
                header
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .min_w_0()
                            .gap(unit(12.))
                            .children(labeled_input(
                                "Opcode Name",
                                field(Key::Name, "Opcode Name"),
                            ))
                            .when_some(draft.udo_style, |row, style| {
                                row.child(
                                    div()
                                        .w(unit(128.))
                                        .max_w(relative(0.36))
                                        .flex()
                                        .flex_col()
                                        .gap(unit(4.))
                                        .child(label("STYLE"))
                                        .child(self.udo_style_control(style, draft, cx)),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .min_w_0()
                            .gap(unit(12.))
                            .children(labeled_input(
                                "Out Types",
                                field(Key::UdoOutputs, "Out Types"),
                            ))
                            .children(labeled_input(inputs, field(Key::UdoInputs, inputs))),
                    )
                    .into_any_element()
            }
            LibraryType::SoundObject => div()
                .id("library-score-properties")
                .debug_selector(|| "library-score-properties".into())
                .flex()
                .flex_col()
                .flex_none()
                .w(unit(260.))
                .max_w(relative(0.46))
                .min_h_0()
                .px(unit(12.))
                .py(unit(12.))
                .gap(unit(12.))
                .overflow_y_scroll()
                .border_r_1()
                .border_color(rgb(palette::SURFACE_EDGE))
                .children(
                    [
                        Key::Name,
                        Key::SoundStart,
                        Key::SoundDuration,
                        Key::SoundColor,
                    ]
                    .into_iter()
                    .filter_map(|key| {
                        field(key, key.label())
                            .map(|value| property_row(key.label(), value.flex_1()))
                    }),
                )
                .when_some(behavior.as_deref(), |properties, behavior| {
                    properties.child(property_row(
                        Key::SoundBehavior.label(),
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.sound_behavior_control(behavior, draft, cx)),
                    ))
                })
                .when(
                    matches!(behavior.as_deref(), Some("Repeat" | "Repeat (Classic)")),
                    |properties| {
                        properties.children(
                            field(Key::SoundRepeat, Key::SoundRepeat.label()).map(|value| {
                                property_row(Key::SoundRepeat.label(), value.flex_1())
                            }),
                        )
                    },
                )
                .into_any_element(),
        }
    }

    fn sound_source_controls(&self, draft: &Draft, window: &Window, cx: &Context<Self>) -> Div {
        use ResourceFieldKey as Key;
        let request = self.request;
        let read_only = self.busy || draft.composing(cx);
        div()
            .flex()
            .flex_col()
            .gap(unit(8.))
            .children(
                [
                    Key::AudioFilePath,
                    Key::ExternalCommand,
                    Key::ExternalSyntax,
                ]
                .into_iter()
                .filter_map(|key| {
                    input(draft, key, key.label(), self.busy, window, cx).map(|field| {
                        property_row(key.label(), field.flex_1())
                            .px(unit(12.))
                            .pt(unit(8.))
                    })
                }),
            )
            .when_some(self.library_test_source(), |control, model| {
                let pending = self.score_test.ticket();
                control.child(
                    div()
                        .flex()
                        .justify_end()
                        .px(unit(8.))
                        .py(unit(4.))
                        .border_b_1()
                        .border_color(rgb(palette::SURFACE_EDGE))
                        .child(
                            crate::workbench::score_preview::test_action(
                                "library-score-test",
                                &model.id,
                                model.revision,
                                pending.is_some(),
                            )
                            .disabled(read_only)
                            .on_click(cx.listener(
                                move |item, _, window, cx| {
                                    if item.editor_action_current(request, None, window) {
                                        if let Some(ticket) = &pending {
                                            item.cancel_library_ticket(ticket, cx);
                                        } else {
                                            item.start_library_test(request, window, cx);
                                        }
                                    }
                                },
                            )),
                        ),
                )
            })
            .when_some(draft.process_on_load, |control, checked| {
                control.child(
                    Checkbox::new("library-process-on-load")
                        .debug_selector(|| "library-process-on-load".into())
                        .blue_label(Key::ProcessOnLoad.label())
                        .checked(checked)
                        .disabled(read_only)
                        .mx(unit(12.))
                        .mt(unit(8.))
                        .on_click(cx.listener(move |item, checked, window, cx| {
                            if item.request != request || item.busy {
                                return;
                            }
                            if let Some(draft) = item.draft.as_mut()
                                && draft.host == window.window_handle()
                                && !draft.composing(cx)
                                && draft.process_on_load.is_some()
                            {
                                draft.process_on_load = Some(*checked);
                                cx.notify();
                            }
                        })),
                )
            })
    }

    pub(super) fn choose_sound_behavior(
        &mut self,
        request: u64,
        choice: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.request != request || self.busy {
            return;
        }
        if let Some(draft) = self.draft.as_ref()
            && draft.host == window.window_handle()
            && !draft.composing(cx)
            && let Some((_, field)) = draft
                .short
                .iter()
                .find(|(key, _)| *key == ResourceFieldKey::SoundBehavior)
            && field.read(cx).value().as_ref() != choice
        {
            // set_value does not emit Change. Retire the preview even if
            // the next choice restores the same time behavior.
            field.update(cx, |field, cx| {
                field.set_value(choice.to_owned(), window, cx)
            });
            self.cancel_library_test(cx);
            cx.notify();
        }
    }

    fn sound_behavior_control(
        &self,
        current: &str,
        draft: &Draft,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        let item = cx.weak_entity();
        let request = self.request;
        let current = current.to_owned();
        choice_button(
            "library-sound-behavior",
            current.clone(),
            self.busy || draft.composing(cx),
        )
        .w_full()
        .bg(rgb(INPUT_FILL))
        .accessibility_label(format!("Time Behavior, {current}"))
        .child(Icon::new(IconName::ChevronDown).size(unit(14.)))
        .dropdown_menu(move |menu, popup_window, _| {
            let menu = crate::menus::bounded_popup(menu, popup_window);
            ["Scale", "Repeat", "Repeat (Classic)", "None"]
                .into_iter()
                .fold(menu, |menu, choice| {
                    let item = item.clone();
                    menu.item(
                        crate::style::popup::item(choice)
                            .checked(current == choice)
                            .on_click(move |_, window, cx| {
                                _ = item.update(cx, |item, cx| {
                                    item.choose_sound_behavior(request, choice, window, cx);
                                });
                            }),
                    )
                })
        })
    }

    fn udo_style_control(
        &self,
        current: ProjectOpcodeStyle,
        draft: &Draft,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<> {
        use ProjectOpcodeStyle::{Classic, Modern};

        let item = cx.weak_entity();
        let request = self.request;
        let caption = match current {
            Classic => "Classic",
            Modern => "Modern",
        };
        choice_button(
            "library-udo-style",
            caption,
            self.busy || draft.composing(cx),
        )
        .w_full()
        .bg(rgb(INPUT_FILL))
        .accessibility_label(format!("Style, {caption}"))
        .child(Icon::new(IconName::ChevronDown).size(unit(14.)))
        .dropdown_menu(move |menu, popup_window, _| {
            let menu = crate::menus::bounded_popup(menu, popup_window);
            [
                (Classic, "Classic", "library-udo-classic"),
                (Modern, "Modern", "library-udo-modern"),
            ]
            .into_iter()
            .fold(menu, |menu, (style, label, selector)| {
                let item = item.clone();
                menu.item(
                    PopupMenuItem::element(move |_, _| {
                        crate::style::popup::label(label).debug_selector(move || selector.into())
                    })
                    .accessibility_label(label)
                    .checked(current == style)
                    .on_click(move |_, window, cx| {
                        let _ = item.update(cx, |item, cx| {
                            item.convert_udo_style(request, style, window, cx);
                        });
                    }),
                )
            })
        })
    }
}

fn toolbar_button(id: &'static str, caption: impl Into<SharedString>, disabled: bool) -> Button {
    field_button(id, caption.into(), disabled, TextRole::Callout)
}

fn choice_button(id: &'static str, caption: impl Into<SharedString>, disabled: bool) -> Button {
    field_button(id, caption.into(), disabled, TextRole::Body)
}

fn field_button(id: &'static str, caption: SharedString, disabled: bool, role: TextRole) -> Button {
    Button::new(id)
        .debug_selector(move || id.into())
        .ghost()
        .compact()
        .h(unit(26.))
        .px(unit(8.))
        .py_0()
        .border_1()
        .border_color(rgb(palette::SURFACE_EDGE))
        .blue_text(role)
        .font_weight(FontWeight::NORMAL)
        .blue_label_role(caption, role)
        .disabled(disabled)
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

fn input(
    draft: &Draft,
    key: ResourceFieldKey,
    name: &'static str,
    readonly: bool,
    window: &Window,
    cx: &App,
) -> Option<Div> {
    let (_, state) = draft.short.iter().find(|(field, _)| *field == key)?;
    let id = field_id(key);
    Some(
        input_chrome(state.focus_handle(cx).is_focused(window))
            .debug_selector(move || format!("library-editor-{id}"))
            .child(
                Textarea::new(state)
                    .h(relative(1.))
                    .w_full()
                    .readonly(readonly)
                    .appearance(false)
                    .bordered(false)
                    .aria_label(name)
                    .blue_text(TextRole::Body),
            ),
    )
}

fn input_chrome(focused: bool) -> Div {
    div()
        .flex()
        .items_center()
        .h(unit(26.))
        .min_w_0()
        .px(unit(6.))
        .overflow_hidden()
        .bg(rgb(INPUT_FILL))
        .rounded(unit(4.))
        .border_1()
        .border_color(rgb(if focused {
            palette::FOCUS
        } else {
            palette::SURFACE_EDGE
        }))
}

fn label(text: &str) -> Div {
    div()
        .blue_text(TextRole::Callout)
        .text_color(rgb(palette::MUTED))
        .child(text.to_owned())
}

fn labeled_input(caption: &'static str, input: Option<Div>) -> Option<Div> {
    Some(
        div()
            .flex()
            .flex_1()
            .flex_col()
            .min_w_0()
            .gap(unit(4.))
            .child(label(&caption.to_uppercase()))
            .child(input?),
    )
}

fn property_row(caption: &str, value: Div) -> Div {
    div()
        .flex()
        .items_center()
        .gap(unit(8.))
        .min_w_0()
        .child(label(caption).w(relative(0.45)).text_right())
        .child(value)
}

fn tab_label(content: &Content, kind: LibraryType, key: ResourceFieldKey) -> &'static str {
    match (kind, key) {
        (LibraryType::Instrument, ResourceFieldKey::Code) => "Instrument",
        (LibraryType::SoundObject, ResourceFieldKey::Code) => {
            match content.preview.object_type.rsplit('.').next() {
                Some("PythonObject") => "Python",
                Some("JavaScriptObject") => "JavaScript",
                Some("ClojureObject") => "Clojure",
                Some("AudioFile") => "Csound Post Code",
                Some("External") => "Text",
                _ => "Score",
            }
        }
        _ => key.label(),
    }
}

fn field_id(key: ResourceFieldKey) -> &'static str {
    match key {
        ResourceFieldKey::Name => "name",
        ResourceFieldKey::BlueX7Algorithm => "blue-x7-algorithm",
        ResourceFieldKey::BlueX7Feedback => "blue-x7-feedback",
        ResourceFieldKey::BlueX7Transpose => "blue-x7-transpose",
        ResourceFieldKey::Code => "code",
        ResourceFieldKey::Comments => "comments",
        ResourceFieldKey::GlobalOrc => "global-orc",
        ResourceFieldKey::GlobalSco => "global-sco",
        ResourceFieldKey::AlwaysOnCode => "always-on-code",
        ResourceFieldKey::UdoStyle => "udo-style",
        ResourceFieldKey::UdoInputs => "udo-inputs",
        ResourceFieldKey::UdoOutputs => "udo-outputs",
        ResourceFieldKey::EffectInputs => "effect-inputs",
        ResourceFieldKey::EffectOutputs => "effect-outputs",
        ResourceFieldKey::EffectStyle => "effect-style",
        ResourceFieldKey::SoundStart => "start-time",
        ResourceFieldKey::SoundDuration => "duration",
        ResourceFieldKey::SoundColor => "color",
        ResourceFieldKey::SoundBehavior => "time-behavior",
        ResourceFieldKey::SoundRepeat => "repeat-point",
        ResourceFieldKey::AudioFilePath => "audio-file",
        ResourceFieldKey::ExternalCommand => "command-line",
        ResourceFieldKey::ExternalSyntax => "syntax",
        ResourceFieldKey::ProcessOnLoad => "process-on-load",
    }
}
