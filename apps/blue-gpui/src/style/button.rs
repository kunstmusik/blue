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
            .child(label_box(role).child(text))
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
    use crate::{style::unit, test_support};
    use gpui_kit::{
        self as gpui, Context, IntoElement, Render, TestAppContext, Window, canvas,
        component::Sizable,
    };
    use std::{cell::Cell, rc::Rc};

    struct Labels(Rc<Cell<bool>>);

    impl Render for Labels {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let seen = self.0.clone();
            let probe = canvas(
                move |_, window, _| {
                    let rem = window.rem_size();
                    assert_eq!(
                        window.text_style().font_size.to_pixels(rem),
                        unit(13.).to_pixels(rem)
                    );
                    assert_eq!(window.line_height(), unit(16.).to_pixels(rem));
                    seen.set(true);
                },
                |_, _, _, _| {},
            )
            .size(unit(1.));
            div()
                .child(
                    Button::new("probe")
                        .xsmall()
                        .child(label_box(TextRole::Body).child(probe)),
                )
                .child(Button::new("save").blue_label("Save"))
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
        let seen = Rc::new(Cell::new(false));
        let (_, view) = cx.add_window_view(|_, _| Labels(seen.clone()));
        view.update(|window, cx| window.draw(cx).clear(cx));
        assert!(seen.get());
        view.update(|window, _| {
            for (id, name) in [("save", "Save"), ("add", "Add channel")] {
                let button = gpui::base::test_support::find(window, &[], &id.into()).unwrap();
                assert_eq!(button.label(), Some(name));
            }
        });
    }
}
