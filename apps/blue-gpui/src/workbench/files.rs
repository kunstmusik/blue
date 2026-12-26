//! Native menus, project paths and file pickers shared by document and welcome windows.
use super::{Command, Input, Playback, ProjectEditor, Workbench};

mod examples;
mod sources;
use gpui_kit::{component::WindowExt, *};
#[cfg(test)]
pub(crate) use sources::{
    ExampleLibraryOverride, set_example_library_error, set_example_library_override,
};
pub(crate) use sources::{Prepared, Request, open_example, open_source};
use std::{future::Future, path::PathBuf};

fn items() -> [MenuItem; 18] {
    [
        MenuItem::action("New Project", crate::NewProject),
        MenuItem::action("Open for Editing…", crate::OpenProject),
        MenuItem::action("Open Example Project…", crate::OpenExample),
        MenuItem::action("Import CSD…", crate::ImportCsd),
        MenuItem::action("Import ORC/SCO…", crate::ImportOrcSco),
        MenuItem::action("Import MIDI File…", crate::ImportMidiFile),
        MenuItem::action("Open CSD Demo", crate::OpenDemo),
        MenuItem::separator(),
        MenuItem::action("Revert", crate::RevertProject),
        MenuItem::action("Save", crate::SaveProject),
        MenuItem::action("Save As…", crate::SaveAsProject),
        MenuItem::separator(),
        MenuItem::action("Render to Disk", crate::RenderToDisk),
        MenuItem::action("Render to Disk and Play", crate::RenderAndPlay),
        MenuItem::action("Render to Disk and Open", crate::RenderAndOpen),
        MenuItem::separator(),
        MenuItem::action("Close Project", crate::CloseProject),
        MenuItem::action("Close Window", crate::CloseWindow),
    ]
}

fn recent_projects_menu(recents: &[PathBuf]) -> Menu {
    if recents.is_empty() {
        return Menu::new("Recent Projects").items([MenuItem::Action {
            name: "No Recent Projects".into(),
            action: Box::new(crate::NoRecentProjects),
            os_action: None,
            checked: false,
            disabled: true,
        }]);
    }
    let slice = &recents[..recents.len().min(crate::recents::LIMIT)];
    let labels = crate::recents::menu_labels(slice);
    let mut items: Vec<MenuItem> = slice
        .iter()
        .zip(labels)
        .map(|(path, label)| {
            MenuItem::action(label, crate::OpenRecentProject { path: path.clone() })
        })
        .collect();
    items.push(MenuItem::separator());
    items.push(MenuItem::action("Clear Recent", crate::ClearRecentProjects));
    Menu::new("Recent Projects").items(items)
}

