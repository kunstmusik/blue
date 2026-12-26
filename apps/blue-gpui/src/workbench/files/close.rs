//! One close intent follows the decision through optional Save As. A Quit
//! pass advances only when its current owner has actually agreed to close.
use super::{Command, Playback, Workbench};
use gpui_kit::*;
use std::rc::{Rc, Weak};

pub(super) enum Intent {
    Window,
    Project,
    Replace(super::navigation::Replacement),
    Quit(Quit),
}

struct ActiveQuit(Weak<()>);
impl Global for ActiveQuit {}

pub(super) struct Quit {
    _lease: Rc<()>,
    projects: Vec<(AnyWindowHandle, EntityId)>,
    others: Vec<(AnyWindowHandle, EntityId)>,
}

fn content(root: AnyView, cx: &App) -> Option<AnyView> {
    let root = root.downcast::<component::Root>().ok()?;
    Some(crate::window_content(root.read(cx), cx))
}

impl Quit {
    fn active(cx: &App) -> bool {
        cx.try_global::<ActiveQuit>()
            .is_some_and(|active| active.0.upgrade().is_some())
    }

    fn advance(mut self, cx: &mut App) {
        // Leave the current window update before focusing another owner.
        cx.defer(move |cx| {
            if let Some((handle, owner)) = self.projects.pop() {
                _ = handle.update(cx, |root, window, cx| {
                    let Some(view) = content(root, cx).filter(|view| view.entity_id() == owner)
                    else {
                        return;
                    };
                    if let Ok(shell) = view.downcast::<Workbench>() {
                        window.activate_window();
                        shell.update(cx, |shell, cx| {
                            shell.request_close(Intent::Quit(self), window, cx)
                        });
                    }
                });
                return;
            }
            // Standalone CSD and settings windows have independent close
            // policies. Never dismiss a replacement or an unvisited project.
            for (handle, owner) in self.others {
                _ = handle.update(cx, |root, window, cx| {
                    let Some(view) = content(root, cx).filter(|view| view.entity_id() == owner)
                    else {
                        return;
                    };
                    if window.has_active_prompt() {
                        return;
                    }
                    if view.clone().downcast::<Workbench>().is_ok()
                        || view
                            .clone()
                            .downcast::<crate::welcome::Welcome>()
                            .is_ok_and(|w| !w.read(cx).picking)
                    {
                        crate::close_document_window(view, window, cx);
                    } else {
                        crate::settings::request_close(view.clone(), window, cx);
                        crate::about::request_close(view, window, cx);
                    }
                });
            }
        });
    }
}

impl Workbench {
    pub(crate) fn quit(cx: &mut App) {
        if Quit::active(cx) {
            return;
        }
        if cx.windows().is_empty() {
            super::super::offline::quit(cx);
            return;
        }
        let lease = Rc::new(());
        cx.set_global(ActiveQuit(Rc::downgrade(&lease)));
        cx.defer(move |cx| {
            let mut pass = Quit {
                _lease: lease,
                projects: Vec::new(),
                others: Vec::new(),
            };
            for handle in cx.windows() {
                let Ok((view, prompting)) = handle.update(cx, |root, window, cx| {
                    (content(root, cx), window.has_active_prompt())
                }) else {
                    return;
                };
                if prompting
                    || view
                        .as_ref()
                        .is_some_and(|v| crate::recovery::question_pending(v.entity_id(), cx))
                {
                    return;
                }
                let Some(view) = view else { continue };
                let item = (handle, view.entity_id());
                if let Ok(owner) = view.downcast::<Workbench>()
                    && owner.read(cx).can_close_project()
                {
                    // Do not race an existing close or save in a different frame.
                    let shell = owner.read(cx);
                    if shell.retired
                        || shell.picking
                        || shell.frame_prompt_active(cx)
                        || shell.script_prompt_open(cx)
                    {
                        return;
                    }
                    pass.projects.push(item);
                } else {
                    pass.others.push(item);
                }
            }
            pass.advance(cx);
        });
    }

    pub(in crate::workbench) fn can_close_project(&self) -> bool {
        matches!(self.playback, Playback::Project(_))
    }

    pub(in crate::workbench) fn close_project(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.retired && self.can_close_project() && Self::owns_window(window, cx) {
            window.activate_window();
            self.request_close(Intent::Project, window, cx);
        }
    }

