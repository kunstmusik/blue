//! One repository modal owns one worker or picker. A captured dialog and frame
//! fence every completion. Only accepted Import/Save may change the profile.
use super::{Editor, Error, Profile, ROOT_ID, Recovery, Snapshot, files::Export};
use gpui_kit::{component::dialog::DialogId, *};
use std::{path::PathBuf, sync::Arc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Work {
    Load,
    Migration,
    Save,
    Picker,
    Import,
    StageExport,
    Export,
}

#[derive(Clone)]
pub(super) struct Ticket {
    token: Arc<()>,
    dialog: DialogId,
}

pub(super) struct Job {
    ticket: Ticket,
    work: Work,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Load {
    Open,
    Automatic,
    Retry,
    Refresh,
}

type FieldText = (Option<SharedString>, Option<SharedString>);

pub(super) fn with_job<T>(
    owner: &WeakEntity<Editor>,
    ticket: &Ticket,
    cx: &mut AsyncWindowContext,
    apply: impl FnOnce(&mut Editor, &mut Window, &mut Context<Editor>) -> T,
) -> Option<T> {
    cx.update(|window, cx| {
        owner
            .update(cx, |editor, cx| {
                if editor.owns_ticket(ticket)
                    && crate::window_content_id(window, cx) == Some(editor.frame)
                {
                    Some(apply(editor, window, cx))
                } else {
                    None
                }
            })
            .ok()
            .flatten()
    })
    .ok()
    .flatten()
}

impl Editor {
    pub(super) fn owns_ticket(&self, ticket: &Ticket) -> bool {
        self.dialog == Some(ticket.dialog)
            && self
                .job
                .as_ref()
                .is_some_and(|job| Arc::ptr_eq(&job.ticket.token, &ticket.token))
    }

    pub(super) fn begin(
        &mut self,
        work: Work,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Ticket> {
        let dialog = self.dialog?;
        if self.pending
            || self.discard_prompt.is_some()
            || crate::window_content_id(window, cx) != Some(self.frame)
        {
            return None;
        }
        let ticket = Ticket {
            token: Arc::new(()),
            dialog,
        };
        self.job = Some(Job {
            ticket: ticket.clone(),
            work,
        });
        self.pending = true;
        if work != Work::Picker {
            self.error = None;
            self.notice = None;
        }
        cx.notify();
        Some(ticket)
    }

    pub(super) fn clear_job(&mut self) {
        self.pending = false;
        self.job = None;
    }

    pub(super) fn publication_pending(&self) -> bool {
        self.job.as_ref().is_some_and(|job| {
            matches!(
                job.work,
                Work::Save | Work::Migration | Work::Import | Work::Export,
            )
        })
    }

    pub(super) fn progress(&self) -> Option<&'static str> {
        match self.job.as_ref()?.work {
            Work::Load => Some("Loading the Code Repository…"),
            Work::Migration => Some("Migrating the Code Repository…"),
            Work::Import => Some("Importing Code Repository XML…"),
            Work::StageExport | Work::Export => Some("Exporting the saved repository…"),
            Work::Save | Work::Picker => None,
        }
    }

    pub(super) fn saving(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.work == Work::Save)
    }

    pub(super) fn report_error(&mut self, error: Error) {
        if matches!(error, Error::Conflict) {
            self.recovery = Some(Recovery::NeedsReload);
        }
        self.error = Some(error.to_string());
    }

    pub(super) fn load(&mut self, mode: Load, window: &mut Window, cx: &mut Context<Self>) {
        let work = match mode {
            Load::Automatic | Load::Retry => Work::Migration,
            Load::Open | Load::Refresh => Work::Load,
        };
        let Some(ticket) = self.begin(work, window, cx) else {
            return;
        };
        let configured = self.profile.clone();
        let choosing = self.insertion.is_some() || self.capture.is_some();
        let worker = cx.background_executor().spawn(async move {
            let profile = configured.map_or_else(Profile::electron, Ok)?;
            let result = match mode {
                Load::Automatic => profile.migrate_legacy(),
                Load::Retry => profile.retry_legacy_migration(),
                Load::Open | Load::Refresh => profile.load(),
            };
            // Malformed legacy XML can be replaced from an explicitly chosen
            // source if SQLite is healthy. Storage failures grant no import.
            let import_base = if result.is_err() && !choosing {
                profile.load_for_import().ok()
            } else {
                None
            };
            Ok::<_, Error>((profile, result, import_base))
        });
        cx.spawn_in(window, async move |editor, cx| {
            let result = worker.await;
            with_job(&editor, &ticket, cx, |editor, window, cx| {
                editor.clear_job();
                match result {
                    Ok((profile, result, import_base)) => {
                        editor.profile = Some(profile);
                        match result {
                            Ok(saved) => editor.receive_saved(saved, window, cx),
                            Err(Error::LegacySource)
                                if mode == Load::Open && editor.insertion.is_none() =>
                            {
                                editor.load(Load::Automatic, window, cx)
                            }
                            Err(error) => {
                                if editor.root.is_none() && editor.capture.is_none() {
                                    editor.baseline = import_base;
                                }
                                editor.report_error(error);
                            }
                        }
                    }
                    Err(error) => editor.report_error(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn receive_saved(&mut self, saved: Snapshot, window: &mut Window, cx: &mut Context<Self>) {
        if self.capture.is_some() {
            self.install_capture_snapshot(saved, window, cx);
        } else if self.changed(cx) || self.composing(cx) {
            // The old draft remains associated with its original baseline.
            // A reload must not turn it into a replacement of another edit.
            self.recovery =
                (self.baseline.as_ref() != Some(&saved)).then_some(Recovery::Saved(saved));
        } else {
            self.install_saved(saved, window, cx);
        }
    }

    fn install_saved(&mut self, saved: Snapshot, window: &mut Window, cx: &mut Context<Self>) {
        self.error = None;
        self.notice = None;
        self.generation = self.generation.wrapping_add(1);
        self.collapsed.clear();
        self.recovery = None;
        self.root = Some(saved.root.clone());
        self.baseline = Some(saved);
        self.select(ROOT_ID.into(), window, cx);
        self.refresh_dirty();
    }

    pub(super) fn use_saved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Recovery::Saved(saved)) = self.recovery.as_ref() else {
            return;
        };
        if self.composing(cx) {
            return;
        }
        let Some(profile) = self.profile.clone() else {
            return;
        };
        let saved = saved.clone();
        let fields = self.field_text(cx);
        let Some(ticket) = self.begin(Work::Picker, window, cx) else {
            return;
        };
        let answer = window.prompt(
            PromptLevel::Warning, "Replace the Unsaved Draft?",
            Some("Use the latest saved tree and discard the unsaved repository changes in this editor."),
            &["Keep Draft", "Use Saved Tree"], cx,
        );
        let answer = crate::file_dialog::panel_question(answer, window, cx);
        cx.spawn_in(window, async move |owner, cx| {
            let latest = if matches!(answer.await, Ok(1)) {
                Some(cx.background_executor().spawn(async move { profile.load() }).await)
            } else { None };
            with_job(&owner, &ticket, cx, |editor, window, cx| {
                editor.clear_job();
                if !editor.composing(cx) && editor.field_text(cx) == fields {
                    match latest {
                        Some(Ok(current)) if current == saved => editor.install_saved(current, window, cx),
                        Some(Ok(current)) => {
                            editor.recovery = Some(Recovery::Saved(current));
                            editor.error = Some("The repository changed again. Your draft was kept. Confirm the new saved tree to replace it.".into());
                        }
                        Some(Err(error)) => {
                            editor.recovery = Some(Recovery::NeedsReload);
                            editor.report_error(error);
                        }
                        None => {}
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn can_import(&self, cx: &App) -> bool {
        self.insertion.is_none()
            && !self.pending
            && !self.composing(cx)
            && self.baseline.is_some()
            && self.profile.is_some()
            && self.recovery.is_none()
    }

    fn export_snapshot(&self) -> Option<&Snapshot> {
        match &self.recovery {
            Some(Recovery::Saved(saved)) => Some(saved),
            Some(Recovery::NeedsReload) => None,
            None if self.root.is_some() => self.baseline.as_ref(),
            None => None,
        }
    }

    pub(super) fn can_export(&self) -> bool {
        self.insertion.is_none()
            && !self.pending
            && self.profile.is_some()
            && self.export_snapshot().is_some()
    }

    pub(super) fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_import(cx) {
            return;
        }
        let Some(expected) = self.baseline.clone() else {
            return;
        };
        let Some(profile) = self.profile.clone() else {
            return;
        };
        let fields = self.field_text(cx);
        let dirty = self.changed(cx);
        let Some(ticket) = self.begin(Work::Picker, window, cx) else {
            return;
        };
        let chooser = crate::file_dialog::open_paths(
            crate::file_dialog::specs::CODE_REPOSITORY_IMPORT.request(),
            window,
            cx,
        );
        cx.spawn_in(window, async move |owner, cx| {
            let selected = chooser
                .await
                .map_err(|error| error.to_string())
                .map(|paths| paths.and_then(|paths| paths.into_iter().next()));
            let selected = with_job(&owner, &ticket, cx, |editor, window, cx| {
                let path = finish_pick(editor, selected, cx)?;
                if !editor.check_fields(&fields, cx) {
                    return None;
                }
                let message = if dirty {
                    "Replace the saved repository with this XML and discard your unsaved draft after a successful import?"
                } else {
                    "Replace the saved repository with the selected XML?"
                };
                let answer = window.prompt(
                    PromptLevel::Warning, "Import Code Repository XML?", Some(message),
                    &["Cancel", "Import"], cx,
                );
                Some((path, crate::file_dialog::panel_question(answer, window, cx)))
            }).flatten();
            let Some((path, answer)) = selected else { return };
            let answer = answer.await;
            let started = with_job(&owner, &ticket, cx, |editor, _, cx| {
                if !matches!(answer, Ok(1)) {
                    editor.clear_job();
                    cx.notify();
                    return false;
                }
                if !editor.check_fields(&fields, cx) {
                    return false;
                }
                editor.set_work(Work::Import, cx);
                true
            });
            if started != Some(true) {
                return;
            }
            let worker = cx.background_executor().spawn(async move { profile.import_xml(&expected, &path) });
            let result = worker.await;
            with_job(&owner, &ticket, cx, |editor, window, cx| {
                editor.clear_job();
                match result {
                    Ok(imported) => {
                        if editor.field_text(cx) == fields && !editor.composing(cx) {
                            editor.install_saved(imported.snapshot, window, cx);
                            let count = imported.imported_nodes;
                            editor.notice = Some(format!("Imported {count} repository {}.", if count == 1 { "item" } else { "items" }));
                        } else {
                            editor.recovery = Some(Recovery::Saved(imported.snapshot));
                            editor.notice = Some("Import saved. Newer draft text is still in the editor.".into());
                        }
                    }
                    Err(error) => editor.report_error(error),
                }
                cx.notify();
            });
        }).detach();
    }

    fn check_fields(&mut self, expected: &FieldText, cx: &mut Context<Self>) -> bool {
        if !self.composing(cx) && &self.field_text(cx) == expected {
            return true;
        }
        self.clear_job();
        self.error = Some("The repository draft changed. Start the import again.".into());
        cx.notify();
        false
    }

    fn set_work(&mut self, work: Work, cx: &mut Context<Self>) {
        if let Some(job) = &mut self.job {
            job.work = work;
        }
        self.error = None;
        self.notice = None;
        cx.notify();
    }

    pub(super) fn export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_export() {
            return;
        }
        let Some(saved) = self.export_snapshot().cloned() else {
            return;
        };
        let Some(profile) = self.profile.clone() else {
            return;
        };
        let Some(ticket) = self.begin(Work::Picker, window, cx) else {
            return;
        };
        let directory = std::env::home_dir().unwrap_or_else(|| PathBuf::from("."));
        let picker = crate::file_dialog::save_path(
            crate::file_dialog::specs::CODE_REPOSITORY_EXPORT
                .request()
                .starting_folder(Some(directory))
                .suggested_name(Some("codeRepository.xml")),
            window,
            cx,
        );
        cx.spawn_in(window, async move |owner, cx| {
            let selected = picker.await.map_err(|error| error.to_string());
            let path = with_job(&owner, &ticket, cx, |editor, _, cx| {
                let path = finish_pick(editor, selected, cx)?;
                editor.set_work(Work::StageExport, cx);
                Some(path)
            })
            .flatten();
            let Some(path) = path else { return };
            let source = profile.clone();
            let snapshot = saved.clone();
            let staged = cx
                .background_executor()
                .spawn(async move { Export::stage(&source, path, &snapshot) })
                .await;
            let staged = with_job(&owner, &ticket, cx, |editor, _, cx| match staged {
                Ok(file) => {
                    editor.set_work(Work::Export, cx);
                    Some(file)
                }
                Err(error) => {
                    editor.clear_job();
                    editor.error = Some(error);
                    cx.notify();
                    None
                }
            })
            .flatten();
            let Some(staged) = staged else { return };
            let result = cx
                .background_executor()
                .spawn(async move { staged.publish(&profile, &saved) })
                .await;
            with_job(&owner, &ticket, cx, |editor, _, cx| {
                editor.clear_job();
                match result {
                    Ok(path) => editor.notice = Some(format!("Exported {}", path.display())),
                    Err(error) => editor.report_error(error),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn finish_pick(
    editor: &mut Editor,
    result: Result<Option<PathBuf>, String>,
    cx: &mut Context<Editor>,
) -> Option<PathBuf> {
    if let Ok(Some(path)) = result {
        return Some(path);
    }
    editor.clear_job();
    if let Err(error) = result {
        editor.error = Some(error);
    }
    cx.notify();
    None
}
