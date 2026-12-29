//! A successful load owns its compatibility warning count. A replacement
//! gets a fresh Workbench, even when it reuses the same native window.
use super::{Output, PanelKey, Playback, Workbench};
use crate::style::{BlueButton, BlueTypography, TextRole, palette, unit};
use gpui_kit::{
    component::{
        Sizable,
        button::{Button, ButtonVariants},
    },
    *,
};

const MESSAGE_HEIGHT: f32 = 28.;

impl Workbench {
    fn load_warning_count(&self, cx: &App) -> usize {
        match &self.playback {
            Playback::Project(project) => project.read(cx).load_warnings().len(),
            _ => 0,
        }
    }

    pub(super) fn project_message_height(&self, height: Pixels, rem: Pixels, cx: &App) -> Rems {
        // At high zoom a separate notice would take the last editable row
        // from the Piano Roll. The Output tab keeps the count and messages.
        unit(
            if height < unit(300.).to_pixels(rem) || self.load_warning_count(cx) == 0 {
                0.
            } else {
                MESSAGE_HEIGHT
            },
        )
    }

    pub(super) fn project_messages(&self, window: &Window, cx: &Context<Self>) -> Option<Div> {
        let height = self.project_message_height(
            crate::window_frame::content_size(window).height,
            window.rem_size(),
            cx,
        );
        if height == unit(0.) {
            return None;
        }
        let label = match self.load_warning_count(cx) {
            0 => return None,
            1 => "1 compatibility warning".to_string(),
            count => format!("{count} compatibility warnings"),
        };
        Some(
            div()
                .debug_selector(|| "project-diagnostics".into())
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .px_2()
                .h(height)
                .bg(rgb(palette::BACKGROUND))
                .child(
                    div()
                        .min_w_0()
                        .text_ellipsis()
                        .text_color(rgb(palette::WARNING))
                        .blue_text(TextRole::Body)
                        .child(label),
                )
                .child(
                    Button::new("view-project-messages")
                        .debug_selector(|| "view-project-messages".into())
                        .ghost()
                        .xsmall()
                        .blue_label_role("View Messages", TextRole::Callout)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.view_project_messages(window, cx);
                        })),
                ),
        )
    }

    fn view_project_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !Self::owns_window(window, cx)
            || self.picking
            || self.frame_prompt_active(cx)
            || self.project_has_modal(window, cx)
        {
            return;
        }
        if self.activate_panel_with_file(PanelKey::Output, None, window, cx) {
            self.select_output_view(true, cx);
        }
    }

    pub(super) fn select_output_view(&self, project: bool, cx: &mut App) {
        if let Some(pane) = self.pane_by_id(self.output)
            && let Ok(output) = pane.read(cx).content.clone().downcast::<Output>()
        {
            output.update(cx, |output, cx| output.show_project_messages(project, cx));
        }
    }
}

#[cfg(test)]
mod tests;
