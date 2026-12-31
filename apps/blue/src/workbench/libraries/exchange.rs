//! A pane-owned review keeps file selection and publication in its host window.
#[cfg(test)]
mod checks;
mod host;
mod view;

use super::Libraries;
use blue_host::libraries::Error;
use blue_host::libraries::{ExportPreview, ExportScope, ImportPreview, ImportStatus, LibraryType};
use gpui_kit::*;
use host::{Job, Outcome, Recovery, Worker};
use std::{collections::BTreeMap, future::Future, path::PathBuf};
use view::Dialog;

#[derive(Clone, Copy)]
pub(in crate::workbench) enum Action {
    Import,
    Directory,
    ExportCurrent(LibraryType),
    ExportAll,
    Retry,
    Restore,
    Fresh,
}

pub(in crate::workbench) struct Requested(pub(in crate::workbench) Action);

impl EventEmitter<Requested> for Libraries {}

#[derive(Default)]
pub(super) struct State {
    serial: u64,
    current: Option<Operation>,
    status: Option<String>,
}

struct Operation {
    serial: u64,
    window: AnyWindowHandle,
    revision: Option<u64>,
    worker: Worker,
    stage: Stage,
}

enum Stage {
    Picking,
    Preparing,
    Publishing,
    Reviewing(Dialog),
}

enum Picked {
    Directory(PathBuf),
    Import(Vec<PathBuf>),
    Export(ExportScope, PathBuf),
    Restore(PathBuf),
}

enum Review {
    Import {
        preview: ImportPreview,
        choices: BTreeMap<String, String>,
    },
    Export(ExportPreview),
    Recover(Recovery),
}

impl Review {
    fn can_confirm(&self) -> bool {
        match self {
            Self::Import { preview, choices } => {
                preview.sources.iter().any(|source| source.error.is_none())
                    && preview
                        .sources
                        .iter()
                        .flat_map(|source| &source.folder_conflicts)
                        .all(|conflict| choices.contains_key(&conflict.conflict_id))
            }
            Self::Export(_) | Self::Recover(_) => true,
        }
    }

    fn job(&self) -> Job {
        match self {
            Self::Import { preview, choices } => {
                Job::Import(preview.preview_token.clone(), choices.clone())
            }
            Self::Export(preview) => Job::Export(preview.preview_token.clone()),
            Self::Recover(action) => Job::Recover(action.clone()),
        }
    }
}

impl Libraries {
    pub(in crate::workbench) fn exchange_pending(&self) -> bool {
        self.exchange.current.is_some()
    }

    pub(in crate::workbench) fn exchange_writing(&self) -> bool {
        self.exchange
            .current
            .as_ref()
            .is_some_and(|operation| matches!(operation.stage, Stage::Publishing))
    }

    pub(super) fn clear_exchange_status(&mut self) {
        self.exchange.status = None;
    }
    pub(super) fn exchange_status(&self) -> Option<&str> {
        match self
            .exchange
            .current
            .as_ref()
            .map(|operation| &operation.stage)
        {
            Some(Stage::Preparing) => Some("Preparing library review…"),
            Some(Stage::Publishing) => Some("Working…"),
            _ => self.exchange.status.as_deref(),
        }
    }

