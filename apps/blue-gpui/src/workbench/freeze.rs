//! One project-owned Freeze operation. The worker owns temporary files and
//! each render. Only the original window can publish the completed batch.
use super::{
    Command, EditOwner, Playback, Timeline, Workbench, files,
    offline::{Completed, Job, Run},
};
use crate::engine::offline::{Cancellation, Destination, StagedWave};
use blue_data::project::{FreezeMode, ProjectDocument, ProjectOperation, ScriptNeeds};
use gpui_kit::{Context, Entity, Window};
use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

impl Workbench {
    pub(super) fn freeze_score_object(
        &mut self,
        source: &Entity<Timeline>,
        request: &super::timeline::FreezeRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.timeline_host(cx) != Some(window.window_handle())
            || self.timeline.as_ref() != Some(source)
            || !source.read(cx).freeze_current(request, window, cx)
            || self.picking
        {
            return;
        }
        if self.offline.is_some() {
            files::alert(
                "Close the active render before freezing or unfreezing.",
                window,
                cx,
            );
            return;
        }
        if !self.freeze_drafts_ready(window, cx) {
            return;
        }
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let editor = project.read(cx);
        let Some(history) = editor.history() else {
            return;
        };
        let doc = history.document();
        let items = &request.items;
        if !freeze_items_current(doc, items) {
            files::alert(
                "The selected SoundObjects changed. Open the Score menu again.",
                window,
                cx,
            );
            return;
        }
        let label = freeze_label(items);
        if items.iter().all(|(_, mode)| *mode == FreezeMode::Unfreeze) {
            let operations = items
                .iter()
                .map(|(target, _)| doc.unfreeze_operation(target.clone()))
                .collect();
            match freeze_operation(doc, operations) {
                Ok(op) => {
                    self.run_project_command(Command::Operation(Box::new(op), label), window, cx);
                }
                Err(error) => files::alert(&error, window, cx),
            }
            return;
        }
        let Some(path) = editor.path().map(PathBuf::from) else {
            files::alert(
                "Save the project before freezing a SoundObject.",
                window,
                cx,
            );
            return;
        };
        let Some(directory) = path.parent().map(PathBuf::from) else {
            return;
        };
        if editor
            .host_options()
            .is_none_or(|host| host.audio_root.is_none())
        {
            files::alert(
                "Freeze needs local audio access. Open the saved project with --audio-root set to its directory.",
                window,
                cx,
            );
            return;
        }
        let reserved = history.highest_freeze();
        let needs = match freeze_script_needs(doc, items) {
            Ok(needs) => needs,
            Err(error) => {
                files::alert(&error, window, cx);
                return;
            }
        };
        let project = project.clone();
        // Only the request survives a prompt. Recheck its scope and recompute on resume.
        let retry = (source.clone(), request.clone());
        if !self.permit_scripts(
            |_| needs.clone(),
            window,
            cx,
            move |shell, window, cx| shell.freeze_score_object(&retry.0, &retry.1, window, cx),
        ) {
            return;
        }
        // Taken now: the permission may just have added the Java helper.
        let Some((host, snapshot)) = project.read(cx).disk_snapshot() else {
            return;
        };
        let items = items.to_vec();
        let job = Arc::new(Job::default());
        job.set_runs(crate::script_permission::runs_flags(&needs, &host));
        let token = job.clone();
        let destination = directory.clone();
        let worker = thread::Builder::new()
            .name("blue-freeze".into())
            .spawn(move || {
                prepare_freeze(&snapshot, &items, &destination, reserved, host, &token)
                    .map(Completed::Freeze)
            });
        let worker = match worker {
            Ok(worker) => worker,
            Err(error) => {
                files::alert(&error.to_string(), window, cx);
                return;
            }
        };
        let source = source.downgrade();
        let request = request.clone();
        let project = project.downgrade();
        let token = job.clone();
        self.show_offline(
            Run {
                title: label,
                path: directory,
                job,
                worker,
            },
            move |workbench, complete, window, cx| {
                let Completed::Freeze(prepared) = complete else {
                    return Err("Unexpected disk export result.".into());
                };
                token.cancellation().check().map_err(|error| error.to_string())?;
                let authority = source.upgrade().zip(project.upgrade()).is_some_and(|(timeline, project)| {
                    let editor = project.read(cx);
                    workbench.timeline_host(cx) == Some(window.window_handle())
                        && workbench.timeline.as_ref() == Some(&timeline)
                        && matches!(&workbench.playback, Playback::Project(active) if active == &project)
                        && timeline.read(cx).freeze_current(&request, window, cx)
                        && editor.path() == Some(path.as_path())
                        && editor.track_audio_root() == Some(prepared.root.as_path())
                });
                if !authority {
                    return Err(
                        "The project, selected objects, audio access or Score window changed during Freeze."
                            .into(),
                    );
                }
                if !workbench.freeze_drafts_ready(window, cx) {
                    return Err("Pending edits prevented Freeze from being committed.".into());
                }
                prepared.commit(token.cancellation(), |operation| {
                    workbench.run_project_command(Command::Operation(operation, label), window, cx)
                })
            },
            window,
            cx,
        );
    }

