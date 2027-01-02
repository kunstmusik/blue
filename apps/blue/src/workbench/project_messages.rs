//! A successful load owns its compatibility warning count. A replacement
//! gets a fresh Workbench, even when it reuses the same native window.
use super::{Output, PanelKey, Playback, Workbench};
use crate::style::{BlueButton, BlueTypography, TextRole, measured};
use gpui_kit::{
    component::{
        Sizable, WindowExt,
        button::{Button, ButtonVariants},
        notification::{Notification, NotificationType},
    },
    *,
};

struct LoadWarning;

impl Workbench {
    // Kit's notification list belongs to the window and outlives its document.
    pub(crate) fn dismiss_load_warning(window: &mut Window, cx: &mut App) {
        window.remove_notification::<LoadWarning>(cx);
    }

    pub(super) fn notify_load_warnings(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let project = project.read(cx);
        let count = project.load_warnings().len();
        if count == 0 {
            return;
        }
        let name = project
            .project_properties()
            .map(|properties| properties.title)
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| "Project".into());
        let title = SharedString::from(format!("Loaded: {name}"));
        let plural = if count == 1 { "" } else { "s" };
        let summary = SharedString::from(format!("{count} compatibility warning{plural}"));
        let detail = SharedString::from(format!("{summary}. Details are in Project Messages."));
        let owner = cx.weak_entity();
        window.push_notification(
            Notification::new()
                .id::<LoadWarning>()
                .with_type(NotificationType::Warning)
                .placement(Anchor::BottomRight)
                .p(px(12.))
                .gap(px(8.))
                .content(move |_, window, cx| {
                    let owner = owner.clone();
                    // Leave room for the action in short windows at high zoom.
                    let message = if window.viewport_size().height < window.rem_size() * 12. {
                        &summary
                    } else {
                        &detail
                    };
                    div()
                        .debug_selector(|| "project-load-warning".into())
                        .flex()
                        .flex_col()
                        .items_start()
                        .w_full()
                        .gap_1()
                        .child(
                            div()
                                .w_full()
                                .text_ellipsis()
                                .blue_text(TextRole::Headline)
                                .child(measured(title.clone())),
                        )
                        .child(
                            div()
                                .w_full()
                                .blue_text(TextRole::Body)
                                .child(measured(message.clone())),
                        )
                        .child(
                            Button::new("view-project-messages")
                                .debug_selector(|| "view-project-messages".into())
                                .ghost()
                                .xsmall()
                                .blue_label_role("View Messages", TextRole::Callout)
                                .on_click(cx.listener(move |notification, _, window, cx| {
                                    if owner
                                        .update(cx, |this, cx| {
                                            this.view_project_messages(window, cx)
                                        })
                                        .unwrap_or(false)
                                    {
                                        notification.dismiss(window, cx);
                                    }
                                })),
                        )
                        .into_any_element()
                }),
            cx,
        );
    }

    fn view_project_messages(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !Self::owns_window(window, cx)
            || self.picking
            || self.frame_prompt_active(cx)
            || self.project_has_modal(window, cx)
            || !self.activate_panel_with_file(PanelKey::Output, None, window, cx)
        {
            return false;
        }
        self.select_output_view(true, cx);
        true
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
