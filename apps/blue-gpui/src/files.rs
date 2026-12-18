//! Native menus and pickers belong to the originating workbench. No Open
//! operation replaces an existing session or inherits its execution options.
use super::{Command, Input, Playback, Preview, Workbench};
use gpui_kit::{
    component::{
        button::{Button, ButtonVariants},
        menu::{DropdownMenu, PopupMenu},
    },
    *,
};
use std::path::PathBuf;

fn items() -> [MenuItem; 8] {
    [
        MenuItem::action("New Project", crate::NewProject),
        MenuItem::action("Open for Editing…", crate::OpenProject),
        MenuItem::action("Open CSD Demo", crate::OpenDemo),
        MenuItem::separator(),
        MenuItem::action("Save", crate::SaveProject),
        MenuItem::action("Save As…", crate::SaveAsProject),
        MenuItem::separator(),
        MenuItem::action("Close Window", crate::CloseWindow),
    ]
}

pub(crate) fn menu() -> Menu {
    Menu::new("File").items(items())
}

pub(super) fn entries(mut menu: PopupMenu, editable: bool) -> PopupMenu {
    for item in items() {
        match item {
            MenuItem::Action { name, action, .. } => {
                let needs_edit = action.as_any().is::<crate::SaveProject>()
                    || action.as_any().is::<crate::SaveAsProject>();
                menu = menu.menu_with_disabled(name, action, !editable && needs_edit);
            }
            MenuItem::Separator => menu = menu.separator(),
            _ => {}
        }
    }
    menu
}

pub(super) fn button(editable: bool) -> impl IntoElement {
    Button::new("file")
        .ghost()
        .label("File")
        .accessibility_label("File")
        .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, window, _| {
            let size = window.viewport_size();
            entries(
                menu.scrollable(true)
                    .max_w(size.width * 0.95)
                    .max_h(size.height * 0.75),
                editable,
            )
        })
}

fn project_path(mut path: PathBuf, save: bool) -> Result<PathBuf, String> {
    if path.file_name().is_none() || !path.is_absolute() {
        return Err("Choose a project file.".into());
    }
    if save && path.extension().is_none() {
        path.set_extension("blue");
    }
    if !path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("blue"))
    {
        return Err("Choose a project with a .blue extension.".into());
    }
    Ok(path)
}

pub(super) fn alert(message: &str, window: &mut Window, cx: &mut App) {
    drop(window.prompt(
        PromptLevel::Warning,
        "Blue project",
        Some(message),
        &["OK"],
        cx,
    ));
}

impl Workbench {
    // A window can have no focused descendant after a dock or menu transition.
    // Quit visits the actual root of each Kit window without dispatching a key.
    pub(crate) fn quit(cx: &mut App) {
        let windows = cx.windows();
        if windows.is_empty() {
            #[cfg(target_os = "macos")]
            crate::macos::guard(None);
            cx.quit();
            return;
        }
        cx.defer(move |cx| {
            for handle in windows {
                _ = handle.update(cx, |root, window, cx| {
                    let Ok(root) = root.downcast::<component::Root>() else {
                        return;
                    };
                    let Ok(shell) = root.read(cx).view().clone().downcast::<Workbench>() else {
                        return;
                    };
                    shell.update(cx, |s, cx| s.close(window, cx));
                });
            }
        });
    }

    pub(super) fn should_close(&self, window: &mut Window, cx: &mut App) -> bool {
        match &self.playback {
            Playback::Project(p) => p.update(cx, |p, cx| p.should_close(window, cx)),
            Playback::Editor(s, _) | Playback::SourceOnly(s) => {
                s.update(cx, |s, cx| s.should_close(window, cx))
            }
        }
    }

    pub(super) fn close(&self, window: &mut Window, cx: &mut App) {
        if self.should_close(window, cx) {
            window.remove_window();
        }
    }

    pub(super) fn open_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking {
            return;
        }
        self.picking = true;
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Open for Editing".into()),
        });
        cx.spawn_in(window, async move |shell, cx| {
            let result = selection
                .await
                .map_err(|e| e.to_string())
                .and_then(|result| result.map_err(|e| e.to_string()))
                .and_then(|selection| {
                    selection
                        .and_then(|mut paths| paths.pop())
                        .map(|path| project_path(path, false))
                        .transpose()
                });
            _ = shell.update_in(cx, |shell, window, cx| {
                shell.picking = false;
                match result {
                    Ok(Some(path)) => {
                        crate::open_workbench(Input::Project(Preview::open(path, true)), cx)
                    }
                    Ok(None) => {}
                    Err(e) => alert(&e, window, cx),
                }
            });
        })
        .detach();
    }

    pub(super) fn save_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Playback::Project(project) = &self.playback else {
            return;
        };
        if self.picking || project.read(cx).history.is_none() {
            return;
        }
        let Some(snapshot) = project.update(cx, |p, cx| p.begin_prompt(cx)) else {
            return;
        };
        self.picking = true;
        let directory = project
            .read(cx)
            .directory()
            .map(PathBuf::from)
            .or_else(std::env::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let selection = cx.prompt_for_new_path(&directory, Some("Untitled.blue"));
        cx.spawn_in(window, async move |shell, cx| {
            let result = selection
                .await
                .map_err(|e| e.to_string())
                .and_then(|result| result.map_err(|e| e.to_string()))
                .and_then(|selection| selection.map(|path| project_path(path, true)).transpose());
            _ = shell.update_in(cx, |shell, window, cx| {
                shell.picking = false;
                let Playback::Project(project) = &shell.playback else {
                    return;
                };
                let current = project.update(cx, |p, cx| p.finish_prompt(snapshot, cx));
                match result {
                    Ok(None) => {}
                    Ok(Some(path)) if current => {
                        shell.project_command(Command::SaveAs(&path), window, cx)
                    }
                    Ok(Some(_)) => alert(
                        "The project changed while choosing a file. Save again.",
                        window,
                        cx,
                    ),
                    Err(e) => alert(&e, window, cx),
                }
            });
        })
        .detach();
    }
}