    fn freeze_drafts_ready(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.competing_project_draft(cx) || self.timeline_renaming(cx) {
            files::alert(
                "Apply or discard pending edits before freezing or unfreezing.",
                window,
                cx,
            );
            return false;
        }
        self.project_accepts_editor_edits(window, cx)
            && self.allow_publication(EditOwner::Project, window, cx)
    }
}

#[cfg(test)]
thread_local! {
    static PREFLIGHT_SNAPSHOTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
impl Workbench {
    pub(crate) fn freeze_preflight_count() -> usize {
        PREFLIGHT_SNAPSHOTS.get()
    }

    pub(crate) fn freeze_cancelled(&self) -> Option<bool> {
        self.offline
            .as_ref()
            .map(|job| job.cancellation().check().is_err())
    }
}

fn freeze_script_needs(
    document: &ProjectDocument,
    items: &[(String, FreezeMode)],
) -> Result<ScriptNeeds, String> {
    let mut needs = ScriptNeeds::default();
    for (index, (target, mode)) in items.iter().enumerate() {
        if *mode == FreezeMode::Unfreeze {
            continue;
        }
        #[cfg(test)]
        PREFLIGHT_SNAPSHOTS.set(PREFLIGHT_SNAPSHOTS.get() + 1);
        let isolated = document
            .clone()
            .into_freeze_render_snapshot(target)
            .map_err(|error| format!("Cannot prepare Freeze item {}: {error}", index + 1))?;
        needs = needs.or(isolated.render_script_needs(true));
    }
    Ok(needs)
}

fn freeze_items_current(document: &ProjectDocument, items: &[(String, FreezeMode)]) -> bool {
    let mut targets = HashSet::new();
    !items.is_empty()
        && items.iter().all(|(target, expected)| {
            document
                .score_selection_placement_key(target)
                .is_some_and(|key| targets.insert(key))
                && document.freeze_mode(target) == Ok(*expected)
        })
}

fn freeze_label(items: &[(String, FreezeMode)]) -> &'static str {
    match items {
        [(_, FreezeMode::Freeze)] => "Freeze SoundObject",
        [(_, FreezeMode::Unfreeze)] => "Unfreeze SoundObject",
        _ => "Freeze/Unfreeze ScoreObjects",
    }
}

fn freeze_operation(
    document: &ProjectDocument,
    operations: Vec<ProjectOperation>,
) -> Result<ProjectOperation, String> {
    if operations.len() == 1 {
        return Ok(operations.into_iter().next().expect("one Freeze operation"));
    }
    document
        .freeze_batch_operation(operations)
        .map_err(|error| error.to_string())
}

pub(super) struct PreparedFreeze {
    root: PathBuf,
    operation: Box<ProjectOperation>,
    waves: Vec<StagedWave>,
}

impl PreparedFreeze {
    fn commit(
        self,
        cancellation: &Cancellation,
        commit: impl FnOnce(Box<ProjectOperation>) -> bool,
    ) -> Result<PathBuf, String> {
        // Final no-clobber publication and the project edit are synchronous in
        // their originating window. Neither yield to a stale render callback.
        let published = StagedWave::publish_batch(self.waves, cancellation)
            .map_err(|error| error.to_string())?;
        if !commit(self.operation) {
            published.rollback().map_err(|error| {
                format!("Freeze could not edit the project. WAV rollback failed: {error}")
            })?;
            return Err("Freeze could not edit the project.".into());
        }
        // History and saved projects may still reference these WAVs after
        // Unfreeze or Undo. Accept the complete batch together.
        Ok(published.accept())
    }
}

