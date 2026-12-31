//! Read-only declarations in Electron column order. Body and comments
//! have separate editor histories even for identical declarations.
use super::*;
use crate::workbench::library_item::draft::{Private, style_value};

impl Item {
    fn select_private(
        &mut self,
        request: u64,
        index: usize,
        field: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.editor_action_current(request, None, window) {
            return;
        }
        let Some(draft) = self.draft.as_mut() else {
            return;
        };
        if draft.source_index() != Some(draft.long.len()) || draft.composing(cx) {
            return;
        }
        let Some(private) = &mut draft.private else {
            return;
        };
        if index >= private.rows.len() {
            return;
        }
        private.selected = index;
        private.scroll.scroll_to_item(index);
        if let Some(comments) = field {
            private.comments = comments;
            if let Some(editor) = private.editor() {
                window.focus(&editor.focus_handle(cx), cx);
            }
        } else {
            window.focus(&self.focus, cx);
        }
        self.invalidate();
        cx.notify();
    }

    pub(super) fn private_view(
        &self,
        kind: LibraryType,
        private: &Private,
        locked: bool,
        cx: &Context<Self>,
    ) -> Div {
        let (table_label, empty) = match kind {
            LibraryType::Effect => ("Effect UDOs", "This effect has no private UDOs."),
            _ => ("Instrument UDOs", "This instrument has no private UDOs."),
        };
        let request = self.request;
        let selected = private.selected;
        let comments = private.comments;
        let count = private.rows.len();
        let cell = |index: usize, text: String| {
            div()
                .w(relative([0.27, 0.20, 0.18, 0.35][index]))
                .min_w_0()
                .px(unit(8.))
                .whitespace_normal()
                .child(text)
        };
        let table = div()
            .id("library-private-rows")
            .role(Role::Table)
            .aria_label(table_label)
            .track_focus(&self.focus)
            .tab_index(0)
            .focus_visible(|style| style.border_color(rgb(palette::FOCUS)))
            .border_1()
            .border_color(rgb(palette::CONTROL_EDGE))
            .max_h(relative(0.35))
            .min_h_0()
            .bg(rgb(INPUT_FILL))
            .overflow_y_scroll()
            .track_scroll(&private.scroll)
            .on_key_down(cx.listener(move |item, event: &KeyDownEvent, window, cx| {
                if locked || event.keystroke.modifiers != Modifiers::default() || count == 0 {
                    return;
                }
                let (index, field) = match event.keystroke.key.as_str() {
                    "up" => (selected.saturating_sub(1), None),
                    "down" => ((selected + 1).min(count - 1), None),
                    "home" => (0, None),
                    "end" => (count - 1, None),
                    "enter" => (selected, Some(comments)),
                    _ => return,
                };
                cx.stop_propagation();
                item.select_private(request, index, field, window, cx);
            }))
            .children(private.rows.iter().enumerate().map(|(index, row)| {
                let d = row.target.definition();
                let style = style_value(d.style);
                div()
                    .id(("library-private-row", index))
                    .debug_selector(move || format!("library-private-row-{index}"))
                    .role(Role::Row)
                    .aria_selected(index == selected)
                    .aria_label(format!(
                        "{}. {}, {style}, {}, {}",
                        index + 1,
                        d.name,
                        d.out_types,
                        d.inputs
                    ))
                    .flex()
                    .items_center()
                    .min_h(unit(32.))
                    .py(unit(4.))
                    .border_b_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .blue_text(TextRole::Body)
                    .when_else(
                        index == selected,
                        |r| r.bg(rgb(palette::SELECTED_TAB)),
                        |r| r.hover(|s| s.bg(rgb(palette::BUTTON))),
                    )
                    .child(cell(0, d.name.clone()))
                    .child(
                        cell(1, style.into())
                            .blue_text(TextRole::Callout)
                            .text_color(rgb(palette::PRIMARY)),
                    )
                    .child(cell(2, d.out_types.clone()))
                    .child(cell(3, d.inputs.clone()))
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .when(!locked, |r| {
                        r.cursor_pointer()
                            .on_click(cx.listener(move |item, _, window, cx| {
                                item.select_private(request, index, None, window, cx);
                            }))
                    })
            }));
        let body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(unit(32.))
                    .blue_text(TextRole::Headline)
                    .text_color(rgb(palette::BRIGHT))
                    .children(
                        ["Name", "Style", "Out Types", "In Types / Input Args"]
                            .into_iter()
                            .enumerate()
                            .map(|(i, label)| cell(i, label.into())),
                    ),
            )
            .child(table);
        let Some(editor) = private.editor() else {
            return body.child(
                div()
                    .debug_selector(|| "library-private-empty".into())
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .blue_text(TextRole::Callout)
                    .text_color(rgb(palette::MUTED))
                    .child(empty),
            );
        };
        let tabs = Tabs::new("library-private-tabs")
            .flex()
            .flex_none()
            .children(
                [
                    (false, "Code", "library-private-tab-code"),
                    (true, "Comments", "library-private-tab-comments"),
                ]
                .into_iter()
                .map(|(field, label, selector)| {
                    Tab::new(selector)
                        .debug_selector(move || selector.into())
                        .accessibility_label(label)
                        .selected(field == comments)
                        .disabled(locked)
                        .h(unit(32.))
                        .px(unit(12.))
                        .cursor_pointer()
                        .focus_visible(|s| s.bg(rgb(palette::BUTTON)))
                        .text_color(rgb(if field == comments {
                            palette::BRIGHT
                        } else {
                            palette::MUTED
                        }))
                        .when(field == comments, |tab| {
                            tab.border_b_2().border_color(rgb(palette::PRIMARY))
                        })
                        .child(crate::style::tab_label(label))
                        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                        .on_click(cx.listener(move |item, _, window, cx| {
                            item.select_private(request, selected, Some(field), window, cx);
                        }))
                }),
            );
        let readonly = private.rows[selected].readonly.as_ref();
        body.child(tabs)
            .when_some(readonly, |body, reason| {
                body.child(
                    div()
                        .id("library-private-readonly")
                        .role(Role::Status)
                        .debug_selector(|| "library-private-readonly".into())
                        .flex_none()
                        .max_h(unit(48.))
                        .overflow_y_scroll()
                        .px(unit(8.))
                        .py(unit(4.))
                        .blue_text(TextRole::Callout)
                        .text_color(rgb(palette::WARNING))
                        .child(reason.clone()),
                )
            })
            .child(
                div()
                    .debug_selector(move || {
                        if comments {
                            "library-private-comments".into()
                        } else {
                            "library-private-code".into()
                        }
                    })
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .overflow_hidden()
                    .bg(rgb(EDITOR_FILL))
                    .border_1()
                    .border_color(rgb(palette::SURFACE_EDGE))
                    .child(
                        Editor::new(editor)
                            .aria_label(if comments { "UDO comments" } else { "UDO code" })
                            .readonly(self.busy || readonly.is_some())
                            .appearance(false)
                            .bordered(false)
                            .h(relative(1.))
                            .w_full()
                            .blue_text(TextRole::Body)
                            .bg(rgb(EDITOR_FILL))
                            .gutter_style(GutterStyle::default().with_gap(unit(12.))),
                    ),
            )
    }
}
