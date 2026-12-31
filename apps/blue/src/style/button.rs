//! Kit sizes its internal row independently of the button's outer text style.
use super::{BlueTypography, TextRole, palette, unit};
use gpui_kit::{
    App, Div, ElementId, FontWeight, ParentElement, SharedString, Styled,
    assets::IconName,
    component::{
        Icon,
        button::{Button, ButtonCustomVariant, ButtonVariants},
        checkbox::Checkbox,
    },
    div, rgb,
};

/// Semantic emphasis is independent of focus, position and translated labels.
#[derive(Clone, Copy, Default)]
pub(crate) enum DialogActionRole {
    #[default]
    Neutral,
    Primary,
    Danger,
}

impl DialogActionRole {
    /// Fill, hover, outline for both GPUI prompts and Kit forms.
    pub(crate) fn colors(self) -> (u32, u32, u32) {
        use palette::*;
        match self {
            Self::Neutral => (BUTTON, BUTTON_HOVER, CONTROL_EDGE),
            Self::Primary => (DIALOG_PRIMARY, DIALOG_PRIMARY_HOVER, DIALOG_PRIMARY_EDGE),
            Self::Danger => (DIALOG_DANGER, DIALOG_DANGER_HOVER, DIALOG_DANGER_EDGE),
        }
    }
}

pub(crate) trait DialogButton: Sized {
    fn dialog_action(self, role: DialogActionRole, cx: &App) -> Self;
    fn dialog_cancel(self, cx: &App) -> Self {
        self.dialog_action(DialogActionRole::Neutral, cx)
    }
    fn dialog_confirm(self, cx: &App) -> Self {
        self.dialog_action(DialogActionRole::Primary, cx)
    }
    fn dialog_danger(self, cx: &App) -> Self {
        self.dialog_action(DialogActionRole::Danger, cx)
    }
}

impl DialogButton for Button {
    fn dialog_action(self, role: DialogActionRole, cx: &App) -> Self {
        let (fill, hover, edge) = role.colors();
        self.custom(
            ButtonCustomVariant::new(cx)
                .color(rgb(edge).into())
                .foreground(rgb(palette::DIALOG_LABEL).into())
                .hover(rgb(hover).into())
                .active(rgb(hover).into()),
        )
        .bg(rgb(fill))
        .border_1()
        .border_color(rgb(edge))
    }
}

pub(crate) fn dialog_footer() -> Div {
    div()
        .flex()
        .flex_none()
        .flex_wrap()
        .items_center()
        .justify_end()
        .gap(unit(8.))
        .px(unit(16.))
        .py(unit(12.))
        .border_t_1()
        .border_color(rgb(palette::DIALOG_DIVIDER))
        .rounded_b(unit(7.))
        .bg(rgb(palette::DIALOG_FOOTER))
}

/// Offset Kit's default horizontal body padding. Custom content uses dialog_footer directly.
pub(crate) fn inset_dialog_footer() -> Div {
    dialog_footer().mx(unit(-16.))
}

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
