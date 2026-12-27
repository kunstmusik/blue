//! An answer applies to one owner and one file. Keep the selected editor
//! detached until the last check, including any intervening Save As.
use super::super::close::Intent;
use super::{
    Input, Owner, Playback, ProjectEditor, Signal, Startup, Step, Workbench, activate, available,
    matching_owner, open_window, owners, project_target, recovery, warning,
};
use crate::workbench::file_drop::window_owner;
use gpui_kit::*;
use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

pub(super) struct Review {
    selected: PathBuf,
    path: PathBuf,
    pub(super) original: Arc<same_file::Handle>,
}

impl Review {
    pub(super) fn capture(selected: PathBuf, path: &Path) -> Option<Self> {
        if !path.is_file() {
            return None;
        }
        Some(Self {
            selected,
            path: path.to_owned(),
            original: Arc::new(same_file::Handle::from_path(path).ok()?),
        })
    }

    pub(super) fn same_target(&self) -> bool {
        project_target(self.selected.clone()).ok().as_ref() == Some(&self.path)
            && self.path.is_file()
            && same_file::Handle::from_path(&self.path)
                .is_ok_and(|current| current == *self.original)
    }

    async fn check(
        self,
        source: EntityId,
        expected: Option<Owner>,
        xml: Option<Arc<str>>,
        cx: &mut AsyncWindowContext,
        release: impl FnOnce(&mut AsyncWindowContext) -> bool,
    ) -> Option<Self> {
        let Ok(snapshot) = cx.update(|w, cx| owners(w, cx)) else {
            release(cx);
            return None;
        };
        let (review, snapshot, unchanged) = cx
            .background_executor()
            .spawn(async move {
                let unchanged = self.same_target()
                    && xml.is_none_or(|xml| {
                        std::fs::read(&self.path).is_ok_and(|bytes| bytes == xml.as_bytes())
                            && self.same_target()
                    });
                let current = matching_owner(&self.path, &snapshot, source) == expected.as_ref();
                (self, snapshot, unchanged.then_some(current))
            })
            .await;
        // The owner remains reserved while disk identity is checked. Release
        // the reservation before presenting a warning or starting Close.
        if !release(cx)
            || !cx
                .update(|w, cx| {
                    crate::window_content_id(w, cx) == Some(source) && owners(w, cx) == snapshot
                })
                .ok()?
        {
            return None;
        }
        match unchanged {
            Some(true) => Some(review),
            Some(false) => None,
            None => {
                if let Ok(task) = cx.update(|w, cx| {
                    warning(
                        source,
                        &format!(
                            "The selected file changed. Open it again.\n{}",
                            review.path.display()
                        ),
                        w,
                        cx,
                    )
                }) {
                    task.await;
                }
                None
            }
        }
    }
}

pub(super) enum Choice {
    Existing(Owner),
    New {
        editor: Box<ProjectEditor>,
        current: Owner,
        more: bool,
        skip_sibling: bool,
    },
}

fn label(owner: &Owner) -> String {
    let file = owner
        .path
        .as_deref()
        .map_or_else(|| "Untitled".to_owned(), |p| p.display().to_string());
    if owner.editable {
        file
    } else {
        format!("{file} (read-only)")
    }
}

// A ProjectEditor prompt temporarily removes the inspector binding. Open
// must leave its inputs alone until Close can validate and settle them.
fn opening_state(shell: &Workbench, cx: &App) -> Option<impl PartialEq + 'static + use<>> {
    let Playback::Project(project) = &shell.playback else {
        return None;
    };
    let editor = project.read(cx);
    Some((
        project.entity_id(),
        editor.path().map(Path::to_owned),
        editor
            .document()
            .map(|d| (d.document_id().to_owned(), d.revision())),
        editor.history().is_some_and(|h| h.dirty()),
        editor.prompt_epoch(),
        editor.draft_snapshot(cx),
        (
            editor.score_selection().to_vec(),
            editor.inspected_placement(),
            editor.inspected_source_row().map(str::to_owned),
            editor
                .inspected_bin()
                .map(|(slot, id)| (slot.clone(), id.to_owned())),
            editor
                .inspected_live_cell()
                .map(|(slot, id)| (*slot, id.to_owned())),
            editor.selected_instrument().map(str::to_owned),
            editor.selected_track_clip().map(str::to_owned),
        ),
        (
            shell.property_draft(cx),
            shell.competing_project_draft(cx),
            shell.timeline_renaming(cx),
            shell.project_code_composing(cx),
            shell.arrangement_editing(cx),
            shell.effect_editing(cx),
            shell.library_pending(cx),
        ),
    ))
}

