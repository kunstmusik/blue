//! Read-only library entry. Like Electron the breadcrumb stays above the
//! item and code/comments share the workbench's code editor.
use super::Item;
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use gpui_kit::{
    component::input::{Editor, GutterStyle},
    prelude::FluentBuilder,
    *,
};

fn field(label: &str, value: &str) -> Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .flex_1()
        .gap(unit(4.))
        .child(
            div()
                .truncate()
                .blue_text(TextRole::Subheadline)
                .text_color(rgb(palette::MUTED))
                .child(label.to_uppercase()),
        )
        .child(
            div()
                .h(unit(24.))
                .flex()
                .items_center()
                .px(unit(7.))
                .bg(rgb(palette::SIDEBAR))
                .border_1()
                .border_color(rgb(palette::BORDER))
                .rounded(unit(4.))
                .child(div().truncate().child(value.to_owned())),
        )
}

impl Render for Item {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.remount(window, cx);
        if let (Some(content), Some(draft)) = (&self.content, &self.draft) {
            return self.editor_view(content, draft, window, cx);
        }
        let request = self.request;
        let root = div()
            .size_full()
            .flex()
            .flex_col()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .track_focus(&self.focus)
            .text_color(rgb(palette::FOREGROUND))
            .blue_text(TextRole::Body)
            .bg(rgb(palette::BACKGROUND))
            .when(!self.parked.is_empty(), |el| {
                el.child(
                    div()
                        .id("parked-library-draft")
                        .cursor_pointer()
                        .child("Return to unsaved library item")
                        .on_click(cx.listener(move |item, _, window, cx| {
                            if item.request == request {
                                item.show_next_draft(window, cx);
                            }
                        })),
                )
            });
        let Some(content) = &self.content else {
            return root
                .items_center()
                .justify_center()
                .text_color(rgb(palette::MUTED))
                .child("Select a library item to preview.")
                .into_any_element();
        };
        let p = &content.preview;
        let editor = &self.tabs[self.index].1;
        let mut fields = vec![
            ("Name", p.name.as_str()),
            (
                "Type",
                p.object_type.rsplit('.').next().unwrap_or(&p.object_type),
            ),
        ];
        if p.object_type == "UDO" && content.warning.is_none() {
            let value = |name| {
                p.fields
                    .iter()
                    .find(|(label, _)| label == name)
                    .map_or("", |(_, v)| v.as_str())
            };
            fields = vec![
                ("Opcode Name", &p.name),
                ("Style", value("Style")),
                ("Out Types", value("Outputs")),
                ("In Types", value("Inputs")),
            ];
        } else {
            fields.extend(
                p.fields
                    .iter()
                    .map(|(label, value)| (label.as_str(), value.as_str())),
            );
        }
        let details = div()
            .id("library-attributes")
            .flex()
            .flex_col()
            .min_h_0()
            .max_h(relative(0.52))
            .overflow_y_scroll()
            .p(unit(12.))
            .gap(unit(8.))
            .children(fields.chunks(2).map(|pair| {
                div()
                    .flex()
                    .gap(unit(10.))
                    .children(pair.iter().map(|(label, value)| field(label, value)))
            }));
        root.child(
            div()
                .debug_selector(|| "library-breadcrumb".into())
                .h(unit(26.))
                .flex_none()
                .flex()
                .items_center()
                .px(unit(8.))
                .gap(unit(8.))
                .text_color(rgb(palette::MUTED))
                .border_b_1()
                .border_color(rgb(palette::BORDER))
                .child(div().flex_1().truncate().child(content.breadcrumb.clone()))
                .child("Read only"),
        )
        .when_some(content.warning.clone(), |el, message| {
            el.child(
                div()
                    .id("library-diagnostics")
                    .max_h(unit(60.))
                    .overflow_y_scroll()
                    .px(unit(8.))
                    .py(unit(4.))
                    .text_color(rgb(palette::WARNING))
                    .child(message),
            )
        })
        .child(details)
        .child(
            div()
                .flex()
                .flex_none()
                .h(unit(30.))
                .border_b_1()
                .border_color(rgb(palette::BORDER))
                .children(self.tabs.iter().enumerate().map(|(index, (name, _))| {
                    div()
                        .id(("library-tab", index))
                        .px(unit(12.))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .text_color(rgb(palette::MUTED))
                        .when(index == self.index, |tab| {
                            tab.border_b_2()
                                .border_color(rgb(palette::PRIMARY))
                                .text_color(rgb(palette::EMPHASIS))
                        })
                        .hover(|tab| tab.bg(rgb(palette::SURFACE)))
                        .child(*name)
                        .on_click(cx.listener(move |item, _, _, cx| {
                            if index < item.tabs.len() {
                                item.index = index;
                                cx.notify();
                            }
                        }))
                })),
        )
        .child(
            div()
                .debug_selector(|| "library-preview-text".into())
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(
                    Editor::new(editor)
                        .readonly(true)
                        .aria_label("Library item preview")
                        .bordered(false)
                        .h(relative(1.))
                        .gutter_style(GutterStyle::default().with_gap(unit(6.)))
                        .blue_text(TextRole::Body),
                ),
        )
        .into_any_element()
    }
}