pub(crate) fn menu(recents: &[PathBuf]) -> Menu {
    let mut entries = Vec::from(items());
    let recent_pos = 15;
    entries.splice(
        recent_pos..recent_pos,
        [
            MenuItem::separator(),
            MenuItem::submenu(recent_projects_menu(recents)),
        ],
    );
    if !cfg!(target_os = "macos") {
        let settings_pos = entries.len() - 2;
        entries.splice(
            settings_pos..settings_pos,
            [
                MenuItem::action("Settings...", crate::ShowSettings),
                MenuItem::separator(),
            ],
        );
    }
    Menu::new("File").items(entries)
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

pub(crate) use super::file_drop::follow_external_drags;

pub(crate) fn open_path(path: PathBuf) -> Result<PathBuf, String> {
    if path.is_absolute() && crate::recovery::is_backup(&path) {
        return Ok(path);
    }
    project_path(path, false)
}

pub(crate) fn pick_project(
    project_folder: Option<PathBuf>,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = Result<Option<PathBuf>, String>> + 'static {
    let selection = crate::file_dialog::open_paths(
        crate::file_dialog::specs::PROJECT_OPEN
            .request()
            .project_folder(project_folder),
        window,
        cx,
    );
    async move {
        selection
            .await
            .map_err(|e| e.to_string())?
            .and_then(|mut paths| paths.pop())
            .map(open_path)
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
            super::offline::quit(cx);
            return;
        }
        cx.defer(move |cx| {
            for handle in windows {
                _ = handle.update(cx, |root, window, cx| {
                    let Ok(root) = root.downcast::<component::Root>() else {
                        return;
                    };
                    let view = crate::window_content(root.read(cx), cx);
                    if let Ok(shell) = view.clone().downcast::<Workbench>() {
                        shell.update(cx, |s, cx| s.close(window, cx));
                    } else if view.clone().downcast::<crate::welcome::Welcome>().is_ok() {
                        window.remove_window();
                    } else {
                        crate::settings::request_close(view.clone(), window, cx);
                        crate::about::request_close(view, window, cx);
                    }
                });
            }
        });
    }

    pub(super) fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.clips_modal.active()
            || self.warn_pending_manager_rename(window, cx)
            || self.project_has_modal(window, cx)
        {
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
                            !Self::frame_has_modal(w.read(cx).control_frames(), cx)
                                && !w.read(cx).clips_modal.active()
                                && !w.read(cx).library_pending(cx)
                                && !w.read(cx).opcode_draft(cx)
                                && !w.read(cx).performance_dirty(cx)
                                && !w.read(cx).auxiliary_draft(cx)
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

    pub(super) fn can_close_project(&self) -> bool {
        matches!(self.playback, Playback::Project(_))
    }

    pub(super) fn close_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.can_close_project() && Self::owns_window(window, cx) {
            if self.project_has_modal(window, cx) {
                self.warn_pending_manager_rename(window, cx);
                return;
            }
            window.activate_window();
            self.close(window, cx);
        }
    }

    pub(crate) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.should_close(window, cx) {
            window.remove_window();
        }
    }

    pub(super) fn open_recent_project(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if Self::owns_window(window, cx) {
            self.open_in_new_window(path, window, cx);
        }
    }

    /// A dropped project may come from a detached editor. It opens without
    /// any grant and leaves this window's project alone.
    pub(super) fn open_dropped_project(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.owns_project_window(window, cx) {
            self.open_in_new_window(path, window, cx);
        }
    }

    fn open_in_new_window(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking
            || window.has_active_prompt()
            || self.frame_prompt_active(cx)
            || self.project_has_modal(window, cx)
        {
            return;
        }
        match open_path(path) {
            Ok(path) if crate::recovery::is_backup(&path) => {
                crate::recovery::open_backup(path, window, cx)
            }
            Ok(path) => {
                let preview = ProjectEditor::open(path.clone(), true);
                if preview.history().is_some() {
                    crate::open_workbench(Input::from(preview), cx);
                } else {
                    let message = format!(
                        "Could not open {}.\n\n{}",
                        path.display(),
                        preview.diagnostics().join("\n")
                    );
                    crate::recovery::failed_open(path, message, window, cx);
                }
            }
            Err(message) => alert(&message, window, cx),
        }
    }

    pub(super) fn clear_recent_projects(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking || !Self::owns_window(window, cx) || self.project_has_modal(window, cx) {
            return;
        }
        let window_handle = window.window_handle();
        let owner = cx.weak_entity();
        crate::recents::clear(cx, move |cx| {
            _ = window_handle.update(cx, |_, window, cx| {
                _ = owner.update(cx, |_, cx| {
                    if Self::owns_window(window, cx) && !window.has_active_dialog(cx) {
                        alert("Could not clear recent projects. Try again.", window, cx);
                    }
                });
            });
        });
    }

    // WeakEntity::update_in resolves the window that last read this workbench,
    // which can be a detached frame. Use the prompt's own window context.
    // Callers must release project prompts first, even if the window or owner is gone.
    pub(super) fn finish_file_prompt(
        owner: WeakEntity<Self>,
        cx: &mut AsyncWindowContext,
        finish: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>),
    ) {
        let updated = cx.update(|window, cx| {
            _ = owner.update(cx, |shell, cx| {
                shell.picking = false;
                finish(shell, window, cx);
            });
        });
        if updated.is_err() {
            // A retained owner can outlive its native window.
            _ = owner.update(cx, |shell, _| shell.picking = false);
        }
    }

    pub(super) fn open_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking
            || !Self::owns_window(window, cx)
            || self.frame_prompt_active(cx)
            || window.has_active_prompt()
        {
            return;
        }
        self.picking = true;
        let project_folder = match &self.playback {
            Playback::Project(project) => project
                .read(cx)
                .directory()
                .map(std::path::Path::to_path_buf),
            _ => None,
        };
        let selection = pick_project(project_folder, window, cx);
        cx.spawn_in(window, async move |shell, cx| {
            let result = selection.await;
            Self::finish_file_prompt(shell, cx, |_, window, cx| {
                if !Self::owns_window(window, cx) {
                    return;
                }
                match result {
                    Ok(Some(path)) if crate::recovery::is_backup(&path) => {
                        crate::recovery::open_backup(path, window, cx)
                    }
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

    pub(super) fn open_example_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picking || !Self::owns_window(window, cx) || window.has_active_dialog(cx) {
            return;
        }
        self.picking = true;
        let owner = cx.weak_entity();
        open_example(window, cx, move |result, window, cx| {
            _ = owner.update(cx, |shell, cx| {
                shell.picking = false;
                if !Self::owns_window(window, cx) {
                    return;
                }
                match result {
                    Ok(Some(path)) => {
                        let preview = ProjectEditor::open(path.clone(), true);
                        if preview.history().is_some() {
                            crate::open_workbench(Input::from(preview), cx);
                        } else {
                            let message = format!(
                                "Could not open {}.\n\n{}",
                                path.display(),
                                preview.diagnostics().join("\n")
                            );
                            crate::recovery::failed_open(path, message, window, cx);
                        }
                    }
                    Ok(None) => {}
                    Err(error) => alert(&error, window, cx),
                }
            });
        });
    }

    pub(super) fn open_source(
        &mut self,
        request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.picking || !Self::owns_window(window, cx) || window.has_active_dialog(cx) {
            return;
        }
        self.picking = true;
        let project_folder = match &self.playback {
            Playback::Project(project) => project
                .read(cx)
                .directory()
                .map(std::path::Path::to_path_buf),
            _ => None,
        };
        let owner = cx.weak_entity();
        open_source(
            request,
            project_folder,
            window,
            cx,
            move |result, window, cx| {
                _ = owner.update(cx, |shell, cx| {
                    shell.picking = false;
                    if !Self::owns_window(window, cx) {
                        return;
                    }
                    match result {
                        Ok(Some(Prepared::Project(session))) => {
                            crate::open_workbench(Input::from(ProjectEditor::new(*session)), cx);
                        }
                        Ok(None) => {}
                        Err(error) => alert(&error, window, cx),
                    }
                });
            },
        );
    }

    pub(super) fn can_revert(editor: &ProjectEditor, cx: &App) -> bool {
        editor.path().is_some()
            && editor
                .history()
                .is_some_and(|h| h.dirty() || editor.pending(cx))
    }

    fn revert_blocked(&self, cx: &App) -> bool {
        self.offline.is_some()
            || self.clips_modal.active()
            || self.library_pending(cx)
            || self.competing_project_draft(cx)
            || self.timeline_renaming(cx)
            || self.arrangement_editing(cx)
            || self.effect_editing(cx)
    }

    pub(super) fn revert_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Playback::Project(project) = &self.playback else {
            return;
        };
        if self.picking
            || self.project_has_modal(window, cx)
            || !Self::owns_window(window, cx)
            || !Self::can_revert(project.read(cx), cx)
        {
            return;
        }
        if self.revert_blocked(cx) {
            alert(
                "Finish other pending edits before reverting the project.",
                window,
                cx,
            );
            return;
        }
        let project = project.clone();
        let Some(snapshot) = project.update(cx, |p, cx| p.begin_prompt(cx)) else {
            return;
        };
        self.picking = true;
        let answer = window.prompt(
            PromptLevel::Warning,
            "Are you sure you want to revert to the last saved version of this project?",
            Some("You will lose your current work if you proceed."),
            &["Revert", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |owner, cx| {
            let answer = answer.await;
            let current = project.update(cx, |p, cx| p.finish_prompt(snapshot, cx));
            Self::finish_file_prompt(owner, cx, |shell, window, cx| {
                if !matches!(answer, Ok(0))
                    || shell.project_has_modal(window, cx)
                    || !Self::owns_window(window, cx)
                {
                    return;
                }
                if !current
                    || shell.revert_blocked(cx)
                    || !matches!(&shell.playback, Playback::Project(active) if active == &project)
                {
                    alert(
                        "The project changed while confirming Revert. Try again.",
                        window,
                        cx,
                    );
                    return;
                }
                // Validate a detached replacement before stopping the old session.
                match project.read(cx).reload_from_disk() {
                    Err(error) => alert(&error, window, cx),
                    Ok(replacement) => {
                        shell.retire_project(cx.entity_id(), cx);
                        project.update(cx, |editor, cx| editor.recovery.retire(cx));
                        crate::replace_project(replacement, window, cx);
                    }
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
            .save_directory()
            .map(PathBuf::from)
            .or_else(std::env::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let source = project.read(cx).source_directory();
        let executor = cx.background_executor().clone();
        let name = project.read(cx).save_name().to_owned();
        let selection = crate::file_dialog::save_path(
            crate::file_dialog::specs::PROJECT_SAVE
                .request()
                .starting_folder(Some(directory))
                .suggested_name(Some(&name)),
            window,
            cx,
        );
        let owner = cx.entity_id();
        cx.spawn_in(window, async move |shell, cx| {
            let mut result = selection
                .await
                .map_err(|e| e.to_string())
                .and_then(|selection| selection.map(|path| project_path(path, true)).transpose());
            if let (Ok(Some(path)), Some(source)) = (&result, source) {
                let path = path.clone();
                match executor.spawn(async move { source.save_changes_base(&path) }).await {
                    Ok(true) => {
                        let reply = cx.update(|window, cx| {
                            (crate::window_content_id(window, cx) == Some(owner)).then(|| {
                                window.prompt(
                                    PromptLevel::Warning,
                                    "Save in a Different Folder?",
                                    Some("Relative media, includes, and other resources will resolve from the new folder. Copy or relink any files the project needs."),
                                    &["Cancel", "Save"],
                                    cx,
                                )
                            })
                        });
                        let confirmed = match reply {
                            Ok(Some(answer)) => matches!(answer.await, Ok(1)),
                            _ => false,
                        };
                        if !confirmed {
                            result = Ok(None);
                        }
                    }
                    Ok(false) => {}
                    Err(error) => result = Err(error.to_string()),
                }
            }
            let current = project.update(cx, |p, cx| p.finish_prompt(snapshot, cx));
            Self::finish_file_prompt(shell, cx, |shell, window, cx| {
                if !Self::owns_window(window, cx)
                    || !matches!(&shell.playback, Playback::Project(active) if active == &project)
                {
                    return;
                }
                match result {
                    Ok(None) => {}
                    Ok(Some(path))
                        if current
                            && !shell.opcode_draft(cx)
                            && !shell.performance_dirty(cx)
                            && !shell.auxiliary_draft(cx)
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
