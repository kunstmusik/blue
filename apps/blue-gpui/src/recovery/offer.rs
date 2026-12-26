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

struct Candidate {
    original: Option<PathBuf>,
    lease: Option<store::Lease>,
    timestamp: Option<u64>,
    xml: String,
}

impl Candidate {
    fn detail(&self) -> String {
        let name = self
            .original
            .as_deref()
            .map_or_else(|| "Untitled".to_owned(), |p| p.display().to_string());
        let when = self.timestamp.map_or_else(
            || "Newer .blue~ backup".into(),
            |t| {
                let minutes = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs()
                    .saturating_sub(t)
                    / 60;
                if minutes == 0 {
                    "Saved within the last minute".into()
                } else if minutes < 60 {
                    format!("Saved {minutes} min ago")
                } else {
                    format!("Saved {} h ago", minutes / 60)
                }
            },
        );
        format!(
            "{name}\n{when}\n\nOpen a separate unsaved copy. Use Save As to keep it. The original file will stay unchanged."
        )
    }
    fn recover(self) -> Result<ProjectEditor, String> {
        let session = ProjectSession::recovered(self.xml)?;
        let mut editor = ProjectEditor::new(session);
        let mut recovery = Recovery {
            original: self.original,
            ..Recovery::default()
        };
        std::sync::Arc::get_mut(&mut recovery.current)
            .and_then(|state| state.get_mut().ok())
            .ok_or("Recovery is unavailable.")?
            .private = self.lease;
        editor.recovery = recovery;
        Ok(editor)
    }
}

fn discover_copies(root: Option<PathBuf>, file: Option<PathBuf>) -> (Vec<Candidate>, bool) {
    let mut copies = Vec::new();
    let mut issue = false;
    if let Some(root) = root {
        match store::scan(&root) {
            Ok(scan) => {
                issue = scan.damaged > 0 || scan.deferred > 0;
                for record in scan.records {
                    copies.push(Candidate {
                        original: record.original,
                        timestamp: Some(record.timestamp),
                        xml: record.xml,
                        lease: Some(record.lease),
                    });
                }
            }
            Err(_) => issue = true,
        }
    }
    if let Some(path) = file
        && let Ok(Some(xml)) = sidecar::newer(&path)
        && !copies
            .iter()
            .any(|c| c.original.as_ref() == Some(&path) && c.xml == xml)
    {
        copies.push(Candidate {
            original: Some(path),
            timestamp: None,
            xml,
            lease: None,
        });
    }
    (copies, issue)
}

pub(crate) fn discover(
    file: Option<&Path>,
    initiating: EntityId,
    window: &mut Window,
    cx: &mut App,
) {
    if !cx.has_global::<Location>() {
        return;
    }
    let location = cx.global_mut::<Location>();
    let root = (!location.scanned).then(|| location.root.clone());
    location.scanned = true;
    if root.is_none() && file.is_none() {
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
            })
            .detach();
    });
}

pub(crate) fn failed_open(file: PathBuf, message: String, window: &mut Window, cx: &mut App) {
    if !cx.has_global::<Location>() {
        return crate::workbench::files::alert(&message, window, cx);
    }
    let owner = crate::window_content_id(window, cx);
    let task = cx
        .background_executor()
        .spawn(async move { discover_copies(None, Some(file)) });
    window
        .spawn(cx, async move |cx| {
            let (copies, issue) = task.await;
            if copies.is_empty() {
                let _ = cx.update(|window, cx| {
                    if owner == crate::window_content_id(window, cx) {
                        crate::workbench::files::alert(&message, window, cx);
                    }
                });
            } else {
                offer(copies, issue, owner, cx).await;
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
    for mut candidate in copies {
        let Ok(Some(prompt)) = cx.update(|window, cx| {
            if owner != crate::window_content_id(window, cx) {
                return None;
            }
            let choices: &[&str] = if candidate.lease.is_some() {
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
        let recover = if candidate.lease.is_some() { 2 } else { 1 };
        match reply {
            index if index == recover => match candidate.recover() {
                Ok(project) => {
                    let _ = cx.update(|_, cx| crate::open_workbench(Input::from(project), cx));
                }
                Err(_) => issue = true,
            },
            1 => {
                if let Some(mut lease) = candidate.lease.take() {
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
