use super::{Capture, Editor, exchange::Load};
use crate::style::{BlueTypography, TextRole};
use crate::style::{palette, unit};
use crate::workbench::csound_tools::button;
use gpui_kit::{
    assets::IconName,
    base::Disableable,
    component::{
        Icon,
        button::{Button, ButtonVariants},
        input::{Editor as CodeInput, Input},
        select::Select,
    },
    prelude::FluentBuilder,
    *,
};

impl Editor {
    pub(in crate::workbench::code_repository) fn capture_view(
        &self,
        capture: &Capture,
        cx: &Context<Self>,
    ) -> Div {
        let ready = self.baseline.is_some();
        let publishing = self.publication_pending();
        let title = div()
            .flex()
            .items_center()
            .justify_between()
            .flex_none()
            .gap(unit(8.))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .blue_text(TextRole::Title2)
                    .child("Add to Code Repository"),
            )
            .child(
                Button::new("code-repository-capture-close")
                    .ghost()
                    .icon(Icon::new(IconName::X).size(unit(16.)))
                    .accessibility_label("Close Add to Code Repository")
                    .disabled(publishing)
                    .on_click(cx.listener(|editor, _, window, cx| editor.dismiss(window, cx))),
            );

        let fields = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(unit(8.))
            .when(ready, |body| {
                body.child(
                    field("Name").child(
                        Input::new(&capture.name)
                            .aria_label("Snippet name")
                            .readonly(self.pending)
                            .blue_text(TextRole::Body),
                    ),
                )
                .child(
                    field("Destination Group").child(
                        div()
                            .h(unit(32.))
                            .debug_selector(|| "code-repository-capture-group".into())
                            .child(
                                Select::new(&capture.groups)
                                    .id("code-repository-capture-group-select")
                                    .blue_text(TextRole::Body)
                                    .accessibility_label("Destination Group")
                                    .placeholder("Choose a group")
                                    .disabled(
                                        self.pending
                                            || capture.published.as_ref().is_some_and(
                                                |published| {
                                                    capture.destination(cx).as_deref()
                                                        == Some(published.group.as_str())
                                                },
                                            ),
                                    ),
                            ),
                    ),
                )
            })
            .when_some(self.code.as_ref().filter(|_| ready), |body, code| {
                body.child(
                    field("ORC Code").flex_1().min_h_0().child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .overflow_hidden()
                            .rounded(unit(4.))
                            .border_1()
                            .border_color(rgb(palette::SURFACE_EDGE))
                            .child(
                                CodeInput::new(code)
                                    .aria_label("Code Repository snippet ORC code")
                                    .readonly(self.pending)
                                    .appearance(false)
                                    .bordered(false)
                                    .h(relative(1.))
                                    .blue_text(TextRole::Body)
                                    .bg(rgb(palette::CODE_BACKGROUND)),
                            ),
                    ),
                )
            })
            .when(!ready && !self.pending, |body| {
                body.child(
                    div()
                        .text_color(rgb(palette::MUTED))
                        .child("The Code Repository is unavailable. Retry to add this selection."),
                )
            });
        let footer = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .justify_end()
            .gap(unit(8.))
            .child(
                button(
                    "code-repository-capture-cancel",
                    if ready { "Cancel" } else { "Close" },
                    false,
                    cx,
                )
                .disabled(publishing)
                .on_click(cx.listener(|editor, _, window, cx| editor.dismiss(window, cx))),
            )
            .when(!ready && !self.pending, |bar| {
                bar.child(
                    button("code-repository-capture-retry", "Retry", true, cx).on_click(
                        cx.listener(|editor, _, window, cx| {
                            editor.load(Load::Retry, window, cx);
                        }),
                    ),
                )
            })
            .when(self.recovery.is_some() && ready, |bar| {
                bar.child(
                    button("code-repository-capture-reload", "Reload Groups", false, cx)
                        .disabled(self.pending || self.composing(cx))
                        .on_click(cx.listener(|editor, _, window, cx| {
                            editor.load(Load::Refresh, window, cx);
                        })),
                )
            })
            .when(ready, |bar| {
                let updating = capture.published.is_some();
                bar.child(
                    button(
                        "code-repository-capture-add",
                        match (self.saving(), updating) {
                            (true, true) => "Saving…",
                            (true, false) => "Adding…",
                            (false, true) => "Save Changes",
                            (false, false) => "Add",
                        },
                        true,
                        cx,
                    )
                    .disabled(
                        !self.can_save_capture(capture, cx) || (updating && !self.changed(cx)),
                    )
                    .on_click(cx.listener(|editor, _, window, cx| editor.save(window, cx))),
                )
            });
        div()
            .debug_selector(|| "code-repository-capture".into())
            .track_focus(&self.focus)
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(unit(10.))
            .p(unit(16.))
            .blue_text(TextRole::Body)
            .text_color(rgb(palette::EMPHASIS))
            .child(title)
            .child(fields)
            .when(
                ready
                    && !self.pending
                    && self.recovery.is_none()
                    && capture.destination(cx).is_none(),
                |body| {
                    body.child(
                        div()
                            .id("code-repository-capture-destination-required")
                            .role(accesskit::Role::Status)
                            .text_color(rgb(palette::MUTED))
                            .child("Choose a destination group for this snippet."),
                    )
                },
            )
            .when_some(self.error.as_ref(), |body, error| {
                body.child(
                    div()
                        .id("code-repository-capture-error")
                        .role(accesskit::Role::Alert)
                        .text_color(rgb(palette::DANGER))
                        .child(error.clone()),
                )
            })
            .when_some(
                self.progress().or(self.notice.as_deref()),
                |body, message| {
                    body.child(
                        div()
                            .id("code-repository-capture-status")
                            .role(accesskit::Role::Status)
                            .text_color(rgb(palette::MUTED))
                            .child(message.to_owned()),
                    )
                },
            )
            .child(footer)
    }
}

fn field(label: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(unit(4.))
        .child(div().text_color(rgb(palette::MUTED)).child(label))
}
