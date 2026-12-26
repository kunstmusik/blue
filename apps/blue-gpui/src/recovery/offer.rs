//! Claim each abandoned record while asking. Closing the prompt or its
//! owning window releases the lock and leaves the copy for another launch.
use super::{Location, Recovery, sidecar, store};
use crate::{
    Input,
    project::{ProjectEditor, ProjectSession},
};
use gpui_kit::*;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

enum Candidate {
    Private(store::Record),
    Sibling(Box<sidecar::Backup>, Box<ProjectSession>),
}

impl Candidate {
    fn sibling(path: &Path) -> Result<Option<Self>, String> {
        let Some(backup) = sidecar::read(path).map_err(|e| e.to_string())? else {
            return Ok(None);
        };
        let session = ProjectSession::recovered(backup.xml.clone())?;
        Ok(Some(Self::Sibling(Box::new(backup), Box::new(session))))
    }

    fn detail(&self) -> String {
        let record = match self {
            Self::Sibling(backup, _) => return backup.detail(),
            Self::Private(record) => record,
        };
        let name = record
            .original
            .as_deref()
            .map_or_else(|| "Untitled".to_owned(), |p| p.display().to_string());
        let minutes = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            .saturating_sub(record.timestamp)
            / 60;
        let when = if minutes == 0 {
            "Saved within the last minute".into()
        } else if minutes < 60 {
            format!("Saved {minutes} min ago")
        } else {
            format!("Saved {} h ago", minutes / 60)
        };
        format!(
            "{name}\n{when}\n\nOpen a separate unsaved copy. Use Save As to keep it. The original file will stay unchanged."
        )
    }

    async fn recover(self, cx: &mut AsyncWindowContext) -> Result<ProjectEditor, String> {
        match self {
            Self::Sibling(backup, session) => {
                let original = cx
                    .background_executor()
                    .spawn(async move { backup.verify().map(|()| backup.original) })
                    .await
                    .map_err(|e| {
                        format!("The recovery copy or original changed. Open it again.\n{e}")
                    })?;
                let mut editor = ProjectEditor::new(*session);
                editor.recovery.original = Some(original.clone());
                editor.recovery.save_hint = Some(original);
                Ok(editor)
            }
            Self::Private(record) => {
                let session = ProjectSession::recovered(record.xml)?;
                let mut editor = ProjectEditor::new(session);
                let mut recovery = Recovery {
                    original: record.original,
                    ..Recovery::default()
                };
                std::sync::Arc::get_mut(&mut recovery.current)
                    .and_then(|state| state.get_mut().ok())
                    .ok_or("Recovery is unavailable.")?
                    .private = Some(record.lease);
                editor.recovery = recovery;
                Ok(editor)
            }
        }
    }
}

fn discover_copies(root: Option<PathBuf>, file: Option<PathBuf>) -> (Vec<Candidate>, bool) {
    let mut copies = Vec::new();
    let mut issue = false;
    if let Some(root) = root {
        match store::scan(&root) {
            Ok(scan) => {
                issue = scan.damaged > 0 || scan.deferred > 0;
                copies.extend(scan.records.into_iter().map(Candidate::Private));
            }
            Err(_) => issue = true,
        }
    }
    if let Some(path) = file {
        match Candidate::sibling(&path) {
            Ok(Some(Candidate::Sibling(backup, session))) => {
                let already_offered = copies.iter().any(|c| {
                    matches!(c, Candidate::Private(record)
                        if record.original.as_ref() == Some(&path) && record.xml == backup.xml)
                });
                if !already_offered {
                    copies.push(Candidate::Sibling(backup, session));
                }
            }
            Err(_) => issue = true,
            _ => {}
        }
    }
    (copies, issue)
}

pub(crate) fn discover(
    file: Option<&Path>,
    initiating: EntityId,
    window: &mut Window,
    cx: &mut App,
) {
    discover_then(file, initiating, window, cx, |_, _| {});
}

/// Finish startup questions in order on the opening window.
pub(crate) fn discover_then(
    file: Option<&Path>,
    initiating: EntityId,
    window: &mut Window,
    cx: &mut App,
    ready: impl FnOnce(&mut Window, &mut App) + 'static,
) {
    if !cx.has_global::<Location>() {
        window.defer(cx, ready);
        return;
    }
    let location = cx.global_mut::<Location>();
    let root = (!location.scanned).then(|| location.root.clone());
    location.scanned = true;
    if root.is_none() && file.is_none() {
        window.defer(cx, ready);
        return;
    }
    let startup = root.is_some();
    let project = file.map(Path::to_owned);
    let file = project.clone();
    let task = cx
        .background_executor()
        .spawn(async move { discover_copies(root, file) });
    window.defer(cx, move |window, cx| {
        let owner = Some(initiating);
        if crate::window_content_id(window, cx) != owner {
            return;
        }
        window
            .spawn(cx, async move |cx| {
                let (copies, issue) = task.await;
                offer(copies, issue, owner, cx).await;
                super::cleanup::review(startup, project, owner, cx).await;
                let _ = cx.update(ready);
            })
            .detach();
    });
}

