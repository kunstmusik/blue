//! Overlays mount beside the document, outside its Body text root.
use super::{BlueTypography, TextRole};
use gpui_kit::{
    App, Div, FontWeight, InteractiveElement, ParentElement, Pixels, SharedString, Stateful,
    StatefulInteractiveElement, Styled, Window,
    component::{
        dialog::{Dialog, DialogEntrance},
        text::Text,
        tooltip::Tooltip,
    },
    div, font, px,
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
// Use .title(plain_text) once for named dialogs. Kit 1.2 fixes its title to
// 16/20 Semibold and does not expose a separate name for a styled Title 2.
// Adding a content heading too would repeat the same title on screen.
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

// Kit 1.2 positions Close absolutely without reserving room in its plain
// title. Measure the same one-rem Semibold face before offering the shortcut.
pub(crate) fn dialog_title_width(title: &'static str, window: &Window, cx: &App) -> Pixels {
    use gpui_kit::component::ActiveTheme;
    let mut run = window.text_style().to_run(title.len());
    run.font = font(cx.theme().font_family.clone());
    run.font.weight = FontWeight::SEMIBOLD;
    window
        .text_system()
        .layout_line(title, window.rem_size(), &[run], None)
        .width
}

pub(crate) fn dialog_close_fits(
    title: &'static str,
    requested: Pixels,
    window: &Window,
    cx: &App,
) -> bool {
    use gpui_kit::component::{ActiveTheme, window_paddings};
    let rem = window.rem_size();
    let padding = window_paddings(window);
    // Kit centers the surface inside the client decorations and theme margins.
    let available = window.viewport_size().width
        - padding.left
        - padding.right
        - cx.theme().spacing_tokens().lg * 2.;
    // Title inset, minimum gap, small icon button and end inset.
    let reserve =
        super::unit(16. + 8. + 24.).to_pixels(rem) + super::unit(16.).to_pixels(rem).max(px(8.));
    dialog_title_width(title, window, cx) + reserve <= requested.min(available)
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
    /// Kit's plain title names the modal itself. Do not also paint a second
    /// Blue heading in the content to compensate for the toolkit title style.
    pub(crate) fn assert_named_dialog(view: &mut gpui_kit::VisualTestContext, title: &str) {
        use super::probe::named_nodes;
        use gpui_kit::Role;
        view.simulate_accessibility_activation();
        assert_eq!(named_nodes(view, Role::Dialog, title).len(), 1, "{title}");
        // GPUI draws the plain SharedString directly, outside Kit's texts()
        // recorder. Form tests check the title band via the rendered body.
        assert!(
            named_nodes(view, Role::Heading, title).is_empty(),
            "{title}"
        );
    }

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
        for (id, label) in [
            (deny, "Don't Allow"),
            (once, "Allow Once"),
            (remember, scope),
        ] {
            let button = self.assert_dialog_button(view, id, label, super::palette::DIALOG_LABEL);
            assert_eq!(button.focused(), Some(id == deny), "{id}");
            assert_ne!(button.disabled(), Some(true), "{id}");
        }
    }

    pub(crate) fn assert_dialog(&self, window: &gpui_kit::Window, title: &str, message: &str) {
        self.assert_dialog_text(window, title, message, super::palette::FOREGROUND);
    }

    pub(crate) fn assert_dialog_text(
        &self,
        window: &gpui_kit::Window,
        title: &str,
        message: &str,
        color: u32,
    ) {
        use gpui_kit::{Role, base::test_support::snapshots, rgb};
        assert!(
            snapshots(window)
                .iter()
                .any(|node| node.role() == Some(Role::Dialog) && node.label() == Some(title)),
            "missing accessible dialog title {title}"
        );
        self.assert_label(message, TextRole::Body, rgb(color).into());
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
