//! Kit sizes its internal row independently of the button's outer text style.
use super::{BlueTypography, TextRole, unit};
use gpui_kit::{
    Div, ElementId, FontWeight, ParentElement, SharedString, Styled,
    assets::IconName,
    component::{Icon, button::Button, checkbox::Checkbox},
    div,
};

/// A decorative child. The control owns its accessible name and input handlers.
pub(crate) fn action_icon(name: IconName) -> Icon {
    Icon::new(name).size(unit(14.))
}

/// Shared compact command frame for processor and sequencer toolbars.
pub(crate) fn compact_action(id: impl Into<ElementId>) -> Button {
    Button::new(id)
        .outline()
        .compact()
        .h(unit(22.))
        .px(unit(6.))
        .py_0()
}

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

// Use a wrapping child for toggles and a separate label box for single-line
// buttons. The Kit control owns focus, checked state and disabled colors.
impl BlueButton for Checkbox {
    fn blue_label_role(self, text: impl Into<SharedString>, role: TextRole) -> Self {
        let text = text.into();
        self.accessibility_label(text.clone())
            .child(control_label(text, role))
    }
}

/// For a value sharing a row with an icon, or an editor-specific layout.
pub(crate) fn control_text(text: impl Into<SharedString>) -> Div {
    control_label(text, TextRole::Body)
}

fn control_label(text: impl Into<SharedString>, role: TextRole) -> Div {
    div()
        .font_weight(FontWeight::NORMAL)
        .blue_text(role)
        .child(super::measured(text))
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
        self as gpui, Context, IntoElement, Render, TestAppContext, Window,
        component::{Disableable, Sizable},
        rgb,
    };

    struct Labels;

    impl Render for Labels {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .font_family("Roboto")
                .blue_text(TextRole::Title2)
                .child(
                    Checkbox::new("checked")
                        .checked(true)
                        .small()
                        .blue_label("Snap"),
                )
                .child(
                    Checkbox::new("disabled")
                        .disabled(true)
                        .blue_label("Override")
                        .accessibility_label("Override note template"),
                )
                .child(Button::new("save").xsmall().blue_label("Save"))
                .child(
                    compact_action("add")
                        .child(action_icon(IconName::Plus))
                        .blue_label_role("Add", TextRole::Callout)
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
        probe.assert_label("Snap", TextRole::Body, rgb(palette::FOREGROUND).into());
        // Kit 1.2 fades the entire disabled label container. Its nested
        // text inherits the normal foreground before opacity is applied.
        probe.assert_label("Override", TextRole::Body, rgb(palette::FOREGROUND).into());
        probe.assert_label("Save", TextRole::Body, rgb(palette::BRIGHT).into());
        probe.assert_label("Add", TextRole::Callout, rgb(palette::BRIGHT).into());
        view.update(|window, _| {
            for (id, name) in [
                ("save", "Save"),
                ("add", "Add channel"),
                ("checked", "Snap"),
                ("disabled", "Override note template"),
            ] {
                let control = gpui::base::test_support::find(window, &[], &id.into()).unwrap();
                assert_eq!(control.label(), Some(name));
                if id == "checked" {
                    assert_eq!(control.checked(), Some(true));
                }
                if id == "disabled" {
                    assert_eq!(control.disabled(), Some(true));
                }
            }
        });
    }
}