fn prepare_freeze(
    snapshot: &ProjectDocument,
    items: &[(String, FreezeMode)],
    directory: &Path,
    reserved: Option<u64>,
    mut host: blue_host::Options,
    job: &Job,
) -> Result<PreparedFreeze, String> {
    let cancellation = job.cancellation();
    cancellation.check().map_err(|error| error.to_string())?;
    host.cancelled = cancellation.compilation();
    let root = freeze_root(directory, host.audio_root.as_deref())?;
    let properties = snapshot
        .project_properties()
        .map_err(|error| error.to_string())?;
    if properties.disk_complete_override || !properties.disk_advanced.trim().is_empty() {
        return Err("Clear advanced and complete disk overrides before freezing to WAV.".into());
    }

    let mut last = highest_freeze_number(&root, reserved).map_err(|error| error.to_string())?;
    let mut waves = Vec::new();
    let mut operations = Vec::with_capacity(items.len());
    job.start_freeze(snapshot, items);
    for (index, (target, mode)) in items.iter().enumerate() {
        cancellation.check().map_err(|error| error.to_string())?;
        if *mode == FreezeMode::Unfreeze {
            operations.push(snapshot.unfreeze_operation(target.clone()));
            job.staged_item(index);
            continue;
        }
        let number = next_freeze_number(last).map_err(|error| error.to_string())?;
        last = Some(number);
        let name = format!("freeze{number}.wav");
        let output = Destination::new(&directory.join(&name)).map_err(|error| error.to_string())?;
        if output.directory() != root {
            return Err("The project directory changed during Freeze.".into());
        }
        let isolated = snapshot
            .clone()
            .into_freeze_render_snapshot(target)
            .map_err(|error| error.to_string())?;
        cancellation.check().map_err(|error| error.to_string())?;
        let csd = blue_host::compile_observed(&isolated, true, &host)
            .0
            .map_err(crate::script_permission::app_wording)
            .map_err(|error| format!("CSD generation failed: {error}"))?;
        let staged = job
            .stage(&csd, &root, output, 7)
            .map_err(|error| error.to_string())?;
        let audio = staged.metadata.ok_or("Freeze did not produce PCM16 WAV.")?;
        operations.push(
            snapshot
                .freeze_operation(target.clone(), name, audio.channels, audio.seconds())
                .map_err(|error| error.to_string())?,
        );
        waves.push(staged);
        job.staged_item(index);
    }
    cancellation.check().map_err(|error| error.to_string())?;
    let operation = freeze_operation(snapshot, operations)?;
    Ok(PreparedFreeze {
        root,
        operation: Box::new(operation),
        waves,
    })
}

fn freeze_root(directory: &Path, grant: Option<&Path>) -> Result<PathBuf, String> {
    let root = directory
        .canonicalize()
        .map_err(|error| error.to_string())?;
    if grant != Some(root.as_path()) {
        return Err("Set --audio-root to the saved project's directory before freezing.".into());
    }
    Ok(root)
}

fn highest_freeze_number(directory: &Path, mut last: Option<u64>) -> io::Result<Option<u64>> {
    for entry in fs::read_dir(directory)? {
        let name = entry?.file_name();
        last = last.max(name.to_str().and_then(crate::history::freeze_number));
    }
    Ok(last)
}

