mod view;

#[cfg(test)]
mod tests;

use crate::{
    CloseWindow, Input, NewProject, OpenProject, Workbench,
    menus::{self, PlaybackChecks},
    project::ProjectEditor,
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
    _subscriptions: Vec<Subscription>,
}

impl Welcome {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.set_window_title("Blue");
        window.focus(&focus, cx);
        crate::recents::observe(cx);
        let mut subscriptions = vec![cx.on_focus_lost(window, |this, window, cx| {
            if Self::owns_window(window, cx) {
                window.focus(&this.focus, cx);
                window.defer(cx, |window, _| window.refresh());
            }
        })];
        if cfg!(any(target_os = "macos", test)) {
            subscriptions.push(cx.observe_window_activation(window, |_, window, cx| {
                Self::sync_native_menu(window, cx);
            }));
            cx.defer_in(window, |_, window, cx| Self::sync_native_menu(window, cx));
        }
        Self {
            focus,
            picking: false,
            _subscriptions: subscriptions,
        }
    }

    fn owns_window(window: &Window, cx: &Context<Self>) -> bool {
        crate::window_content_id(window, cx) == Some(cx.entity_id())
    }

    fn sync_native_menu(window: &Window, cx: &mut Context<Self>) {
        if window.is_window_active() && Self::owns_window(window, cx) {
            menus::sync_native(PlaybackChecks::default(), cx);
        }
    }

    fn new_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.picking && Self::owns_window(window, cx) {
            Self::enter_workbench(ProjectEditor::new_project(), window, cx);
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
        let preview = ProjectEditor::open(path.clone(), true);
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

    fn enter_workbench(preview: ProjectEditor, window: &mut Window, cx: &mut App) {
        window.replace_root(cx, |window, cx| {
            let view = cx.new(|cx| Workbench::new(Input::from(preview), window, cx));
            Root::new(view, window, cx)
        });
    }
}

impl Render for Welcome {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let checks = PlaybackChecks::default();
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
