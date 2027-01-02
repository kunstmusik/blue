//! Permission is for one repeat in the same project frame. Never run a
//! delayed command on behalf of a caller that has already cancelled a
//! gesture, released staged media or abandoned a close/save request.
use super::*;
use crate::history::Reset;
use std::time::{Duration, Instant};

#[derive(PartialEq)]
pub(super) enum Request {
    Apply,
    Track(String),
    Operation,
    Save,
    SaveAs(PathBuf),
}

impl Request {
    pub(super) fn for_command(command: &Command<'_>) -> Option<Self> {
        match command {
            Command::Apply => Some(Self::Apply),
            Command::ApplyTrack(target) => Some(Self::Track((*target).to_owned())),
            Command::Operation(..) => Some(Self::Operation),
            Command::Save => Some(Self::Save),
            Command::SaveAs(path) => Some(Self::SaveAs((*path).to_owned())),
            // Idle edits and tools must not open a user confirmation.
            Command::SettleText => None,
            Command::Tool(_) | Command::Undo | Command::Redo | Command::Discard => None,
        }
    }
}

pub(super) struct Permission {
    request: Request,
    frame: EntityId,
    revision: u64,
    issued: Instant,
    reset: Reset,
}

impl ProjectEditor {
    #[cfg(test)]
    pub(crate) fn set_test_history_limit(&mut self, bytes: usize) {
        self.session.set_test_byte_limit(bytes);
    }

    // A repeat of Save As or a prompted Apply has its own picker epoch.
    // Check the actual request, frame and source revision here. History
    // checks the proposed result and source token after fresh validation.
    pub(super) fn take_reset(
        &mut self,
        request: &Option<Request>,
        window: &Window,
        cx: &App,
    ) -> Option<Reset> {
        if let Some(permission) = self.reset_permission.take()
            && request.as_ref() == Some(&permission.request)
            && Some(permission.frame) == crate::window_content_id(window, cx)
            && self.revision == permission.revision
            && self.prompt.is_none()
            && permission.issued.elapsed() < Duration::from_secs(30)
        {
            return Some(permission.reset);
        }
        None
    }

