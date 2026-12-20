//! One project-owned Freeze operation. The worker owns temporary files and
//! the process. Only the original window can publish the completed result.
use super::{
    Command, EditOwner, Playback, Timeline, Workbench, files,
    offline::{Completed, Job, Run},
};
use crate::engine::offline::Destination;
use blue_data::project::FreezeMode;
use gpui_kit::{Context, Entity, Window};
use std::{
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
        if request.mode == FreezeMode::Unfreeze {
            let op = doc.unfreeze_operation(request.target.clone());
            self.run_project_command(
                Command::Operation(Box::new(op), "Unfreeze SoundObject"),
                window,
                cx,
            );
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
        let Some((mut host, snapshot)) = editor.disk_snapshot() else {
            return;
        };
        if host.audio_root.is_none() {
            files::alert(
                "Freeze needs local audio access. Open the saved project with --audio-root set to its directory.",
                window,
                cx,
            );
            return;
        }
        let reserved = history.highest_freeze();
        let job = Arc::new(Job::default());
        let token = job.clone();
        host.cancelled = token.cancellation().compilation();
        let destination = directory.clone();
        let target = request.target.clone();
        let worker = thread::Builder::new().name("blue-freeze".into()).spawn(
            move || -> Result<Completed, String> {
                token
                    .cancellation()
                    .check()
                    .map_err(|error| error.to_string())?;
                let root = freeze_root(&destination, host.audio_root.as_deref())?;
                let name = next_name(&root, reserved).map_err(|error| error.to_string())?;
                let prepared = snapshot
                    .into_freeze_render_snapshot(&target)
                    .map_err(|error| error.to_string())?;
                let properties = prepared
                    .project_properties()
                    .map_err(|error| error.to_string())?;
                if properties.disk_complete_override || !properties.disk_advanced.trim().is_empty()
                {
                    return Err(
                        "Clear advanced and complete disk overrides before freezing to WAV.".into(),
                    );
                }
                let output = Destination::new(&destination.join(&name))
                    .map_err(|error| error.to_string())?;
                let csd = blue_host::compile_observed(&prepared, true, &host)
                    .0
                    .map_err(|error| format!("CSD generation failed: {error}"))?;
                if output.directory() != root {
                    return Err("The project directory changed during Freeze.".into());
                }
                let staged = token
                    .stage(&csd, &root, output, 7)
                    .map_err(|error| error.to_string())?;
                Ok(Completed::Freeze {
                    filename: name,
                    staged: Box::new(staged),
                })
            },
        );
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
                title: "Freeze SoundObject",
                path: directory,
                job,
                worker,
            },
            move |workbench, complete, window, cx| {
                let Completed::Freeze { filename, staged } = complete else {
                    return Err("Unexpected disk export result.".into());
                };
                token.cancellation().check().map_err(|error| error.to_string())?;
                let authority = source.upgrade().zip(project.upgrade()).filter(|(timeline, project)| {
                    workbench.timeline_host(cx) == Some(window.window_handle())
                        && workbench.timeline.as_ref() == Some(timeline)
                        && matches!(&workbench.playback, Playback::Project(active) if active == project)
                        && timeline.read(cx).freeze_current(&request, window, cx)
                        && project.read(cx).path() == Some(path.as_path())
                });
                let Some((_, project)) = authority else {
                    return Err("The project, selected object or Score window changed during Freeze.".into());
                };
                if !workbench.freeze_drafts_ready(window, cx) {
                    return Err("Pending edits prevented Freeze from being committed.".into());
                }
                let editor = project.read(cx);
                let doc = editor.history().ok_or("The project is no longer editable.")?.document();
                let op = doc
                    .freeze_operation(request.target, filename, staged.metadata.channels, staged.metadata.seconds())
                    .map_err(|error| error.to_string())?;
                let output = staged.publish(token.cancellation()).map_err(|error| error.to_string())?;
                if !workbench.run_project_command(Command::Operation(Box::new(op), "Freeze SoundObject"), window, cx) {
                    fs::remove_file(&output).map_err(|error| {
                        format!("Freeze could not edit the project. Could not remove {}: {error}", output.display())
                    })?;
                    return Err("Freeze could not edit the project.".into());
                }
                // History, reopened projects and other objects can refer to the
                // artifact after Unfreeze. Leave accepted audio on disk.
                Ok(output)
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

fn freeze_root(directory: &Path, grant: Option<&Path>) -> Result<PathBuf, String> {
    let root = directory
        .canonicalize()
        .map_err(|error| error.to_string())?;
    if grant != Some(root.as_path()) {
        return Err("Set --audio-root to the saved project's directory before freezing.".into());
    }
    Ok(root)
}

fn next_name(directory: &Path, mut last: Option<u64>) -> io::Result<String> {
    for entry in fs::read_dir(directory)? {
        let name = entry?.file_name();
        last = last.max(name.to_str().and_then(crate::history::freeze_number));
    }
    let next = match last {
        Some(number) => number
            .checked_add(1)
            .ok_or_else(|| io::Error::other("Freeze filename sequence exhausted"))?,
        None => 0,
    };
    Ok(format!("freeze{next}.wav"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{history::ProjectHistory, test_support::SINE};
    use blue_data::project::ProjectDocument;

    #[test]
    fn freeze_names_advance_past_existing_wave_and_aiff() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path();
        assert_eq!(next_name(path, None).unwrap(), "freeze0.wav");
        fs::write(path.join("freeze0.wav"), "first").unwrap();
        fs::write(path.join("freeze7.aif"), "historical").unwrap();
        fs::write(path.join("freeze-pattern.wav"), "unrelated").unwrap();
        assert_eq!(next_name(path, None).unwrap(), "freeze8.wav");
        assert_eq!(
            next_name(path, crate::history::freeze_number(r"lost\FREEZE12.WAV")).unwrap(),
            "freeze13.wav"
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
            next_name(folder.path(), history.highest_freeze()).unwrap(),
            "freeze1.wav"
        );
        history.travel(true).unwrap();
        assert!(!history.dirty());
    }

    #[test]
    #[ignore = "requires Blue Engine and Csound 7; writes disposable WAVs"]
    fn managed_freeze_and_frozen_playback_render_valid_waves() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(SINE, "freeze.blue", "test").ok);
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
        let metadata = staged.metadata;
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
        let xml = doc.project().unwrap().checked_save_xml().unwrap();
        assert!(doc.load_xml(&xml, "freeze.blue", "reopen").ok);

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
        assert_eq!(staged.metadata.channels, 2);
        assert!(staged.metadata.frames.abs_diff(metadata.frames) <= 1);
        let replay = staged.publish(job.cancellation()).unwrap();
        for file in [clip, replay] {
            let (rate, pcm) = crate::test_support::stereo_pcm16(&fs::read(file).unwrap());
            assert_eq!(rate, 44_100);
            let tone = &pcm[11_025..33_075];
            assert!(tone.iter().any(|sample| sample.unsigned_abs() > 2_000));
            let crossings = tone.windows(2).filter(|p| p[0] <= 0 && p[1] > 0).count();
            assert!(crossings.abs_diff(220) <= 1, "{crossings} crossings");
        }
    }
}