pub(super) fn decide(
    source: EntityId,
    review: Review,
    choice: Choice,
    window: &mut Window,
    cx: &mut App,
) -> Step {
    let (title, detail, buttons): (_, _, &[&str]) = match &choice {
        Choice::Existing(owner) if owner.id == source => {
            return Step::Question(warning(
                source,
                &format!("This project is already open here.\n{}", label(owner)),
                window,
                cx,
            ));
        }
        Choice::Existing(owner) => (
            "This project is already open in another window.",
            label(owner),
            &["Cancel", "Switch to Project"],
        ),
        Choice::New { current, more, .. } => {
            let batch = if *more {
                "\n\nAdditional new projects will open in separate windows."
            } else {
                ""
            };
            (
                "Where do you want to open this project?",
                format!(
                    "Open: {}\nCurrent project: {}{batch}",
                    review.path.display(),
                    label(current)
                ),
                &["Cancel", "Open in New Window", "Replace Current Project"],
            )
        }
    };
    let Some(claim) = recovery::claim_question(Some(source), window, cx) else {
        return Step::Stop;
    };
    let snapshot = window_owner(window, cx).and_then(|shell| opening_state(shell.read(cx), cx));
    let answer = window.prompt(PromptLevel::Info, title, Some(&detail), buttons, cx);
    Step::Decision(window.spawn(cx, async move |cx| {
        let answer = answer.await.ok();
        let (expected, xml) = match &choice {
            Choice::Existing(owner) => (Some(owner.clone()), None),
            Choice::New { editor, .. } => (None, editor.recovery_base()),
        };
        let release = move |cx: &mut AsyncWindowContext| {
            drop(claim);
            cx.update(|w, cx| {
                crate::window_content_id(w, cx) == Some(source)
                    && snapshot
                        == window_owner(w, cx).and_then(|shell| opening_state(shell.read(cx), cx))
            })
            .unwrap_or(false)
        };
        if !matches!(answer, Some(1 | 2)) {
            return (release(cx)
                && matches!(answer, Some(0))
                && matches!(choice, Choice::Existing(_)))
            .then_some(source);
        }
        let review = review.check(source, expected, xml, cx, release).await?;
        let action = cx
            .update(|w, cx| {
                if !available(source, w, cx) {
                    return None;
                }
                match (choice, answer) {
                    (Choice::Existing(owner), Some(1)) => {
                        activate(owner.window, w, cx);
                        Some(Task::ready(Some(source)))
                    }
                    (
                        Choice::New {
                            editor,
                            skip_sibling,
                            ..
                        },
                        Some(1),
                    ) => {
                        let opened = open_window(*editor, skip_sibling, source, w, cx);
                        Some(w.spawn(cx, async move |_| {
                            opened.await;
                            Some(source)
                        }))
                    }
                    (
                        Choice::New {
                            editor,
                            current,
                            skip_sibling,
                            ..
                        },
                        Some(2),
                    ) => {
                        let shell = window_owner(w, cx)?;
                        if !owners(w, cx).contains(&current) {
                            return None;
                        }
                        let signal = Rc::new(Signal::default());
                        let published = Rc::new(Cell::new(None));
                        let replacement = Replacement {
                            editor,
                            review,
                            published: published.clone(),
                            startup: Startup {
                                signal: signal.clone(),
                                skip_sibling,
                            },
                        };
                        shell.update(cx, |shell, cx| {
                            shell.request_close(Intent::Replace(replacement), w, cx)
                        });
                        Some(w.spawn(cx, async move |_| {
                            signal.until(std::future::pending()).await;
                            published.get()
                        }))
                    }
                    _ => None,
                }
            })
            .ok()??;
        action.await
    }))
}

// Dropping an unapproved intent releases Startup with no successor. This
// also ends a batch on a cancelled save picker or a failed library save.
pub(in crate::workbench::files) struct Replacement {
    editor: Box<ProjectEditor>,
    review: Review,
    published: Rc<Cell<Option<EntityId>>>,
    startup: Startup,
}

impl Replacement {
    pub(in crate::workbench::files) fn approved(
        self,
        shell: &Workbench,
        window: &mut Window,
        cx: &mut Context<Workbench>,
    ) {
        let Playback::Project(project) = &shell.playback else {
            return;
        };
        let project = project.clone();
        if !shell.close_ready(window, cx) {
            return;
        }
        let snapshot = opening_state(shell, cx);
        let Some(claim) = recovery::claim_project_question(project.entity_id(), cx) else {
            return;
        };
        let source = cx.entity_id();
        cx.spawn_in(window, async move |owner, cx| {
            let checked = self
                .review
                .check(source, None, self.editor.recovery_base(), cx, |cx| {
                    drop(claim);
                    cx.update(|w, cx| {
                        snapshot
                            == window_owner(w, cx)
                                .and_then(|shell| opening_state(shell.read(cx), cx))
                    })
                    .unwrap_or(false)
                })
                .await;
            if checked.is_none() {
                return;
            }
            _ = cx.update(|window, cx| {
                _ = owner.update(cx, |shell, cx| {
                    if !Workbench::owns_window(window, cx)
                        || !shell.close_ready(window, cx)
                        || !matches!(&shell.playback, Playback::Project(p) if p == &project)
                    {
                        return;
                    }
                    shell.retire_document(cx);
                    self.published
                        .set(Some(install(*self.editor, self.startup, window, cx)));
                });
            });
        })
        .detach();
    }
}

pub(super) fn install(
    editor: ProjectEditor,
    startup: Startup,
    window: &mut Window,
    cx: &mut App,
) -> EntityId {
    let view =
        cx.new(|cx| Workbench::new_with_startup(Input::from(editor), Some(startup), window, cx));
    let next = view.entity_id();
    crate::replace_document_content(view.into(), window, cx);
    next
}