    pub(crate) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.should_close(window, cx) {
            window.remove_window();
        }
    }

    // Native close must return true synchronously only for clean windows.
    pub(in crate::workbench) fn should_close(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.request_close(Intent::Window, window, cx)
    }

    pub(in crate::workbench) fn close_prompt_busy(&self, window: &Window, cx: &mut App) -> bool {
        window.has_active_prompt()
            || self.script_prompt_open(cx)
            || self.control_frames().into_iter().any(|handle| {
                handle
                    .update(cx, |_, sibling, _| sibling.has_active_prompt())
                    .unwrap_or(true)
            })
    }

    pub(super) fn request_close(
        &mut self,
        intent: Intent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.retired
            || !Self::owns_window(window, cx)
            || self.close_prompt_busy(window, cx)
            || (self.can_close_project() && !matches!(intent, Intent::Quit(_)) && Quit::active(cx))
            || self.picking
            || self.frame_prompt_active(cx)
            || self.warn_pending_manager_rename(window, cx)
            || self.project_has_modal(window, cx)
        {
            return false;
        }
        if self.library_pending(cx) {
            self.resolve_library_drafts(window, cx, move |owner, window, cx| {
                if owner.request_close(intent, window, cx) {
                    window.remove_window();
                }
            });
            return false;
        }
        if !self.settle_timeline_edits(window, cx) {
            return false;
        }
        let project = match &self.playback {
            Playback::Project(p) => p.clone(),
            Playback::Editor(s, _) | Playback::SourceOnly(s) => {
                return s.update(cx, |s, cx| s.should_close(window, cx));
            }
        };
        let editor = project.read(cx);
        if !editor.pending(cx) && !editor.history().is_some_and(|h| h.dirty()) {
            if matches!(intent, Intent::Window) {
                return true;
            }
            self.finish_close(intent, window, cx);
            return false;
        }
        let detail = editor.path().map_or_else(
            || "This project has not been saved yet.".to_owned(),
            |path| format!("File: {}", path.display()),
        );
        let Some(snapshot) = project.update(cx, |p, cx| p.begin_prompt(cx)) else {
            return false;
        };
        let answer = window.prompt(
            PromptLevel::Warning,
            "Save changes before proceeding?",
            Some(&detail),
            // AppKit initially focuses the last non-cancel choice for Space.
            &["Cancel", "Don't Save", "Save"],
            cx,
        );
        cx.spawn_in(window, async move |owner, cx| {
            let answer = answer.await;
            if !project.update(cx, |p, cx| p.finish_prompt(snapshot, cx)) {
                return;
            }
            _ = cx.update(|window, cx| {
                _ = owner.update(cx, |shell, cx| {
                    if !Self::owns_window(window, cx)
                        || !matches!(&shell.playback, Playback::Project(p) if p == &project)
                        || !shell.close_ready(window, cx)
                    {
                        return;
                    }
                    match answer {
                        Ok(2) if project.read(cx).path().is_none() => {
                            shell.pick_save_as(Some(intent), window, cx)
                        }
                        Ok(2) if shell.apply_project_command(Command::Save, window, cx) => {
                            shell.finish_close(intent, window, cx)
                        }
                        Ok(1) => shell.finish_close(intent, window, cx),
                        _ => {}
                    }
                });
            });
        })
        .detach();
        false
    }

    pub(super) fn close_ready(&self, window: &mut Window, cx: &mut App) -> bool {
        !self.retired
            && !self.close_prompt_busy(window, cx)
            && !self.picking
            && !self.project_has_modal(window, cx)
            && !self.frame_prompt_active(cx)
            && !self.library_pending(cx)
            && !self.project_code_composing(cx)
            && !self.competing_project_draft(cx)
            && !self.timeline_renaming(cx)
            && !self.arrangement_editing(cx)
            && !self.effect_editing(cx)
    }

    pub(super) fn retire_document(&mut self, cx: &mut Context<Self>) {
        if let Playback::Project(project) = &self.playback {
            project.update(cx, |p, cx| p.recovery.retire(cx));
        }
        self.retire_project(cx.entity_id(), cx);
    }

    pub(super) fn finish_close(
        &mut self,
        intent: Intent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Intent::Replace(replacement) = intent {
            // Approval is provisional until the selected file and all
            // document owners have been checked again after the last save.
            replacement.approved(self, window, cx);
            return;
        }
        self.retire_document(cx);
        if matches!(intent, Intent::Project)
            && !cx
                .windows()
                .into_iter()
                .filter(|h| *h != self.main_window)
                .any(|handle| {
                    handle
                        .update(cx, |root, _, cx| {
                            content(root, cx)
                                .and_then(|view| view.downcast::<Workbench>().ok())
                                .is_some_and(|w| w.read(cx).can_close_project())
                        })
                        .unwrap_or(false)
                })
        {
            crate::return_to_welcome(window, cx);
            return;
        }
        window.remove_window();
        if let Intent::Quit(pass) = intent {
            pass.advance(cx);
        }
    }
}
