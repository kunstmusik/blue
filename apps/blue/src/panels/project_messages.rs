//! A read-only companion to the clearable engine log. One Output belongs
//! to one editor for its entire lifetime, including when floated.
use super::*;
use gpui_kit::base::Selectable;

#[derive(Default)]
pub(super) struct ProjectMessages {
    pub(super) count: usize,
    pub(super) text: SharedString,
    pub(super) visible: bool,
    pub(super) selected: bool,
    scroll: ScrollHandle,
}

impl Output {
    #[cfg(test)]
    pub(crate) fn viewing_project_messages(&self) -> bool {
        self.project.visible
    }

    pub(crate) fn show_project_messages(&mut self, show: bool, cx: &mut Context<Self>) {
        if !self.project.text.is_empty() && self.project.visible != show {
            self.project.visible = show;
            self.project.selected = false;
            cx.notify();
        }
    }

    pub(super) fn message_controls(&self, cx: &Context<Self>) -> Option<Div> {
        if self.project.text.is_empty() {
            return None;
        }
        let tab = |id, label: &'static str, show: bool| {
            let active = self.project.visible == show;
            Button::new(id)
                .debug_selector(move || label.into())
                .ghost()
                .xsmall()
                .blue_label_role(
                    if show {
                        format!("{label} ({})", self.project.count).into()
                    } else {
                        SharedString::from(label)
                    },
                    TextRole::Callout,
                )
                .selected(active)
                .toggled(active)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.focus.focus(window, cx);
                    this.show_project_messages(show, cx);
                }))
        };
        Some(
            div()
                .flex()
                .flex_none()
                .flex_wrap()
                .items_center()
                .gap_1()
                .child(tab("output-engine", "Engine", false))
                .child(tab("output-project", "Project Messages", true))
                .when(self.project.visible, |row| {
                    row.child(
                        Button::new("copy-project-messages")
                            .debug_selector(|| "copy-project-messages".into())
                            .ghost()
                            .xsmall()
                            .blue_label_role("Copy All", TextRole::Callout)
                            .accessibility_label("Copy all project messages")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.focus.focus(window, cx);
                                this.copy_all(cx);
                            })),
                    )
                }),
        )
    }

    pub(super) fn project_log(&self, cx: &Context<Self>) -> impl IntoElement {
        let text = self.project.text.clone();
        div()
            .id("project-messages")
            .debug_selector(|| "project-messages".into())
            .flex_1()
            .min_h_0()
            .track_scroll(&self.project.scroll)
            .overflow_scroll()
            .font_family(cx.theme().mono_font_family.clone())
            .blue_text(TextRole::Body)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.focus.focus(window, cx);
                    if this.project.selected {
                        this.project.selected = false;
                        cx.notify();
                    }
                }),
            )
            .child(
                div()
                    .w_full()
                    .py_2()
                    .text_color(rgb(palette::WARNING))
                    .child(StyledText::new(text.clone()).with_highlights(
                        self.project.selected.then_some((
                            0..text.len(),
                            HighlightStyle {
                                background_color: Some(rgba(palette::SELECTION).into()),
                                ..Default::default()
                            },
                        )),
                    )),
            )
    }
}