pub(crate) fn failed_open(file: PathBuf, message: String, window: &mut Window, cx: &mut App) {
    check_backup(file, Some(message), window, cx);
}

pub(crate) fn open_backup(file: PathBuf, window: &mut Window, cx: &mut App) {
    check_backup(file, None, window, cx);
}

fn check_backup(file: PathBuf, failure: Option<String>, window: &mut Window, cx: &mut App) {
    let owner = crate::window_content_id(window, cx);
    let task = cx.background_executor().spawn(async move {
        match Candidate::sibling(&file) {
            Ok(Some(copy)) => Ok(copy),
            Ok(None) => Err(failure.unwrap_or_else(|| "No recovery copy available.".into())),
            Err(error) => {
                let context = failure.map_or_else(String::new, |message| format!("{message}\n\n"));
                Err(format!(
                    "{context}Cannot recover from {}.\n{error}",
                    file.display()
                ))
            }
        }
    });
    window
        .spawn(cx, async move |cx| match task.await {
            Ok(copy) => offer(vec![copy], false, owner, cx).await,
            Err(message) => {
                if let Ok(Some((_claim, prompt))) = cx.update(|window, cx| {
                    let lease = super::question::claim(owner, window, cx)?;
                    Some((
                        lease,
                        window.prompt(
                            PromptLevel::Warning,
                            "Blue project",
                            Some(&message),
                            &["OK"],
                            cx,
                        ),
                    ))
                }) {
                    let _ = prompt.await;
                }
            }
        })
        .detach();
}

async fn offer(
    copies: Vec<Candidate>,
    mut issue: bool,
    owner: Option<EntityId>,
    cx: &mut AsyncWindowContext,
) {
    if copies.is_empty() && !issue {
        return;
    }
    let Ok(Some(_claim)) = cx.update(|window, cx| super::question::claim(owner, window, cx)) else {
        return;
    };
    for candidate in copies {
        let Ok(Some(prompt)) = cx.update(|window, cx| {
            if owner != crate::window_content_id(window, cx) {
                return None;
            }
            let choices: &[&str] = if matches!(candidate, Candidate::Private(_)) {
                &["Later", "Discard Copy", "Recover", "Cancel"]
            } else {
                &["Cancel", "Recover"]
            };
            Some(window.prompt(
                PromptLevel::Warning,
                "Recover unsaved project changes?",
                Some(&candidate.detail()),
                choices,
                cx,
            ))
        }) else {
            return;
        };
        let Ok(reply) = prompt.await else { return };
        if !cx
            .update(|window, cx| owner == crate::window_content_id(window, cx))
            .unwrap_or(false)
        {
            return;
        }
        let recover = if matches!(candidate, Candidate::Private(_)) {
            2
        } else {
            1
        };
        match reply {
            index if index == recover => match candidate.recover(cx).await {
                Ok(project) => {
                    let _ = cx.update(|window, cx| {
                        if owner == crate::window_content_id(window, cx) {
                            crate::open_workbench(Input::from(project), cx);
                        }
                    });
                }
                Err(error) => {
                    if let Ok(Some(warning)) = cx.update(|window, cx| {
                        (owner == crate::window_content_id(window, cx)).then(|| {
                            window.prompt(
                                PromptLevel::Warning,
                                "Could not recover project",
                                Some(&error),
                                &["OK"],
                                cx,
                            )
                        })
                    }) {
                        let _ = warning.await;
                    }
                }
            },
            1 => {
                if let Candidate::Private(store::Record { mut lease, .. }) = candidate {
                    issue |= cx
                        .background_executor()
                        .spawn(async move { lease.retire().is_err() })
                        .await;
                }
            }
            _ => {}
        }
    }
    if issue && let Ok(Some(warning)) = cx.update(|window,cx| {
        (owner == crate::window_content_id(window,cx)).then(|| window.prompt(
            PromptLevel::Warning, "Some recovery copies need attention",
            Some("Blue kept unreadable or deferred copies. Check the Recovery folder and any .blue~ file beside the original."),
            &["OK"],cx))
    }) {
        let _ = warning.await;
    }
}
