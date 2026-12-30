//! Overlays mount beside the document, outside its Body text root.
use super::{BlueTypography, TextRole};
use gpui_kit::{
    Div, FontWeight, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled,
    component::{
        dialog::{Dialog, DialogEntrance},
        text::Text,
        tooltip::Tooltip,
    },
    div,
};

/// GPUI lays the drag view out separately from the document and its theme.
pub(crate) fn drag_root(cx: &gpui_kit::App) -> gpui_kit::Div {
    use gpui_kit::{component::ActiveTheme, rgb};
    div()
        .blue_text(TextRole::Body)
        .font_family(cx.theme().font_family.clone())
        .font_weight(FontWeight::NORMAL)
        .text_color(rgb(super::palette::FOREGROUND))
        .bg(rgb(super::palette::SELECTED_TAB))
}

// Kit derives the dialog's accessible name from its final plain title.
// Preserve that title even though Kit currently fixes its heading metrics.
pub(crate) fn dialog(dialog: Dialog) -> Dialog {
    dialog
        .overlay_closable(false)
        .entrance(DialogEntrance::None)
        .bg(gpui_kit::rgb(super::palette::DIALOG_BACKGROUND))
        .border_color(gpui_kit::rgb(super::palette::DIALOG_DIVIDER))
        .rounded(super::unit(8.))
        .p(super::unit(16.))
        .text_color(gpui_kit::rgb(super::palette::FOREGROUND))
        .blue_text(TextRole::Body)
        .font_weight(FontWeight::NORMAL)
}

/// For forms with a custom heading in their content. This exposes the visible
/// text to heading navigation. Kit 1.2 still needs a plain title to name the
/// outer Dialog, so never replace an existing plain title with this element.
pub(crate) fn dialog_heading(title: impl Into<SharedString>) -> Stateful<Div> {
    let title = title.into();
    div()
        .id("dialog-heading")
        .role(gpui_kit::Role::Heading)
        .aria_level(2)
        .aria_label(title.clone())
        .blue_text(TextRole::Title2)
        .font_weight(FontWeight::BOLD)
        .child(super::observed("dialog-heading", title))
}

pub(crate) fn hint(text: impl Into<Text>) -> Tooltip {
    // Tooltip applies caller styles after its own small-text default.
    let text = text.into();
    Tooltip::element(move |_, _| super::observed("hint-text", text.clone()))
        .blue_text(TextRole::Callout)
        .font_weight(FontWeight::NORMAL)
}

#[cfg(test)]
impl super::probe::Probe {
    /// Check the actual Kit control and its innermost label. The modal may
    /// scroll, so presence in the accessibility tree alone is insufficient.
    pub(crate) fn assert_dialog_button(
        &self,
        view: &mut gpui_kit::VisualTestContext,
        id: &'static str,
        label: &str,
        color: u32,
    ) -> gpui_kit::base::test_support::ElementSnapshot {
        self.assert_button_in_dialog(view, "dialog-0", id, label, gpui_kit::rgb(color).into())
    }

    pub(crate) fn assert_button_in_dialog(
        &self,
        view: &mut gpui_kit::VisualTestContext,
        layer: &'static str,
        id: &'static str,
        label: &str,
        color: gpui_kit::Hsla,
    ) -> gpui_kit::base::test_support::ElementSnapshot {
        use gpui_kit::{Role, base::test_support::find, px};
        let dialog = view.debug_bounds(layer).unwrap();
        let button = view.update(|window, _| {
            let button = find(window, &[], &id.into()).unwrap_or_else(|| panic!("missing {id}"));
            assert_eq!(button.role(), Some(Role::Button), "{id}");
            assert_eq!(button.label(), Some(label), "{id}");
            let bounds = button.bounds();
            let viewport = window.viewport_size();
            assert!(
                button.visible()
                    && !bounds.is_empty()
                    && bounds.top() >= dialog.top().max(px(0.))
                    && bounds.left() >= dialog.left().max(px(0.))
                    && bounds.bottom() <= dialog.bottom().min(viewport.height)
                    && bounds.right() <= dialog.right().min(viewport.width),
                "{id}: {bounds:?} in {dialog:?}, viewport {viewport:?}"
            );
            button
        });
        self.assert_label(label, TextRole::Body, color);
        button
    }

    pub(crate) fn assert_permission_choices(
        &self,
        view: &mut gpui_kit::VisualTestContext,
        [deny, once, remember]: [&'static str; 3],
        scope: &str,
    ) {
        use super::palette::{BRIGHT, ON_PRIMARY};
        for (id, label, color) in [
            (deny, "Don't Allow", ON_PRIMARY),
            (once, "Allow Once", BRIGHT),
            (remember, scope, BRIGHT),
        ] {
            let button = self.assert_dialog_button(view, id, label, color);
            assert_eq!(button.focused(), Some(id == deny), "{id}");
            assert_ne!(button.disabled(), Some(true), "{id}");
        }
    }

    pub(crate) fn assert_dialog(&self, window: &gpui_kit::Window, title: &str, message: &str) {
        use gpui_kit::{Role, base::test_support::snapshots, rgb};
        assert!(
            snapshots(window)
                .iter()
                .any(|node| node.role() == Some(Role::Dialog) && node.label() == Some(title)),
            "missing accessible dialog title {title}"
        );
        self.assert_label(
            message,
            TextRole::Body,
            rgb(super::palette::FOREGROUND).into(),
        );
    }
}

#[cfg(test)]
mod tests {
    use crate::style::{TextRole, palette, probe::Probe};
    use gpui_kit::{self as gpui, TestAppContext, rgb};

    #[gpui::test]
    fn tooltip_label_obeys_the_hint_role_inside_the_kit_popup(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        let probe = Probe::start();
        let (_, view) = cx.add_window_view(|_, _| super::hint("Drag to move tab"));
        view.update(|window, cx| window.draw(cx).clear(cx));
        probe.assert_label(
            "hint-text",
            TextRole::Callout,
            rgb(palette::EMPHASIS).into(),
        );
    }
}
