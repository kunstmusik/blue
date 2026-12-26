mod view;

#[cfg(test)]
mod tests;

use crate::{
    ClearRecentProjects, CloseWindow, ImportCsd, ImportOrcSco, NewProject, OpenExample,
    OpenProject, OpenRecentProject,
    menus::{self, PlaybackChecks},
    project::ProjectEditor,
    workbench::{files, transport},
};
use gpui_kit::{
    component::{ActiveTheme, WindowExt},
    prelude::FluentBuilder,
    *,
};
use std::path::PathBuf;

pub(crate) struct Welcome {
    focus: FocusHandle,
    pub(crate) picking: bool,
    _subscriptions: Vec<Subscription>,
}

impl Welcome {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        crate::window_frame::set_title(window, cx, "Blue");
        window.focus(&focus, cx);
        crate::recents::observe(cx);
        let mut subscriptions = vec![cx.on_focus_lost(window, |this, window, cx| {
            if Self::owns_window(window, cx) {
                window.focus(&this.focus, cx);
                window.defer(cx, |window, _| window.refresh());
            }
        })];
        {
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

    pub(crate) fn accepts_action(window: &mut Window, cx: &mut Context<Self>) -> bool {
        Self::owns_window(window, cx)
            && !crate::recovery::question_pending(cx.entity_id(), cx)
            && !window.has_active_prompt()
            && !window.has_active_dialog(cx)
    }

    fn sync_native_menu(window: &Window, cx: &mut Context<Self>) {
        if window.is_window_active() && Self::owns_window(window, cx) {
            crate::controls::deselect(cx);
            if cfg!(any(target_os = "macos", test)) {
                menus::sync_native(PlaybackChecks::default(), cx);
            }
        }
    }

    fn new_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.picking && Self::accepts_action(window, cx) {
            Self::enter_workbench(ProjectEditor::new_project(cx), window, cx);
        }
    }

    fn open_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking || !Self::accepts_action(window, cx) {
            return;
        }
        self.picking = true;
        cx.notify();
        let selection = files::pick_project(None, window, cx);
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

    fn open_example_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking || !Self::accepts_action(window, cx) {
            return;
        }
        self.picking = true;
        cx.notify();
        let owner = cx.weak_entity();
        files::open_example(window, cx, move |result, window, cx| {
            _ = owner.update(cx, |welcome, cx| {
                welcome.picking = false;
                cx.notify();
                if !Self::owns_window(window, cx) {
                    return;
                }
                match result {
                    Ok(Some(path)) => Self::load_project(path, window, cx),
                    Ok(None) => {}
                    Err(error) => files::alert(&error, window, cx),
                }
            });
        });
    }

    fn open_source(
        &mut self,
        request: files::Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.picking || !Self::accepts_action(window, cx) {
            return;
        }
        self.picking = true;
        cx.notify();
        let owner = cx.weak_entity();
        files::open_source(request, None, window, cx, move |result, window, cx| {
            _ = owner.update(cx, |welcome, cx| {
                welcome.picking = false;
                cx.notify();
                if !Self::owns_window(window, cx) {
                    return;
                }
                match result {
                    Ok(Some(files::Prepared::Project(session))) => {
                        Self::enter_workbench(ProjectEditor::new(*session), window, cx);
                    }
                    Ok(None) => {}
                    Err(error) => files::alert(&error, window, cx),
                }
            });
        });
    }

    fn open_recent(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking || !Self::accepts_action(window, cx) {
            return;
        }
        match files::project_path(path, false) {
            Ok(path) => Self::load_project(path, window, cx),
            Err(message) => files::alert(&message, window, cx),
        }
    }

    fn clear_recents(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking || !Self::accepts_action(window, cx) {
            return;
        }
        let window_handle = window.window_handle();
        let owner = cx.weak_entity();
        crate::recents::clear(cx, move |cx| {
            _ = window_handle.update(cx, |_, window, cx| {
                _ = owner.update(cx, |_, cx| {
                    if Self::owns_window(window, cx) && !window.has_active_dialog(cx) {
                        files::alert("Could not clear recent projects. Try again.", window, cx);
                    }
                });
            });
        });
    }

    fn load_project(path: PathBuf, window: &mut Window, cx: &mut App) {
        if crate::recovery::is_backup(&path) {
            return crate::recovery::open_backup(path, window, cx);
        }
        let preview = ProjectEditor::open(path.clone(), true);
        if preview.history().is_some() {
            Self::enter_workbench(preview, window, cx);
        } else {
            let message = format!(
                "Could not open {}.\n\n{}",
                path.display(),
                preview.diagnostics().join("\n")
            );
            crate::recovery::failed_open(path, message, window, cx);
        }
    }

    fn enter_workbench(preview: ProjectEditor, window: &mut Window, cx: &mut App) {
        crate::replace_project(preview, window, cx);
    }
}

impl Render for Welcome {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let checks = PlaybackChecks::default();
        files::follow_external_drags(div())
            .id("welcome")
            .debug_selector(|| "welcome".into())
            .track_focus(&self.focus)
            .on_drop(cx.listener(|this, files: &ExternalPaths, window, cx| {
                if let [path] = files.paths()
                    && !this.picking
                    && Self::accepts_action(window, cx)
                    && let Ok(path) = files::open_path(path.clone())
                {
                    Self::load_project(path, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &NewProject, window, cx| {
                this.new_project(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenProject, window, cx| {
                this.open_project(window, cx);
            }))
            .on_action(cx.listener(|this, action: &OpenRecentProject, window, cx| {
                this.open_recent(action.path.clone(), window, cx);
            }))
            .on_action(cx.listener(|this, _: &ClearRecentProjects, window, cx| {
                this.clear_recents(window, cx);
            }))
            .on_action(cx.listener(|this, _: &OpenExample, window, cx| {
                this.open_example_project(window, cx);
            }))
            .on_action(cx.listener(|this, _: &ImportCsd, window, cx| {
                this.open_source(files::Request::Csd, window, cx);
            }))
            .on_action(cx.listener(|this, _: &ImportOrcSco, window, cx| {
                this.open_source(files::Request::OrcSco, window, cx);
            }))
            .on_action(cx.listener(|_, _: &CloseWindow, window, cx| {
                if Self::accepts_action(window, cx) {
                    window.remove_window();
                }
            }))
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
