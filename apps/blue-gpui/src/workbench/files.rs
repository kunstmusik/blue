//! Native menus, project paths and file pickers shared by document and welcome windows.
use super::{Command, Input, Playback, ProjectEditor, Workbench};
use gpui_kit::*;
use std::{future::Future, path::PathBuf};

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

pub(crate) fn project_path(mut path: PathBuf, save: bool) -> Result<PathBuf, String> {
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

pub(crate) fn pick_project(
    cx: &App,
) -> impl Future<Output = Result<Option<PathBuf>, String>> + 'static {
    let selection = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("Open for Editing".into()),
    });
    async move {
        selection
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?
            .and_then(|mut paths| paths.pop())
            .map(|path| project_path(path, false))
            .transpose()
    }
}

pub(crate) fn alert(message: &str, window: &mut Window, cx: &mut App) {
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
                    let view = root.read(cx).view().clone();
                    if let Ok(shell) = view.clone().downcast::<Workbench>() {
                        shell.update(cx, |s, cx| s.close(window, cx));
                    } else if view.downcast::<crate::welcome::Welcome>().is_ok() {
                        window.remove_window();
                    }
                });
            }
        });
    }

    pub(super) fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.clips_modal.active() {
            return false;
        }
        if self.library_pending(cx) {
            self.reveal_library_draft(window, cx);
            return false;
        }
        if !self.settle_timeline_edits(window, cx) {
            return false;
        }
        match &self.playback {
            Playback::Project(p) => {
                // All inline fields were settled before the prompt. A later
                // buffer replacement must not be discarded with that reply.
                let owner = cx.weak_entity();
                p.update(cx, |p, cx| {
                    p.should_close(window, cx, move |cx| {
                        owner.upgrade().is_some_and(|w| {
                            !w.read(cx).clips_modal.active()
                                && !w.read(cx).library_pending(cx)
                                && !w.read(cx).opcode_draft(cx)
                                && !w.read(cx).performance_dirty(cx)
                                && !w.read(cx).project_properties_dirty(cx)
                                && !w.read(cx).score_editor_draft(cx)
                                && !w.read(cx).arrangement_editing(cx)
                                && !w.read(cx).effect_editing(cx)
                        })
                    })
                })
            }
            Playback::Editor(s, _) | Playback::SourceOnly(s) => {
                s.update(cx, |s, cx| s.should_close(window, cx))
            }
        }
    }

    pub(super) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.should_close(window, cx) {
            window.remove_window();
        }
    }

    pub(super) fn open_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking || !Self::owns_window(window, cx) {
            return;
        }
        self.picking = true;
        let selection = pick_project(cx);
        cx.spawn_in(window, async move |shell, cx| {
            let result = selection.await;
            _ = shell.update_in(cx, |shell, window, cx| {
                shell.picking = false;
                if !Self::owns_window(window, cx) {
                    return;
                }
                match result {
                    Ok(Some(path)) => {
                        crate::open_workbench(Input::from(ProjectEditor::open(path, true)), cx)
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
        if self.picking || !Self::owns_window(window, cx) || project.read(cx).history().is_none() {
            return;
        }
        let project = project.clone();
        if !self.settle_timeline_edits(window, cx) {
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
                if !Self::owns_window(window, cx) {
                    return;
                }
                match result {
                    Ok(None) => {}
                    Ok(Some(path))
                        if current
                            && !shell.opcode_draft(cx)
                            && !shell.performance_dirty(cx)
                            && !shell.project_properties_dirty(cx)
                            && !shell.score_editor_draft(cx)
                            && !shell.arrangement_editing(cx) =>
                    {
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