    pub(in crate::workbench) fn begin_exchange(
        &mut self,
        action: Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let recovery = matches!(action, Action::Retry | Action::Restore | Action::Fresh);
        if self.exchange_pending()
            || matches!(action,Action::ExportCurrent(kind) if self.current_library()!=Some(kind))
            || self.organization_busy()
            || self.search.host != window.window_handle()
            || if recovery {
                self.failure.is_none()
            } else {
                self.failure.is_some() || self.revision.is_none()
            }
        {
            return;
        }
        let Some(source) = self.source() else { return };
        self.invalidate_preview(cx);
        self.exchange.serial += 1;
        let serial = self.exchange.serial;
        self.exchange.status = None;
        self.exchange.current = Some(Operation {
            serial,
            window: window.window_handle(),
            revision: self.revision,
            worker: Worker::new(source, cx.background_executor().clone()),
            stage: Stage::Picking,
        });
        match action {
            Action::Fresh => {
                self.review_exchange(serial, Review::Recover(Recovery::Fresh), window, cx)
            }
            Action::Retry => self.run_exchange(serial, Job::Recover(Recovery::Retry), window, cx),
            _ => {
                let selection = pick(action, window, cx);
                cx.spawn_in(window, async move |pane, cx| {
                    let selection = selection.await;
                    _ = pane.update_in(cx, |this, window, cx| {
                        this.exchange_picked(serial, selection, window, cx)
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }

    pub(in crate::workbench) fn cancel_exchange(&mut self, cx: &mut Context<Self>) {
        if !self.exchange_writing() {
            self.retire_exchange(cx)
        }
    }
    fn retire_exchange(&mut self, cx: &mut Context<Self>) {
        let Some(operation) = self.exchange.current.take() else {
            return;
        };
        if let Stage::Reviewing(dialog) = operation.stage {
            dialog.close_later(operation.window, cx);
        }
        cx.notify();
    }

    fn exchange_current(&self, serial: u64, window: &Window) -> bool {
        self.exchange.current.as_ref().is_some_and(|operation| {
            operation.serial == serial
                && operation.window == window.window_handle()
                && operation.window == self.search.host
                && operation.revision == self.revision
        })
    }

    fn exchange_picked(
        &mut self,
        serial: u64,
        selection: Result<Option<Picked>, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.exchange_current(serial, window) {
            self.exchange_stale(serial, cx);
            return;
        }
        match selection {
            Ok(Some(Picked::Directory(path))) => {
                self.run_exchange(serial, Job::Directory(path), window, cx)
            }
            Ok(Some(Picked::Import(paths))) => {
                self.run_exchange(serial, Job::ImportReview(paths), window, cx)
            }
            Ok(Some(Picked::Export(scope, path))) => {
                self.run_exchange(serial, Job::ExportReview(scope, path), window, cx)
            }
            Ok(Some(Picked::Restore(path))) => {
                self.review_exchange(serial, Review::Recover(Recovery::Restore(path)), window, cx)
            }
            Ok(None) => self.retire_exchange(cx),
            Err(error) => self.finish_exchange(Err(Error::Rejected(error)), window, cx),
        }
    }

    fn exchange_stale(&mut self, serial: u64, cx: &mut Context<Self>) {
        if self
            .exchange
            .current
            .as_ref()
            .is_some_and(|operation| operation.serial == serial)
        {
            self.cancel_exchange(cx);
        }
    }

    fn run_exchange(&mut self, serial: u64, job: Job, window: &mut Window, cx: &mut Context<Self>) {
        let Some(operation) = &mut self.exchange.current else {
            return;
        };
        let stage = if matches!(
            job,
            Job::Directory(_) | Job::ImportReview(_) | Job::ExportReview(..)
        ) {
            Stage::Preparing
        } else {
            Stage::Publishing
        };
        if let Stage::Reviewing(dialog) = std::mem::replace(&mut operation.stage, stage) {
            dialog.close_later(operation.window, cx);
        }
        let task = operation.worker.run(job);
        // Publication belongs to the pane entity even if its original host is
        // closed. Never cancel a confirmed write on a presentation change.
        if matches!(operation.stage, Stage::Publishing) {
            let source = self.source();
            cx.spawn(async move |pane, cx| {
                let outcome = task.await;
                if let Some(source) = source
                    && matches!(&outcome, Ok(Outcome::Recovered | Outcome::Imported(_)))
                {
                    cx.update(|cx| source.notify_write(cx));
                }
                _ = pane.update(cx, |this, cx| {
                    if this.exchange.current.as_ref().is_some_and(|op| {
                        op.serial == serial && matches!(op.stage, Stage::Publishing)
                    }) {
                        this.finish_publication(outcome, cx);
                    }
                });
            })
            .detach();
            cx.notify();
            return;
        }
        cx.spawn_in(window, async move |pane, cx| {
            let outcome = task.await;
            _ = pane.update_in(cx, |this, window, cx| {
                if this.exchange_current(serial, window) {
                    this.finish_exchange(outcome, window, cx);
                } else {
                    this.exchange_stale(serial, cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_exchange(
        &mut self,
        outcome: Result<Outcome, Error>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(operation) = &self.exchange.current else {
            return;
        };
        let serial = operation.serial;
        let reviewed = match &outcome {
            Ok(Outcome::ImportReview(p)) => Some(p.content_revision),
            Ok(Outcome::ExportReview(p)) => Some(p.content_revision),
            _ => None,
        };
        if reviewed.is_some() && reviewed != self.revision {
            self.retire_exchange(cx);
            self.refresh_after_save(cx);
            self.exchange.status =
                Some("Libraries changed. Check the refreshed library and start again.".into());
            return;
        }
        match outcome {
            Ok(Outcome::ImportReview(preview)) => self.review_exchange(
                serial,
                Review::Import {
                    preview,
                    choices: BTreeMap::new(),
                },
                window,
                cx,
            ),
            Ok(Outcome::ExportReview(preview)) => {
                self.review_exchange(serial, Review::Export(preview), window, cx)
            }
            result => self.finish_publication(result, cx),
        }
        cx.notify();
    }
    fn finish_publication(&mut self, outcome: Result<Outcome, Error>, cx: &mut Context<Self>) {
        match outcome {
            Ok(Outcome::ImportReview(_) | Outcome::ExportReview(_)) => {
                self.retire_exchange(cx);
                self.exchange.status =
                    Some("Unexpected library review. Refresh before continuing.".into());
            }
            Ok(Outcome::Recovered) => {
                self.retire_exchange(cx);
                self.retire_organization(cx);
                self.selected = None;
                self.expanded.clear();
                if self.worker.is_some() {
                    self.refresh(cx)
                } else {
                    self.failure = None
                }
            }
            Ok(Outcome::Exported) => {
                self.retire_exchange(cx);
                self.exchange.status = Some("Library export complete.".into());
            }
            Ok(Outcome::Imported(receipt)) => {
                self.retire_exchange(cx);
                self.refresh_after_save(cx);
                let label = match receipt.status {
                    ImportStatus::Completed => "Library import complete",
                    ImportStatus::Partial => "Some library files could not be imported",
                    ImportStatus::Failed => "Library import failed",
                };
                self.exchange.status = Some(format!(
                    "{label}. Added {}. Skipped {} exact duplicates. Renamed {} conflicts.{}",
                    receipt.created_node_count,
                    receipt.exact_duplicate_count,
                    receipt.alias_count,
                    receipt
                        .diagnostics
                        .first()
                        .map(|diagnostic| format!(" {}", diagnostic.message))
                        .unwrap_or_default(),
                ));
            }
            Err(error) => {
                self.retire_exchange(cx);
                if self.failure.is_some() {
                    self.failure = Some(error.to_string());
                } else {
                    self.exchange.status = Some(error.to_string());
                }
            }
        }
        cx.notify();
    }
}

fn pick(
    action: Action,
    window: &mut Window,
    cx: &mut App,
) -> impl Future<Output = Result<Option<Picked>, String>> + 'static {
    let save = match action {
        Action::ExportCurrent(kind) => {
            let directory = std::env::home_dir().unwrap_or_else(|| PathBuf::from("."));
            let (spec, name) = match kind {
                LibraryType::Instrument => (
                    crate::file_dialog::specs::LIBRARY_EXPORT_INSTRUMENT,
                    "userInstrumentLibrary.xml",
                ),
                LibraryType::Udo => (
                    crate::file_dialog::specs::LIBRARY_EXPORT_UDO,
                    "udoLibrary.xml",
                ),
                LibraryType::SoundObject => (
                    crate::file_dialog::specs::LIBRARY_EXPORT_SOUND_OBJECT,
                    "soundObjectLibrary.xml",
                ),
                LibraryType::Effect => (
                    crate::file_dialog::specs::LIBRARY_EXPORT_EFFECT,
                    "effectsLibrary.xml",
                ),
            };
            Some((
                kind,
                crate::file_dialog::save_path(
                    spec.request()
                        .starting_folder(Some(directory))
                        .suggested_name(Some(name)),
                    window,
                    cx,
                ),
            ))
        }
        _ => None,
    };
    let open = save.is_none().then(|| {
        let spec = match action {
            Action::Import => crate::file_dialog::specs::LIBRARY_IMPORT,
            Action::Directory => crate::file_dialog::specs::LIBRARY_IMPORT_DIR,
            Action::ExportAll => crate::file_dialog::specs::LIBRARY_EXPORT_ALL,
            _ => crate::file_dialog::specs::LIBRARY_RESTORE,
        };
        crate::file_dialog::open_paths(spec.request(), window, cx)
    });
    async move {
        if let Some((kind, save)) = save {
            return save
                .await
                .map_err(|error| error.to_string())
                .map(|path| path.map(|path| Picked::Export(ExportScope::Current(kind), path)));
        }
        let Some(open) = open else { return Ok(None) };
        let Some(mut paths) = open.await.map_err(|error| error.to_string())? else {
            return Ok(None);
        };
        Ok(match action {
            Action::Directory => paths.pop().map(Picked::Directory),
            Action::Import => (!paths.is_empty()).then_some(Picked::Import(paths)),
            Action::ExportAll => paths
                .pop()
                .map(|path| Picked::Export(ExportScope::All, path)),
            Action::Restore => paths.pop().map(Picked::Restore),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{BTreeMap, ImportPreview, Review};

    #[test]
    fn confirmation_requires_a_valid_source_and_all_folder_choices() {
        let preview: ImportPreview = serde_json::from_value(serde_json::json!({
            "previewToken": "confirmed-by-host",
            "expiresAt": 42,
            "contentRevision": 17,
            "sources": [{
                "sourcePath": "/test/library.xml",
                "sourceHash": "reviewed",
                "libraryType": "instrument",
                "folderCount": 1,
                "itemCount": 1,
                "unsupportedCount": 0,
                "exactDuplicateCount": 0,
                "aliasConflictCount": 0,
                "ambiguousFolderCount": 1,
                "folderConflicts": [{
                    "conflictId": "folder",
                    "sourceBreadcrumb": ["Library", "Pads"],
                    "candidates": [{ "nodeId": "existing", "breadcrumb": ["Library", "Pads"] }],
                }],
            }],
        }))
        .unwrap();
        assert!(
            !Review::Import {
                preview: preview.clone(),
                choices: BTreeMap::new()
            }
            .can_confirm()
        );
        let choices = BTreeMap::from([("folder".into(), "existing".into())]);
        assert!(
            Review::Import {
                preview: preview.clone(),
                choices: choices.clone()
            }
            .can_confirm()
        );
        let mut invalid = preview;
        invalid.sources[0].error = Some("Unreadable XML".into());
        assert!(
            !Review::Import {
                preview: invalid,
                choices
            }
            .can_confirm()
        );
    }
}
