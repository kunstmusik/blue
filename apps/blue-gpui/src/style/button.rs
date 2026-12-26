//! Kit sizes its internal row independently of the button's outer text style.
use super::{BlueTypography, TextRole};
use gpui_kit::{Div, ParentElement, SharedString, Styled, component::button::Button, div};

pub(crate) trait BlueButton: Sized {
    /// Set the visible and accessible label. Apply any more descriptive
    /// `accessibility_label` after this call.
    fn blue_label(self, text: impl Into<SharedString>) -> Self {
        self.blue_label_role(text, TextRole::Body)
    }

    fn blue_label_role(self, text: impl Into<SharedString>, role: TextRole) -> Self;
}

impl BlueButton for Button {
    fn blue_label_role(self, text: impl Into<SharedString>, role: TextRole) -> Self {
        let text = text.into();
        self.accessibility_label(text.clone())
            .child(label_box(role).child(super::measured(text)))
    }
}

fn label_box(role: TextRole) -> Div {
    div()
        .min_w_0()
        .whitespace_nowrap()
        .text_ellipsis()
        .blue_text(role)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        style::{palette, probe::Probe},
        test_support,
    };
    use gpui_kit::{
        self as gpui, Context, IntoElement, Render, TestAppContext, Window, component::Sizable, rgb,
    };

    struct Labels;

    impl Render for Labels {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .font_family("Roboto")
                .blue_text(TextRole::Title2)
                .child(Button::new("save").xsmall().blue_label("Save"))
                .child(
                    Button::new("add")
                        .blue_label_role("+", TextRole::Callout)
                        .accessibility_label("Add channel"),
                )
        }
    }

    #[gpui::test]
    fn compact_button_preserves_body_metrics_and_accessible_names(cx: &mut TestAppContext) {
        test_support::init(cx);
        let probe = Probe::start();
        let (_, view) = cx.add_window_view(|_, _| Labels);
        view.update(|window, cx| window.draw(cx).clear(cx));
        probe.assert_label("Save", TextRole::Body, rgb(palette::BRIGHT).into());
        probe.assert_label("+", TextRole::Callout, rgb(palette::BRIGHT).into());
        view.update(|window, _| {
            for (id, name) in [("save", "Save"), ("add", "Add channel")] {
                let button = gpui::base::test_support::find(window, &[], &id.into()).unwrap();
                assert_eq!(button.label(), Some(name));
            }
        });
    }
}
