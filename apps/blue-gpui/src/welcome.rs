mod view;

#[cfg(test)]
mod tests;

use crate::{
    CloseWindow, Input, NewProject, OpenProject, Workbench,
    menus::{self, PlaybackChecks},
    project::Preview,
    workbench::{files, transport},
};
use gpui_kit::{
    component::{ActiveTheme, Root},
    prelude::FluentBuilder,
    *,
};
use std::path::PathBuf;

pub(crate) struct Welcome {
    focus: FocusHandle,
    picking: bool,
}

impl Welcome {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.set_window_title("Blue");
        window.focus(&focus, cx);
        crate::recents::observe(cx);
        if cfg!(target_os = "macos") {
            cx.observe_window_activation(window, |_, _, cx| cx.notify())
                .detach();
        }
        cx.on_focus_lost(window, |this, window, cx| {
            if Self::owns_window(window, cx) {
                window.focus(&this.focus, cx);
                window.defer(cx, |window, _| window.refresh());
            }
        })
        .detach();
        Self {
            focus,
            picking: false,
        }
    }

    fn owns_window(window: &Window, cx: &Context<Self>) -> bool {
        window
            .root::<Root>()
            .flatten()
            .is_some_and(|root| root.read(cx).view().entity_id() == cx.entity_id())
    }

    fn new_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.picking && Self::owns_window(window, cx) {
            Self::enter_workbench(Preview::untitled(), window, cx);
        }
    }

    fn open_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking || !Self::owns_window(window, cx) {
            return;
        }
        self.picking = true;
        cx.notify();
        let selection = files::pick_project(cx);
        cx.spawn_in(window, async move |welcome, cx| {
            let result = selection.await;
            // Both the original window and its original welcome view must
            // still own this request when the native picker answers.
            _ = cx.update(|window, cx| {
                _ = welcome.update(cx, |welcome, cx| {
                    if !Self::owns_window(window, cx) {
                        return;
                    }
                    welcome.picking = false;
                    match result {
                        Ok(Some(path)) => Self::load_project(path, window, cx),
                        Ok(None) => {}
                        Err(message) => files::alert(&message, window, cx),
                    }
                    cx.notify();
                });
            });
        })
        .detach();
    }

    fn open_recent(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking || !Self::owns_window(window, cx) {
            return;
        }
        match files::project_path(path, false) {
            Ok(path) => Self::load_project(path, window, cx),
            Err(message) => files::alert(&message, window, cx),
        }
    }

    fn load_project(path: PathBuf, window: &mut Window, cx: &mut App) {
        let preview = Preview::open(path.clone(), true);
        if preview.history().is_some() {
            Self::enter_workbench(preview, window, cx);
        } else {
            let message = format!(
                "Could not open {}.\n\n{}",
                path.display(),
                preview.diagnostics().join("\n")
            );
            files::alert(&message, window, cx);
        }
    }

    fn enter_workbench(preview: Preview, window: &mut Window, cx: &mut App) {
        window.replace_root(cx, |window, cx| {
            let view = cx.new(|cx| Workbench::new(Input::from(preview), window, cx));
            Root::new(view, window, cx)
        });
    }
}

impl Render for Welcome {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let checks = PlaybackChecks::default();
        if cfg!(target_os = "macos") && window.is_window_active() {
            menus::sync_native(checks, cx);
        }
        div()
            .id("welcome")
            .debug_selector(|| "welcome".into())
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &NewProject, window, cx| {
                this.new_project(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenProject, window, cx| {
                this.open_project(window, cx);
            }))
            .on_action(|_: &CloseWindow, window, _| window.remove_window())
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .when(!cfg!(target_os = "macos"), |el| {
                el.child(menus::row(window, cx, checks))
            })
            .child(transport::welcome_bar(window, cx))
            .child(self.content(window, cx))
    }
}