fn next_freeze_number(last: Option<u64>) -> io::Result<u64> {
    match last {
        Some(number) => number
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Freeze filename sequence exhausted")),
        None => Ok(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{history::ProjectHistory, test_support::SINE};
    use gpui_kit::{self as gpui, TestAppContext};

    #[test]
    fn freeze_names_advance_past_existing_wave_and_aiff() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path();
        assert_eq!(
            next_freeze_number(highest_freeze_number(path, None).unwrap()).unwrap(),
            0
        );
        fs::write(path.join("freeze0.wav"), "first").unwrap();
        fs::write(path.join("freeze7.aif"), "historical").unwrap();
        fs::write(path.join("freeze-pattern.wav"), "unrelated").unwrap();
        assert_eq!(
            next_freeze_number(highest_freeze_number(path, None).unwrap()).unwrap(),
            8
        );
        assert_eq!(
            next_freeze_number(
                highest_freeze_number(path, crate::history::freeze_number(r"lost\FREEZE12.WAV"))
                    .unwrap(),
            )
            .unwrap(),
            13
        );
        assert_eq!(
            fs::read_to_string(path.join("freeze0.wav")).unwrap(),
            "first"
        );
    }

    #[test]
    fn freeze_grant_must_equal_the_canonical_project_directory() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let child = root.join("study");
        fs::create_dir(&child).unwrap();
        assert_eq!(freeze_root(directory.path(), Some(&root)).unwrap(), root);
        assert!(freeze_root(&child, Some(&root)).is_err());
        assert!(freeze_root(directory.path(), None).is_err());
    }

    #[test]
    fn freeze_undo_and_redo_revisit_the_saved_history_state() {
        let mut document = ProjectDocument::default();
        assert!(document.load_xml(SINE, "freeze.blue", "test").ok);
        let selected = document.score_targets()[0].id.clone();
        let target = document.keyed_score_timeline()[0].layers[0].objects[0]
            .key
            .to_opaque_id();
        let edit = document
            .freeze_operation(target, "freeze0.wav".into(), 2, 2.1)
            .unwrap();
        let mut history = ProjectHistory::new(document);
        history
            .perform(
                edit,
                "Freeze SoundObject",
                std::slice::from_ref(&selected),
                Some(&selected),
            )
            .unwrap();
        assert!(history.dirty());
        assert_eq!(history.undo_label(), Some("Freeze SoundObject"));
        assert_eq!(history.selection_after(false).unwrap().0, &[] as &[String]);
        history.mark_saved(history.state());
        assert!(!history.dirty());
        history.travel(false).unwrap();
        assert!(history.dirty());
        assert_eq!(history.selection_after(true).unwrap().0, &[selected]);
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(
            next_freeze_number(
                highest_freeze_number(folder.path(), history.highest_freeze()).unwrap()
            )
            .unwrap(),
            1
        );
        history.travel(true).unwrap();
        assert!(!history.dirty());
    }

    fn two_phrases(second: &str) -> ProjectDocument {
        let (_, rest) = SINE
            .split_once(r#"<soundObject type="blue.soundObject.GenericScore">"#)
            .unwrap();
        let (object, _) = rest.split_once("</soundObject>").unwrap();
        let duplicate = format!(
            r#"<soundObject type="blue.soundObject.GenericScore">{}</soundObject>"#,
            object.replace("i1 0 2 440 0.2", second)
        );
        let source = SINE.replace("</soundLayer>", &format!("{duplicate}</soundLayer>"));
        let mut doc = ProjectDocument::default();
        let report = doc.load_xml(&source, "freeze.blue", "test");
        assert!(report.ok, "{report:?}");
        doc
    }

    fn all_sources(doc: &ProjectDocument) -> Vec<(String, FreezeMode)> {
        doc.score_targets()
            .into_iter()
            .map(|target| (target.id, FreezeMode::Freeze))
            .collect()
    }

    #[test]
    fn freeze_preflight_keeps_a_processor_from_either_end_of_the_batch() {
        let source = SINE.replace(
            "</soundLayer>",
            r#"<soundObject type="blue.soundObject.GenericScore">
                <subjectiveDuration type="BEATS"><csoundBeats>2</csoundBeats></subjectiveDuration>
                <noteProcessorChain><noteProcessor type="blue.noteProcessor.PythonProcessor">
                <code>pass</code></noteProcessor></noteProcessorChain>
                <score>i1 0 2 660 0.2</score>
            </soundObject></soundLayer>"#,
        );
        let mut doc = ProjectDocument::default();
        let report = doc.load_xml(&source, "freeze.blue", "test");
        assert!(report.ok, "{report:?}");
        let mut items = all_sources(&doc);
        assert!(freeze_script_needs(&doc, &items[..1]).unwrap().is_empty());
        let needed = freeze_script_needs(&doc, &items[1..]).unwrap();
        assert!(needed.java.is_some());
        let before = Workbench::freeze_preflight_count();
        assert_eq!(freeze_script_needs(&doc, &items).unwrap(), needed);
        assert_eq!(Workbench::freeze_preflight_count(), before + 2);
        items.reverse();
        assert_eq!(freeze_script_needs(&doc, &items).unwrap(), needed);
    }

    #[gpui::test]
    fn freeze_drops_successfully_staged_wave_when_permission_was_revoked(cx: &mut TestAppContext) {
        use blue_data::project::ScriptKind;
        use std::time::{Duration, Instant};

        let (_project_dir, shell, mut view) = crate::test_support::open_score(cx, SINE, true);
        let output = tempfile::tempdir().unwrap();
        let root = output.path().canonicalize().unwrap();
        let project = view.read(|cx| shell.read(cx).script_project().unwrap());
        let operation = view.read(|cx| {
            let doc = project.read(cx).document().unwrap();
            doc.freeze_operation(
                doc.score_targets()[0].id.clone(),
                "freeze0.wav".into(),
                2,
                1.,
            )
            .unwrap()
        });
        let prepared = PreparedFreeze {
            root: root.clone(),
            operation: Box::new(operation),
            waves: vec![crate::engine::offline::staged_wave(
                &root.join("freeze0.wav"),
            )],
        };
        let job = Arc::new(Job::default());
        job.set_runs([false, true, false, false]);
        // The worker returns success even if the job was cancelled. Revoke
        // before the app can process the staged result.
        view.update(|window, cx| {
            project.update(cx, |editor, _| {
                editor.allow(ScriptKind::Java, crate::project::Grant::Once)
            });
            shell.update(cx, |shell, cx| {
                shell.show_offline(
                    Run {
                        title: "Freeze SoundObject",
                        path: root.clone(),
                        job: job.clone(),
                        worker: thread::spawn(move || Ok(Completed::Freeze(prepared))),
                    },
                    |_, _, _, _| panic!("revoked Freeze reached publication"),
                    window,
                    cx,
                );
            });
            crate::script_permission::revoke(&project, ScriptKind::Java, cx);
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        while fs::read_dir(&root).unwrap().next().is_some() {
            assert!(Instant::now() < deadline, "staged wave was not retired");
            thread::yield_now();
            view.executor().advance_clock(Duration::from_millis(75));
            view.run_until_parked();
        }
        assert!(job.cancellation().cancelled());
        let error = view.update(|_, cx| shell.update(cx, |s, cx| s.script_render_error(cx)));
        assert_eq!(error.as_deref(), Some(crate::script_permission::REVOKED));
    }

    #[test]
    fn freeze_preflight_stops_at_the_first_invalid_target() {
        let doc = two_phrases("i1 0 2 660 0.2");
        let mut items = all_sources(&doc);
        items.insert(1, ("missing".into(), FreezeMode::Freeze));
        let before = Workbench::freeze_preflight_count();
        let error = freeze_script_needs(&doc, &items).unwrap_err();
        assert!(error.contains("Freeze item 2"), "{error}");
        assert_eq!(Workbench::freeze_preflight_count() - before, 2);
    }

    #[test]
    fn unfreeze_outside_selection_retargets_only_the_restored_editor() {
        let doc = two_phrases("i1 0 2 660 0.2");
        let [first, second]: [(String, FreezeMode); 2] = all_sources(&doc).try_into().unwrap();
        let freeze = doc
            .freeze_operation(second.0.clone(), "freeze0.wav".into(), 2, 2.)
            .unwrap();
        let mut history = ProjectHistory::new(doc);
        history
            .perform(freeze, "Freeze SoundObject", &[], None)
            .unwrap();
        let restore = history
            .document()
            .unfreeze_operation(format!("placement:{}", second.0));
        history
            .perform(
                restore,
                "Unfreeze SoundObject",
                std::slice::from_ref(&first.0),
                Some(&first.0),
            )
            .unwrap();
        assert_eq!(history.selection_after(false).unwrap().0, &[second.0]);
        history.travel(false).unwrap();
        assert_eq!(history.selection_after(true).unwrap().0, &[first.0]);
    }

    #[test]
    fn history_applies_a_mixed_freeze_selection_in_one_step() {
        let doc = two_phrases("i1 0 2 660 0.2");
        let [first, second]: [(String, FreezeMode); 2] = all_sources(&doc).try_into().unwrap();
        let first_id = first.0;
        let second_id = second.0;
        let first_frozen_id = format!("placement:{first_id}");
        let freeze_first = doc
            .freeze_operation(first_id.clone(), "freeze0.wav".into(), 2, 2.)
            .unwrap();
        let mut history = ProjectHistory::new(doc);
        history
            .perform(
                freeze_first,
                "Freeze SoundObject",
                std::slice::from_ref(&first_id),
                None,
            )
            .unwrap();
        let before = history.state();
        history.mark_saved(before.clone());
        let document = history.document();
        let selection = [first_frozen_id.clone(), second_id.clone()];
        let items = [
            (first_frozen_id.clone(), FreezeMode::Unfreeze),
            (second_id.clone(), FreezeMode::Freeze),
        ];
        assert!(freeze_items_current(document, &items));
        let before_count = Workbench::freeze_preflight_count();
        assert!(
            freeze_script_needs(document, &items[..1])
                .unwrap()
                .is_empty()
        );
        assert_eq!(Workbench::freeze_preflight_count(), before_count);
        assert!(freeze_script_needs(document, &items).unwrap().is_empty());
        assert_eq!(Workbench::freeze_preflight_count(), before_count + 1);
        assert!(!freeze_items_current(
            document,
            &[items[0].clone(), items[0].clone()]
        ));
        let next = document
            .freeze_operation(second_id, "freeze1.wav".into(), 2, 2.)
            .unwrap();
        let restore = document.unfreeze_operation(first_frozen_id);
        let op = freeze_operation(document, vec![restore, next]).unwrap();
        let label = freeze_label(&items);

        history.perform(op, label, &selection, None).unwrap();
        assert!(history.dirty());
        assert_eq!(history.undo_label(), Some("Freeze/Unfreeze ScoreObjects"));
        assert_eq!(
            history.selection_after(false).unwrap().0,
            std::slice::from_ref(&first_id)
        );
        assert_eq!(history.highest_freeze(), Some(1));
        history.travel(false).unwrap();
        assert_eq!(history.state(), before);
        assert!(!history.dirty());
        assert_eq!(
            history.selection_after(true).unwrap().0,
            selection.as_slice()
        );
        history.travel(true).unwrap();
        assert!(history.dirty());
        assert_eq!(history.selection_after(false).unwrap().0, &[first_id]);
    }

    #[test]
    #[ignore = "requires Blue Engine and Csound 7; writes disposable WAVs"]
    fn managed_freeze_batch_publishes_distinct_staged_waves_and_retains_on_undo() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let doc = two_phrases("i1 0 2 660 0.2");
        let items = all_sources(&doc);
        let host = blue_host::Options {
            audio_root: Some(root.clone()),
            ..Default::default()
        };
        let job = Job::default();
        let prepared = prepare_freeze(&doc, &items, &root, None, host, &job).unwrap();
        assert_eq!(prepared.waves.len(), 2);
        assert!(!root.join("freeze0.wav").exists());
        assert!(!root.join("freeze1.wav").exists());

        let mut history = ProjectHistory::new(doc.clone());
        let selected: Vec<_> = items.iter().map(|(target, _)| target.clone()).collect();
        let label = freeze_label(&items);
        let last = prepared
            .commit(job.cancellation(), |operation| {
                history
                    .perform(*operation, label, &selected, None)
                    .unwrap()
                    .is_some()
            })
            .unwrap();
        assert_eq!(last, root.join("freeze1.wav"));
        for (name, expected) in [("freeze0.wav", 220_usize), ("freeze1.wav", 330)] {
            let (rate, pcm) =
                crate::test_support::stereo_pcm16(&fs::read(root.join(name)).unwrap());
            assert_eq!(rate, 44_100);
            let tone = &pcm[11_025..33_075];
            assert!(tone.iter().any(|sample| sample.unsigned_abs() > 2_000));
            let crossings = tone.windows(2).filter(|p| p[0] <= 0 && p[1] > 0).count();
            assert!(
                crossings.abs_diff(expected) <= 1,
                "{name}: {crossings} crossings"
            );
        }
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
        history.travel(false).unwrap();
        assert!(!history.dirty());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
        history.travel(true).unwrap();
        let xml = history
            .document()
            .project()
            .unwrap()
            .checked_save_xml()
            .unwrap();
        assert!(xml.contains("<frozenWaveFileName>freeze0.wav</frozenWaveFileName>"));
        assert!(xml.contains("<frozenWaveFileName>freeze1.wav</frozenWaveFileName>"));
    }

    #[test]
    #[ignore = "requires Blue Engine and Csound 7; writes disposable WAVs"]
    fn managed_freeze_batch_cancels_after_first_wave_before_broken_second_item() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::write(root.join("freeze0.wav"), b"already here").unwrap();
        let doc = two_phrases("i1 invalid-time 2 660 0.2");
        let original = doc.project().unwrap().checked_save_xml().unwrap();
        let host = blue_host::Options {
            audio_root: Some(root.clone()),
            ..Default::default()
        };
        let job = Job::default();
        job.cancel_after_first_stage
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let error = prepare_freeze(&doc, &all_sources(&doc), &root, None, host, &job)
            .err()
            .expect("cancellation must stop the batch");
        assert_eq!(error, "Cancelled");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert_eq!(fs::read(root.join("freeze0.wav")).unwrap(), b"already here");
        assert_eq!(doc.project().unwrap().checked_save_xml().unwrap(), original);
    }

    #[test]
    #[ignore = "requires Blue Engine and Csound 7; writes disposable WAVs"]
    fn managed_freeze_batch_cleans_partial_render_and_stale_commit() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let host = blue_host::Options {
            audio_root: Some(root.clone()),
            ..Default::default()
        };
        // The second placement loads as text but cannot compile its note
        // start. The first placement has already written a staged WAV.
        let broken = two_phrases("i1 invalid-time 2 660 0.2");
        let broken_items = all_sources(&broken);
        let error = prepare_freeze(
            &broken,
            &broken_items,
            &root,
            None,
            host.clone(),
            &Job::default(),
        )
        .err()
        .expect("the second ScoreObject must fail");
        assert!(error.starts_with("CSD generation failed"), "{error}");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);

        let good = two_phrases("i1 0 2 660 0.2");
        let selected = all_sources(&good);
        let job = Job::default();
        let prepared = prepare_freeze(&good, &selected, &root, None, host, &job).unwrap();
        let mut history = ProjectHistory::new(good.clone());
        let competing = good
            .freeze_operation(selected[0].0.clone(), "freeze7.wav".into(), 2, 2.)
            .unwrap();
        history
            .perform(competing, "Freeze SoundObject", &[], None)
            .unwrap();
        let revision = history.document().revision();
        let state = history.state();
        let result = prepared.commit(job.cancellation(), |operation| {
            assert!(matches!(
                history.perform(*operation, freeze_label(&selected), &[], None),
                Err(crate::history::CommandError::Edit(
                    blue_data::project::EditError::StaleRevision
                ))
            ));
            false
        });
        assert!(result.is_err());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        assert_eq!(history.state(), state);
        assert_eq!(history.document().revision(), revision);
    }

    #[test]
    #[ignore = "requires Blue Engine and Csound 7; writes disposable WAVs"]
    fn managed_freeze_and_frozen_playback_render_valid_waves() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let mut doc = ProjectDocument::default();
        let source = SINE
            .replace(
                r#"<soundLayer name="Layer 1">"#,
                r#"<soundLayer name="Layer 1"><backgroundColor>-42</backgroundColor>"#,
            )
            .replace(
                "<name>Sine Phrase</name>",
                "<name>Sine Phrase</name><backgroundColor>-9</backgroundColor>",
            );
        assert!(doc.load_xml(&source, "freeze.blue", "test").ok);
        let original = doc.project().unwrap().checked_save_xml().unwrap();
        let target = doc.keyed_score_timeline()[0].layers[0].objects[0]
            .key
            .to_opaque_id();
        let isolated = doc.clone().into_freeze_render_snapshot(&target).unwrap();
        let csd = isolated.to_disk_csd().unwrap();
        let job = Job::default();
        let staged = job
            .stage(
                &csd,
                &root,
                Destination::new(&root.join("freeze0.wav")).unwrap(),
                7,
            )
            .unwrap();
        let metadata = staged.metadata.unwrap();
        assert_eq!(metadata.channels, 2);
        assert_eq!(metadata.sample_rate, 44100);
        assert!(metadata.seconds() >= 2.);
        let clip = staged.publish(job.cancellation()).unwrap();
        let operation = doc
            .freeze_operation(
                target,
                "freeze0.wav".into(),
                metadata.channels,
                metadata.seconds(),
            )
            .unwrap();
        doc.submit(operation).unwrap();
        let bytes = fs::read(&clip).unwrap();
        let row = doc.score_layer_targets()[0].id.clone();
        let patch = doc.layer_patch(row, blue_data::project::LayerEdit::ApplyColorToAllClips);
        doc.submit(ProjectOperation::Layer(patch)).unwrap().unwrap();
        let xml = doc.project().unwrap().checked_save_xml().unwrap();
        assert!(doc.load_xml(&xml, "freeze.blue", "reopen").ok);

        let frozen = &doc.keyed_score_timeline()[0].layers[0].objects[0];
        assert_eq!(frozen.color, -42);
        let host = blue_host::Options {
            audio_root: Some(root.clone()),
            ..Default::default()
        };
        let csd = blue_host::compile(&doc, true, &host).unwrap();
        assert!(csd.contains("diskin2"));
        let job = Job::default();
        let staged = job
            .stage(
                &csd,
                &root,
                Destination::new(&root.join("replay.wav")).unwrap(),
                7,
            )
            .unwrap();
        let audio = staged.metadata.unwrap();
        assert_eq!(audio.channels, 2);
        assert!(audio.frames.abs_diff(metadata.frames) <= 1);
        let replay = staged.publish(job.cancellation()).unwrap();
        doc.submit(doc.unfreeze_operation(frozen.key.to_opaque_id()))
            .unwrap()
            .unwrap();
        assert_eq!(doc.project().unwrap().checked_save_xml().unwrap(), original);
        assert_eq!(fs::read(&clip).unwrap(), bytes);
        for file in [clip, replay] {
            let (rate, pcm) = crate::test_support::stereo_pcm16(&fs::read(file).unwrap());
            assert_eq!(rate, 44_100);
            let tone = &pcm[11_025..33_075];
            assert!(tone.iter().any(|sample| sample.unsigned_abs() > 2_000));
            let crossings = tone.windows(2).filter(|p| p[0] <= 0 && p[1] > 0).count();
            assert!(crossings.abs_diff(220) <= 1, "{crossings} crossings");
        }
    }

    fn tracker_project(xml: &str) -> (ProjectDocument, String) {
        let mut doc = ProjectDocument::default();
        let report = doc.load_xml(xml, "tracker-freeze.blue", "tracker");
        assert!(report.ok, "{report:?}");
        let id = doc.keyed_score_timeline()[0].layers[0].objects[1]
            .key
            .to_opaque_id();
        (doc, id)
    }

    #[test]
    fn tracker_freeze_bad_template_preserves_the_source_and_existing_recording() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        fs::write(root.join("freeze0.wav"), b"original").unwrap();
        let xml = crate::test_support::TRACKER_FREEZE.replace("&lt;START&gt;", "invalid-time");
        let (doc, id) = tracker_project(&xml);
        let saved = doc.project().unwrap().checked_save_xml().unwrap();
        let host = blue_host::Options {
            audio_root: Some(root.clone()),
            ..Default::default()
        };
        let result = prepare_freeze(
            &doc,
            &[(id, FreezeMode::Freeze)],
            &root,
            None,
            host,
            &Job::default(),
        );
        let error = result.err().expect("invalid tracker row must not render");
        assert!(error.starts_with("CSD generation failed"), "{error}");
        assert_eq!(saved, doc.project().unwrap().checked_save_xml().unwrap());
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        assert_eq!(fs::read(root.join("freeze0.wav")).unwrap(), b"original");
    }

    #[test]
    #[ignore = "requires Blue Engine and Csound 7; writes disposable WAVs"]
    fn managed_tracker_freeze_preserves_silence_tone_and_placement_on_replay() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let host = blue_host::Options {
            audio_root: Some(root.clone()),
            ..Default::default()
        };
        let (mut doc, id) = tracker_project(crate::test_support::TRACKER_FREEZE);
        let job = Job::default();
        let items = [(id, FreezeMode::Freeze)];
        assert!(freeze_items_current(&doc, &items));
        let prepared = prepare_freeze(&doc, &items, &root, None, host.clone(), &job).unwrap();
        let frozen = prepared
            .commit(job.cancellation(), |op| doc.submit(*op).unwrap().is_some())
            .unwrap();
        let saved = doc.project().unwrap().checked_save_xml().unwrap();
        let (reopened, _) = tracker_project(&saved);
        let csd = blue_host::compile(&reopened, true, &host).unwrap();
        assert!(csd.contains("diskin2"));
        let job = Job::default();
        let replay = job
            .stage(
                &csd,
                &root,
                Destination::new(&root.join("replay.wav")).unwrap(),
                7,
            )
            .unwrap()
            .publish(job.cancellation())
            .unwrap();

        // The Tracker starts at beat two in the project. Its own first
        // second is silent, then the grid emits a single 440 Hz test tone.
        for (path, offset) in [(frozen, 0usize), (replay, 88_200)] {
            let (rate, samples) = crate::test_support::stereo_pcm16(&fs::read(path).unwrap());
            assert_eq!(rate, 44100);
            assert!(
                samples.len().abs_diff(offset + 88_200) <= 1,
                "{}",
                samples.len()
            );
            if offset != 0 {
                // The sibling has the same display name. It must still own the
                // first two seconds, with its own pitch after the XML reload.
                let sibling = &samples[11_025..33_075];
                assert!(sibling.iter().any(|v| v.unsigned_abs() > 2000));
                let crossings = sibling.windows(2).filter(|p| p[0] <= 0 && p[1] > 0).count();
                assert!(crossings.abs_diff(330) <= 1, "{crossings}");
            }
            let slice = &samples[offset..];
            assert!(slice[512..43_900].iter().all(|v| v.unsigned_abs() <= 2));
            let tone = &slice[55_125..77_175];
            assert!(tone.iter().any(|v| v.unsigned_abs() > 2000));
            let crossings = tone.windows(2).filter(|p| p[0] <= 0 && p[1] > 0).count();
            assert!(crossings.abs_diff(220) <= 1, "{crossings}");
        }
    }
}