    pub(super) fn request_reset(
        &mut self,
        request: Request,
        reset: Reset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(frame) = crate::window_content_id(window, cx) else {
            return;
        };
        let Some(snapshot) = self.begin_prompt(cx) else {
            return;
        };
        let owner = cx.weak_entity();
        let focus = window.focused(cx);
        let detail = format!(
            "“{}” needs about {} KiB of undo history. The limit is {} KiB.\n\nTo apply it without Undo and clear this project's undo and redo history, choose Allow Once and repeat the same action within 30 seconds. Nothing changes until you repeat it.",
            reset.label,
            reset.bytes.div_ceil(1024),
            reset.limit.div_ceil(1024),
        );
        let answer = window.prompt(
            PromptLevel::Warning,
            "Allow this edit to reset undo history?",
            Some(&detail),
            &["Cancel", "Allow Once"],
            cx,
        );
        let answer = crate::file_dialog::panel_question(answer, window, cx);
        window
            .spawn(cx, async move |cx| {
                let answer = answer.await;
                // The project can outlive a detached source frame.
                if !owner
                    .update(cx, |editor, cx| editor.finish_prompt(snapshot, cx))
                    .unwrap_or(false)
                {
                    return;
                }
                let _ = cx.update(|window, cx| {
                    if Some(frame) != crate::window_content_id(window, cx) {
                        return;
                    }
                    let _ = owner.update(cx, |editor, cx| {
                        if let Some(focus) = focus {
                            window.focus(&focus, cx);
                        }
                        if matches!(answer, Ok(1)) {
                            editor.reset_permission = Some(Permission {
                                request,
                                frame,
                                revision: editor.revision,
                                issued: Instant::now(),
                                reset,
                            });
                        }
                    });
                });
            })
            .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::{Command, ProjectEditor};
    use gpui_kit::{
        self as gpui, App, AppContext as _, EmptyView, TestAppContext, Window, component::Root,
    };

    #[gpui::test]
    fn disappearing_source_frame_releases_the_project_prompt(cx: &mut TestAppContext) {
        crate::test_support::init(cx);
        let mut project = None;
        let (_, view) = cx.add_window_view(|window, cx| {
            project = Some(cx.new(|cx| {
                let mut editor = ProjectEditor::untitled();
                editor.set_test_history_limit(256);
                editor.reset_draft(window, cx);
                editor
            }));
            Root::new(cx.new(|_| EmptyView), window, cx)
        });
        let project = project.unwrap();
        view.update(|window, cx| {
            let score = project.read(cx).draft.as_ref().unwrap().score.clone();
            score.update(cx, |editor, cx| editor.set_value(";changed", window, cx));
            project.update(cx, |editor, cx| {
                assert!(!editor.command(Command::Apply, |_| {}, window, cx));
                assert!(editor.prompt_active());
            });
            window.remove_window();
        });
        cx.simulate_prompt_answer("Allow Once");
        cx.run_until_parked();
        cx.read(|cx| {
            let editor = project.read(cx);
            assert!(!editor.prompt_active());
            assert!(editor.reset_permission.is_none());
            assert!(editor.pending(cx));
        });
    }

    #[gpui::test]
    fn saving_a_large_draft_requires_an_explicit_repeat_and_rejects_a_stale_answer(
        cx: &mut TestAppContext,
    ) {
        crate::test_support::init(cx);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("history.blue");
        std::fs::write(&path, crate::test_support::SINE).unwrap();
        let mut project = None;
        let (_, view) = cx.add_window_view(|window, cx| {
            project = Some(cx.new(|cx| {
                let mut editor = ProjectEditor::open(path.clone(), true);
                editor.session.set_test_byte_limit(4096);
                editor.reset_draft(window, cx);
                editor
            }));
            Root::new(cx.new(|_| EmptyView), window, cx)
        });
        let project = project.unwrap();
        let type_score = |window: &mut Window, cx: &mut App, value: &str| {
            let score = project.read(cx).draft.as_ref().unwrap().score.clone();
            score.update(cx, |editor, cx| {
                editor.set_value(value.to_owned(), window, cx)
            });
        };
        let save = |window: &mut Window, cx: &mut App| {
            project.update(cx, |editor, cx| {
                editor.command(Command::Save, |_| {}, window, cx)
            })
        };
        view.update(|window, cx| {
            type_score(window, cx, &";a".repeat(4096));
            assert!(!save(window, cx));
        });
        view.simulate_prompt_answer("Cancel");
        view.run_until_parked();
        view.update(|window, cx| {
            assert!(project.read(cx).pending(cx));
            assert!(project.read(cx).reset_permission.is_none());
            assert!(!save(window, cx));
            type_score(window, cx, &";b".repeat(4096));
        });
        view.simulate_prompt_answer("Allow Once");
        view.run_until_parked();
        view.update(|window, cx| {
            assert!(project.read(cx).reset_permission.is_none());
            assert!(!save(window, cx));
        });
        view.simulate_prompt_answer("Allow Once");
        view.run_until_parked();
        view.update(|window, cx| {
            assert!(project.read(cx).reset_permission.is_some());
            assert!(project.read(cx).pending(cx));
            assert_eq!(
                std::fs::read_to_string(&path).unwrap(),
                crate::test_support::SINE
            );
            assert!(save(window, cx));
            let history = project.read(cx).history().unwrap();
            assert_eq!(history.document().revision(), 1);
            assert_eq!(history.position().len, 0);
            assert!(!history.dirty());
            assert!(!project.read(cx).pending(cx));
        });
        assert!(
            std::fs::read_to_string(path)
                .unwrap()
                .contains(&";b".repeat(4096))
        );
    }
}
