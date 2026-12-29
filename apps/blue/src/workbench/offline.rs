//! Project-owned Render to Disk and CSD export. The worker owns the captured
//! document, Csound process and unpublished files. The dialog owns presentation.
mod freeze_progress;
use super::{PanelKey, Playback, Workbench, files, freeze::PreparedFreeze};
use crate::style::BlueButton;
use crate::style::{BlueTypography, TextRole};
use crate::{
    engine::{
        Gate, Log,
        offline::{
            Cancellation, Destination, StagedWave,
            command::{self, DiskOutput, OpenCommand, RenderPlan},
            open, stage_audio, stage_wave,
        },
    },
    style::{palette, unit},
};
use blue_data::project::{ProjectDocument, ProjectProperties};
use gpui_kit::{
    component::{
        ActiveTheme, Disableable, WindowExt,
        button::Button,
        dialog::{DialogEntrance, DialogId},
    },
    prelude::*,
    *,
};
use std::{
    io,
    path::{Path, PathBuf},
    sync::{
        Arc, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Export {
    Wave,
    WaveAndPlay,
    WaveAndOpen,
    Csd,
}

impl Export {
    fn title(self) -> &'static str {
        match self {
            Self::Wave => "Render to Disk",
            Self::WaveAndPlay => "Render to Disk and Play",
            Self::WaveAndOpen => "Render to Disk and Open",
            Self::Csd => "Generate CSD to File",
        }
    }

    /// Add a missing extension and check the path before any work starts.
    fn destination(
        self,
        path: PathBuf,
        disk: &DiskOutput,
    ) -> Result<(PathBuf, Option<command::Format>), String> {
        if !path.is_absolute() || path.file_name().is_none() {
            return Err("Choose an absolute output file path.".into());
        }
        if self != Self::Csd {
            let (path, format) = disk.output(&path, self == Self::WaveAndPlay)?;
            return Ok((path, Some(format)));
        }
        let path = if path.extension().is_none() {
            path.with_extension("csd")
        } else {
            path
        };
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("csd"))
        {
            return Err("Choose a .csd file.".into());
        }
        Ok((path, None))
    }

    /// The normal disk render, or CSD export, of a chosen or configured path.
    pub(super) fn target(
        self,
        path: PathBuf,
        disk: &DiskOutput,
        properties: &ProjectProperties,
    ) -> Result<Target, String> {
        let (path, format) = self.destination(path, disk)?;
        Ok(Target {
            export: self,
            plan: format
                .map(|format| disk.plan(properties, format, self == Self::WaveAndPlay))
                .transpose()?,
            path,
            exists: None,
        })
    }

    /// A complete override names its own output, so there is no picker.
    fn override_target(
        self,
        properties: &ProjectProperties,
        legacy_command: &str,
        directory: Option<&Path>,
    ) -> Result<Target, String> {
        let (plan, named) =
            command::plan_override(properties, legacy_command, self == Self::WaveAndPlay)?;
        Ok(Target {
            export: self,
            path: command::resolve_destination(&named, directory)?,
            plan: Some(plan),
            exists: Some(
                "The complete override's output file already exists. Change its -o file name in Project Properties.",
            ),
        })
    }

    /// Refusals that no choice in the file picker could avoid.
    fn preflight(self, disk: &DiskOutput, properties: &ProjectProperties) -> Result<(), String> {
        if self == Self::Csd {
            return Ok(());
        }
        if self == Self::WaveAndPlay {
            let format = disk.output(Path::new("render.wav"), true)?.1;
            return disk.plan(properties, format, true).map(|_| ());
        }
        // A sample-only --format=vorbis can still succeed if the user chooses
        // OGG. Probe both valid defaults and let target() check the actual path.
        let wav = command::Format {
            container: command::Container::Wav,
            sample: Some(command::SampleFormat::Short),
        };
        let ogg = command::Format {
            container: command::Container::Ogg,
            sample: None,
        };
        disk.plan(properties, wav, false)
            .or_else(|error| disk.plan(properties, ogg, false).map_err(|_| error))
            .map(|_| ())
    }

    fn configured(
        self,
        properties: &ProjectProperties,
        directory: Option<&Path>,
    ) -> Option<PathBuf> {
        let name = Path::new(properties.filename.trim());
        if self == Self::Csd || properties.ask_on_render || name.as_os_str().is_empty() {
            return None;
        }
        if name.is_absolute() {
            return Some(name.to_owned());
        }
        // A relative name on an unsaved project needs an explicit location.
        directory.map(|directory| directory.join(name))
    }

    fn suggested_name(
        self,
        properties: &ProjectProperties,
        path: Option<&Path>,
        disk: &DiskOutput,
    ) -> String {
        let extension = match self {
            Self::Csd => "csd",
            Self::WaveAndPlay => "wav",
            Self::Wave | Self::WaveAndOpen => disk
                .format_enabled
                .then_some(disk.format)
                .map_or("wav", command::Container::extension),
        };
        let configured = (self != Self::Csd)
            .then(|| Path::new(properties.filename.trim()).file_name())
            .flatten()
            .map(Path::new);
        if let Some(name) = configured {
            let keep = name
                .extension()
                .is_some_and(|ext| self != Self::WaveAndPlay || ext.eq_ignore_ascii_case("wav"));
            let name = if keep {
                name.to_owned()
            } else {
                name.with_extension(extension)
            };
            return name.to_string_lossy().into_owned();
        }
        let stem = path
            .and_then(Path::file_stem)
            .and_then(|name| name.to_str())
            .unwrap_or("Untitled");
        format!("{stem}.{extension}")
    }
}

/// One checked export: what to run and where to publish it.
pub(super) struct Target {
    export: Export,
    path: PathBuf,
    /// `None` exports the CSD.
    plan: Option<RenderPlan>,
    /// Explains an occupied destination that the user did not just pick.
    exists: Option<&'static str>,
}

#[cfg(test)]
type BeforeWavePublication = Box<dyn FnOnce(&Cancellation) -> io::Result<()> + Send>;

#[derive(Default)]
pub(super) struct Job {
    #[cfg(test)]
    before_wave_publication: std::sync::Mutex<Option<BeforeWavePublication>>,
    #[cfg(test)]
    pub(super) cancel_after_first_stage: AtomicBool,
    freeze: std::sync::Mutex<Option<freeze_progress::Progress>>,
    cancel: Cancellation,
    skip_followup: AtomicBool,
    rendering: AtomicBool,
    /// Bitmask of `[bool; 4]` permission slots exercised by this job.
    runs_mask: std::sync::atomic::AtomicU8,
    micros: AtomicU64,
    log: Log,
    /// Captured with the render's settings at start.
    open_command: String,
    gate: Option<Gate>,
}

pub(super) struct Run {
    pub(super) title: &'static str,
    pub(super) path: PathBuf,
    pub(super) job: Arc<Job>,
    pub(super) worker: thread::JoinHandle<WorkerResult>,
}

impl Job {
    pub(super) fn set_runs(&self, runs: [bool; 4]) {
        let mut mask = 0u8;
        for (i, &flag) in runs.iter().enumerate() {
            if flag {
                mask |= 1 << i;
            }
        }
        self.runs_mask.store(mask, Ordering::Release);
    }

    pub(super) fn runs(&self) -> [bool; 4] {
        let mask = self.runs_mask.load(Ordering::Acquire);
        [mask & 1 != 0, mask & 2 != 0, mask & 4 != 0, mask & 8 != 0]
    }

    pub(super) fn cancel(&self) {
        // A published file can win the publication race while playback or
        // reveal is still pending on the app thread.
        self.skip_followup.store(true, Ordering::Release);
        self.cancel.request();
    }

    pub(super) fn stage(
        &self,
        csd: &str,
        cwd: &Path,
        destination: Destination,
        message_level: u8,
    ) -> io::Result<StagedWave> {
        self.render_progress(0.);
        stage_wave(
            csd,
            cwd,
            destination,
            message_level,
            &self.cancel,
            self.log.clone(),
            |seconds| self.render_progress(seconds),
        )
    }

    /// Cancel a tool's render that may no longer go on.
    fn confirm(&self) -> Result<(), String> {
        if self.gate.as_ref().is_some_and(|gate| !gate()) {
            self.cancel();
        }
        self.cancel.check().map_err(|error| error.to_string())
    }

    pub(super) fn cancellation(&self) -> &Cancellation {
        &self.cancel
    }

    fn run(
        &self,
        target: &Target,
        directory: Option<&Path>,
        document: &ProjectDocument,
        mut host: blue_host::Options,
    ) -> Result<PathBuf, String> {
        let output_error = |error: io::Error| match target.exists {
            Some(message) if error.kind() == io::ErrorKind::AlreadyExists => message.to_owned(),
            _ => error.to_string(),
        };
        self.confirm()?;
        let destination = Destination::new(&target.path).map_err(output_error)?;
        host.cancelled = self.cancel.compilation();
        // The session already bound the audio root. Re-canonicalizing here
        // could grant a replacement symlink's target after the original moved.
        let csd = blue_host::compile_observed(document, true, &host)
            .0
            .map_err(crate::script_permission::app_wording)
            .map_err(|error| format!("{COMPILE_FAILED}{error}"))?;
        self.cancel.check().map_err(|e| e.to_string())?;
        let Some(plan) = &target.plan else {
            return destination
                .export_csd(&csd, &self.cancel)
                .map_err(|e| e.to_string());
        };
        // An unsaved project gets a private working directory, independently
        // of the chosen destination and any local-audio grant.
        let temporary;
        let cwd = match directory {
            Some(directory) => directory,
            None => {
                temporary = tempfile::tempdir().map_err(|e| e.to_string())?;
                temporary.path()
            }
        };
        crate::engine::executable().map_err(|error| format!("{NO_ENGINE}{error}"))?;
        self.micros.store(0, Ordering::Relaxed);
        self.rendering.store(true, Ordering::Release);
        stage_audio(
            &csd,
            cwd,
            destination,
            plan,
            &self.cancel,
            self.log.clone(),
            |seconds| {
                self.micros
                    .store((seconds * 1_000_000.) as u64, Ordering::Relaxed);
            },
        )
        .and_then(|staged| {
            #[cfg(test)]
            if let Some(before) = self.before_wave_publication.lock().unwrap().take() {
                before(&self.cancel)?;
            }
            if target.export == Export::WaveAndPlay {
                staged.check_playable()?;
            }
            if self.confirm().is_err() {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "Cancelled"));
            }
            staged.publish(&self.cancel)
        })
        .map_err(output_error)
    }
}

pub(super) const COMPILE_FAILED: &str = "CSD generation failed: ";
pub(super) const NO_ENGINE: &str = "Blue Engine is unavailable. ";

/// A render that a tool asked for.
pub(super) struct Caller {
    pub(super) report: Report,
    /// Checked before the work and again before publication.
    pub(super) gate: Gate,
}

/// Hears a job's result on its thread, and whether it was cancelled.
pub(super) type Report = Box<dyn FnOnce(Result<&PathBuf, &String>, bool) + Send>;

pub(super) enum Completed {
    Export { path: PathBuf, export: Export },
    Freeze(PreparedFreeze),
}

type WorkerResult = Result<Completed, String>;

struct Worker {
    job: Arc<Job>,
    thread: thread::JoinHandle<WorkerResult>,
}

enum WorkerStatus {
    Running,
    Exited(Worker),
    Released,
}

#[derive(Default)]
struct Workers {
    #[cfg(test)]
    before_wave_publication: Option<BeforeWavePublication>,
    #[cfg(test)]
    before_job: Option<std::sync::mpsc::Receiver<()>>,
    #[cfg(test)]
    revealed_paths: Vec<PathBuf>,
    #[cfg(test)]
    failed: Option<String>,
    active: Vec<Worker>,
    quit_waiting: bool,
}

impl Global for Workers {}

impl Workers {
    fn cancel_all(&self) {
        for worker in &self.active {
            worker.job.cancel();
        }
    }

    fn poll(&mut self, job: &Arc<Job>) -> WorkerStatus {
        let Some(index) = self
            .active
            .iter()
            .position(|worker| Arc::ptr_eq(&worker.job, job))
        else {
            return WorkerStatus::Released;
        };
        if self.active[index].thread.is_finished() {
            WorkerStatus::Exited(self.active.swap_remove(index))
        } else {
            WorkerStatus::Running
        }
    }
}

#[cfg(test)]
pub(crate) fn idle(cx: &App) -> bool {
    cx.global::<Workers>().active.is_empty()
}

/// Stop the next job before it starts until the returned end is dropped.
#[cfg(test)]
impl Workbench {
    /// Whether the render that a tool asked for may still go on.
    pub(crate) fn render_allowed(&self) -> bool {
        let gate = self.offline.as_ref().and_then(|job| job.gate.as_ref());
        gate.is_some_and(|gate| gate())
    }
}

#[cfg(test)]
pub(crate) fn hold_next_job(cx: &mut App) -> std::sync::mpsc::Sender<()> {
    let (release, held) = std::sync::mpsc::channel();
    cx.global_mut::<Workers>().before_job = Some(held);
    release
}

/// Cancel the next job after its audio is ready and before it is published.
#[cfg(test)]
pub(crate) fn cancel_before_publication(cx: &mut App) {
    cx.global_mut::<Workers>().before_wave_publication = Some(Box::new(|cancel| {
        cancel.request();
        Ok(())
    }));
}

pub(crate) fn install(cx: &mut App) {
    if cx.has_global::<Workers>() {
        return;
    }
    cx.set_global(Workers::default());
    cx.on_app_quit(|cx| {
        // Fallback for platform shutdown that bypasses the last-window path.
        let workers = cx.global_mut::<Workers>();
        workers.cancel_all();
        let active = std::mem::take(&mut workers.active);
        let executor = cx.background_executor().clone();
        async move {
            if !active.is_empty() {
                executor
                    .spawn(async move {
                        for worker in active {
                            let _ = worker.thread.join();
                        }
                    })
                    .await;
            }
        }
    })
    .detach();
}

/// Give the renderer time to cancel, reap the child and clean its private
/// stage before the last window's close exits the process.
pub(crate) fn quit(cx: &mut App) {
    if let Some(workers) = cx.try_global::<Workers>()
        && !workers.active.is_empty()
    {
        let workers = cx.global_mut::<Workers>();
        workers.quit_waiting = true;
        workers.cancel_all();
        return;
    }
    #[cfg(target_os = "macos")]
    crate::macos::guard(None);
    cx.quit();
}

impl Workbench {
    pub(super) fn can_export_project(&self, cx: &App) -> bool {
        !self.picking
            && self.offline.is_none()
            && matches!(&self.playback, Playback::Project(project) if project.read(cx).transport().is_some())
    }

    pub(super) fn can_render_and_play(&self, cx: &App) -> bool {
        self.media_tools.is_some() && self.can_export_project(cx)
    }

    pub(super) fn render_and_play(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.can_render_and_play(cx) {
            self.export_project(Export::WaveAndPlay, window, cx);
        }
    }

    pub(super) fn render_and_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.export_project(Export::WaveAndOpen, window, cx);
    }

    pub(super) fn export_project(
        &mut self,
        export: Export,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_export_project(cx) || self.file_action_blocked(window, cx) {
            return;
        }
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let project = project.clone();
        if !self.settle_timeline_edits(window, cx) {
            return;
        }
        if !self.permit_scripts(
            |document| document.render_script_needs(true),
            window,
            cx,
            move |shell, window, cx| shell.export_project(export, window, cx),
        ) {
            return;
        }
        // Settings edits made while choosing or rendering do not affect this export.
        let disk = crate::settings::current(cx).disk_output;
        let editor = project.read(cx);
        if editor.pending(cx) {
            files::alert(
                "Apply or discard pending edits before generating the project.",
                window,
                cx,
            );
            return;
        }
        let Some(properties) = editor.project_properties() else {
            return;
        };
        // Unsaved imports have a media base, never a trusted output path.
        let trusted = editor
            .path()
            .is_some()
            .then(|| editor.save_directory())
            .flatten();
        let target = if export != Export::Csd && properties.disk_complete_override {
            let Some((_, document)) = editor.disk_snapshot() else {
                return;
            };
            Some(export.override_target(&properties, document.legacy_disk_command(), trusted))
        } else {
            editor
                .path()
                .and_then(|_| export.configured(&properties, trusted))
                .map(|path| {
                    export.target(path, &disk, &properties).map(|target| Target {
                        exists: Some(
                            "The configured output file already exists. Choose a different filename or enable Ask on Render in Project Properties.",
                        ),
                        ..target
                    })
                })
        };
        match target {
            Some(Ok(target)) => {
                self.start_offline(target, disk.open_command, None, window, cx);
                return;
            }
            Some(Err(error)) => return files::alert(&error, window, cx),
            None => {}
        }
        if let Err(error) = export.preflight(&disk, &properties) {
            return files::alert(&error, window, cx);
        }
        let directory = editor
            .save_directory()
            .map(PathBuf::from)
            .or_else(std::env::home_dir)
            .unwrap_or_else(std::env::temp_dir);
        let name = export.suggested_name(&properties, editor.path(), &disk);
        let Some(snapshot) = project.update(cx, |p, cx| p.begin_prompt(cx)) else {
            return;
        };
        self.picking = true;
        cx.notify();
        let spec = match export {
            Export::Wave => crate::file_dialog::specs::RENDER_TO_DISK,
            Export::WaveAndPlay => crate::file_dialog::specs::RENDER_AND_PLAY,
            Export::WaveAndOpen => crate::file_dialog::specs::RENDER_AND_OPEN,
            Export::Csd => crate::file_dialog::specs::EXPORT_CSD,
        };
        let selection = crate::file_dialog::save_path(
            spec.request()
                .starting_folder(Some(directory))
                .suggested_name(Some(&name)),
            window,
            cx,
        );
        cx.spawn_in(window, async move |shell, cx| {
            let result = selection.await.map_err(|e| e.to_string());
            // Clear the originating project's prompt even if the window now
            // shows a different Kit root.
            let _ = cx.update(|window, cx| {
                let current = project.update(cx, |project, cx| project.finish_prompt(snapshot, cx));
                let _ = shell.update(cx, |shell, cx| {
                    shell.picking = false;
                    cx.notify();
                    if !Self::owns_window(window, cx) {
                        return;
                    }
                    match result {
                        Ok(None) => {}
                        Ok(Some(path)) if current
                            && matches!(&shell.playback, Playback::Project(current) if current == &project)
                            && !shell.competing_project_draft(cx)
                            && !shell.timeline_renaming(cx) =>
                        {
                            match export.target(path, &disk, &properties) {
                                Ok(target) => shell.start_offline(target, disk.open_command, None, window, cx),
                                Err(error) => files::alert(&error, window, cx),
                            }
                        }
                        Ok(Some(_)) => files::alert("The project changed while choosing a file. Try again.", window, cx),
                        Err(error) => files::alert(&error, window, cx),
                    }
                });
            });
        }).detach();
    }

    pub(super) fn start_offline(
        &mut self,
        target: Target,
        open_command: String,
        caller: Option<Caller>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Playback::Project(project) = &self.playback else {
            return;
        };
        let editor = project.read(cx);
        if let Some(source) = editor.source_directory()
            && let Err(error) = source.save_changes_base(&target.path)
        {
            files::alert(&error.to_string(), window, cx);
            return;
        }
        let Some((host, document)) = editor.disk_snapshot() else {
            return;
        };
        let needs = document.render_script_needs(true);
        let runs = crate::script_permission::runs_flags(&needs, &host);
        let directory = editor.directory().map(PathBuf::from);
        let (report, gate) = match caller {
            Some(Caller { report, gate }) => (Some(report), Some(gate)),
            None => (None, None),
        };
        let job = Arc::new(Job {
            gate,
            #[cfg(test)]
            before_wave_publication: cx
                .global_mut::<Workers>()
                .before_wave_publication
                .take()
                .into(),
            open_command,
            ..Job::default()
        });
        job.set_runs(runs);
        let worker_job = job.clone();
        #[cfg(test)]
        let held = cx.global_mut::<Workers>().before_job.take();
        let (export, path) = (target.export, target.path.clone());
        let worker = match thread::Builder::new()
            .name("blue-disk-render".into())
            .spawn(move || {
                #[cfg(test)]
                if let Some(held) = held {
                    let _ = held.recv();
                }
                let result = worker_job.run(&target, directory.as_deref(), &document, host);
                if let Some(report) = report {
                    report(result.as_ref(), worker_job.cancel.cancelled());
                }
                result.map(|path| Completed::Export { path, export })
            }) {
            Ok(worker) => worker,
            Err(error) => {
                files::alert(&error.to_string(), window, cx);
                return;
            }
        };
        self.show_export(
            Run {
                title: export.title(),
                job,
                path,
                worker,
            },
            window,
            cx,
        );
    }

    fn show_export(&mut self, run: Run, window: &mut Window, cx: &mut Context<Self>) {
        self.show_offline(
            run,
            |_, complete, _, _| match complete {
                Completed::Export { path, .. } => Ok(path),
                Completed::Freeze(_) => Err("Unexpected Freeze result.".into()),
            },
            window,
            cx,
        );
    }

    /// Wait for a render and give its error. `None` if none failed.
    #[cfg(test)]
    pub(crate) fn script_render_error(&mut self, cx: &mut Context<Self>) -> Option<String> {
        self.offline.as_ref()?;
        match cx.global_mut::<Workers>().active.pop() {
            Some(worker) => worker.thread.join().unwrap().err(),
            // The dialog's monitor already has the result.
            None => cx.global::<Workers>().failed.clone(),
        }
    }

    pub(super) fn show_offline(
        &mut self,
        run: Run,
        finish: impl FnOnce(
            &mut Self,
            Completed,
            &mut Window,
            &mut Context<Self>,
        ) -> Result<PathBuf, String>
        + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Run {
            title,
            path,
            job,
            worker,
        } = run;
        cx.global_mut::<Workers>().active.push(Worker {
            job: job.clone(),
            thread: worker,
        });
        self.offline = Some(job.clone());
        let before_rev = match &self.playback {
            Playback::Project(project) => project.read(cx).revocations(),
            _ => [0; 4],
        };
        let restore = window.focused(cx);
        let parent = cx.weak_entity();
        let dialog = cx.new(|cx| Status {
            job: job.clone(),
            path,
            focus: cx.focus_handle(),
            owner: parent.clone(),
            restore,
            id: None,
            phase: "Generating disk CSD…".into(),
            freeze: None,
            log: None,
            note: None,
            finished: false,
        });
        // The Workbench owns the operation. The dialog remains open after
        // completion so progress and final diagnostics are readable.
        let body = dialog.clone();
        let id = window.open_dialog(cx, move |view, window, _| {
            let escape = body.clone();
            crate::style::dialog(view)
                .centered()
                .entrance(DialogEntrance::None)
                .w(unit(490.)
                    .to_pixels(window.rem_size())
                    .min(window.viewport_size().width * 0.93))
                .rounded(unit(8.))
                .bg(rgb(palette::POPOVER))
                .border_color(rgba(palette::MENU_BORDER))
                .title(title)
                .close_button(false)
                .overlay_closable(false)
                .on_ok(|_, _, _| false)
                .on_cancel(move |_, window, cx| {
                    escape.update(cx, |status, cx| status.dismiss(window, cx));
                    false
                })
                .child(body.clone())
        });
        dialog.update(cx, |status, cx| {
            status.id = Some(id);
            status.refresh(cx);
            status.focus.focus(window, cx);
        });
        let host_window = window.window_handle();
        let executor = cx.background_executor().clone();
        // This observer lives with the app, even after its window closes.
        // It releases the join handle only after the worker's cleanup completed.
        cx.to_async()
            .spawn(async move |cx| {
                loop {
                    match cx.update(|cx| cx.global_mut::<Workers>().poll(&job)) {
                        WorkerStatus::Released => break,
                        WorkerStatus::Running => {
                            let _ = host_window.update(cx, |_, _, cx| {
                                dialog.update(cx, |status, cx| status.refresh(cx))
                            });
                        }
                        WorkerStatus::Exited(worker) => {
                            let result = worker.thread.join().unwrap_or_else(|_| {
                                Err("The disk render worker stopped unexpectedly.".into())
                            });
                            let _ = host_window.update(cx, |_, window, cx| {
                                let export = match &result {
                                    Ok(Completed::Export { export, .. }) => Some(*export),
                                    _ => None,
                                };
                                let result = result.and_then(|completed| {
                                    parent
                                        .update(cx, |workbench, cx| {
                                            let revoked = match &workbench.playback {
                                                Playback::Project(project) => {
                                                    let now = project.read(cx).revocations();
                                                    crate::script_permission::overlaps_revoked(
                                                        job.runs(),
                                                        crate::script_permission::revoked_diff(
                                                            before_rev, now,
                                                        ),
                                                    )
                                                }
                                                _ => false,
                                            };
                                            if revoked {
                                                return Err(
                                                    crate::script_permission::REVOKED.into()
                                                );
                                            }
                                            if !Self::owns_window(window, cx)
                                                || !workbench.offline.as_ref().is_some_and(
                                                    |current| Arc::ptr_eq(current, &job),
                                                )
                                            {
                                                return Err(
                                                    "The originating render is no longer active."
                                                        .into(),
                                                );
                                            }
                                            finish(workbench, completed, window, cx)
                                        })
                                        .map_err(|error| error.to_string())?
                                });
                                let followup = match (export, &result) {
                                    (
                                        Some(export @ (Export::WaveAndPlay | Export::WaveAndOpen)),
                                        Ok(path),
                                    ) if !job.skip_followup.load(Ordering::Acquire) => {
                                        Some((export, path.clone()))
                                    }
                                    _ => None,
                                };
                                dialog.update(cx, |status, cx| {
                                    status.finish(result, cx);
                                    if matches!(followup, Some((Export::WaveAndPlay, _))) {
                                        status.dismiss(window, cx);
                                    }
                                });
                                match followup {
                                    Some((Export::WaveAndPlay, path)) => {
                                        // Let dismissal restore focus before the panel takes it.
                                        // A replacement root must not inherit the completed render.
                                        let origin = parent.clone();
                                        let job = job.clone();
                                        cx.defer(move |cx| {
                                            let _ = super::frames::with_main(
                                                &origin,
                                                host_window,
                                                cx,
                                                |workbench, window, cx| {
                                                    if workbench.offline.is_none()
                                                        && !job
                                                            .skip_followup
                                                            .load(Ordering::Acquire)
                                                    {
                                                        workbench.activate_panel_with_file(
                                                            PanelKey::AudioPlayer,
                                                            Some(path),
                                                            window,
                                                            cx,
                                                        );
                                                    }
                                                },
                                            );
                                        });
                                    }
                                    Some((Export::WaveAndOpen, path)) => {
                                        match OpenCommand::parse(&job.open_command) {
                                            Ok(Some(command)) => dialog.update(cx, |status, cx| {
                                                status.open_with(&command, &path, cx)
                                            }),
                                            Ok(None) => {
                                                #[cfg(test)]
                                                cx.global_mut::<Workers>()
                                                    .revealed_paths
                                                    .push(path);
                                                #[cfg(not(test))]
                                                cx.reveal_path(&path);
                                            }
                                            Err(error) => dialog
                                                .update(cx, |status, cx| status.report(error, cx)),
                                        }
                                    }
                                    _ => {}
                                }
                            });
                            cx.update(|cx| {
                                let workers = cx.global_mut::<Workers>();
                                if workers.active.is_empty()
                                    && std::mem::take(&mut workers.quit_waiting)
                                    && cx.windows().is_empty()
                                {
                                    quit(cx);
                                }
                            });
                            break;
                        }
                    }
                    executor.timer(Duration::from_millis(75)).await;
                }
            })
            .detach();
        cx.notify();
    }

    pub(super) fn cancel_offline(&mut self) {
        if let Some(job) = self.offline.take() {
            job.cancel();
        }
    }
}

struct Status {
    job: Arc<Job>,
    path: PathBuf,
    focus: FocusHandle,
    owner: WeakEntity<Workbench>,
    restore: Option<FocusHandle>,
    id: Option<DialogId>,
    phase: SharedString,
    freeze: Option<freeze_progress::Progress>,
    log: Option<SharedString>,
    /// A later problem with the completed file's external program.
    note: Option<SharedString>,
    finished: bool,
}

impl Status {
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let log = self
            .job
            .log
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .snapshot();
        self.freeze = self
            .job
            .freeze
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let phase: SharedString = if self.job.cancel.cancelled() {
            "Cancelling…".into()
        } else if let Some(batch) = &self.freeze {
            batch.summary().into()
        } else if self.job.rendering.load(Ordering::Acquire) {
            let micros = self.job.micros.load(Ordering::Relaxed);
            format!(
                "Rendering… {:.1} seconds processed",
                micros as f64 / 1_000_000.
            )
            .into()
        } else {
            "Generating disk CSD…".into()
        };
        if let Some(log) = log {
            self.log = Some(log);
            cx.notify();
        }
        if phase != self.phase {
            self.phase = phase;
            cx.notify();
        }
    }

    fn finish(&mut self, result: Result<PathBuf, String>, cx: &mut Context<Self>) {
        #[cfg(test)]
        if let Err(error) = &result {
            cx.default_global::<Workers>().failed = Some(error.clone());
        }
        self.refresh(cx);
        self.finished = true;
        if let Some(batch) = self.freeze.as_mut() {
            batch.finish(result.is_ok(), self.job.cancel.cancelled());
        }
        self.phase = match result {
            Ok(path) => {
                self.path = path;
                "Complete".into()
            }
            Err(_) if self.job.cancel.cancelled() => "Cancelled".into(),
            Err(message) => format!("Failed. {message}").into(),
        };
        cx.notify();
    }

    fn report(&mut self, message: String, cx: &mut Context<Self>) {
        self.note = Some(message.into());
        cx.notify();
    }

    /// Start the user's program and report a failure while the dialog is open.
    fn open_with(&mut self, command: &OpenCommand, path: &Path, cx: &mut Context<Self>) {
        let worker = match open::launch(command, path) {
            Ok(worker) => worker,
            Err(error) => return self.report(error, cx),
        };
        cx.spawn(async move |status, cx| {
            // Dismissing the dialog takes its id and ends the observation.
            while !worker.is_finished() {
                if !matches!(
                    status.read_with(cx, |status, _| status.id.is_some()),
                    Ok(true)
                ) {
                    return;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(75))
                    .await;
            }
            if let Ok(Some(message)) = worker.join() {
                let _ = status.update(cx, |status, cx| {
                    if status.id.is_some() {
                        status.report(message, cx);
                    }
                });
            }
        })
        .detach();
    }

    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.finished {
            self.job.cancel();
            self.refresh(cx);
            return;
        }
        let _ = self.owner.update(cx, |owner, cx| {
            if owner
                .offline
                .as_ref()
                .is_some_and(|job| Arc::ptr_eq(job, &self.job))
            {
                owner.offline = None;
                cx.notify();
            }
        });
        if let Some(id) = self.id.take() {
            window.close_dialog_by_id(id, cx);
        }
        if let Some(focus) = &self.restore {
            focus.focus(window, cx);
        }
    }
}

impl Render for Status {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .debug_selector(|| "offline-status".into())
            .track_focus(&self.focus)
            .flex()
            .flex_col()
            .gap(unit(10.))
            .child(crate::style::observed(
                "export-progress",
                self.phase.clone(),
            ))
            .when_some(self.freeze.clone(), |el, batch| el.child(batch.rows()))
            .when_some(self.note.clone(), |el, note| {
                el.child(div().debug_selector(|| "offline-note".into()).child(note))
            })
            .child(
                div()
                    .truncate()
                    .text_color(rgb(palette::MUTED))
                    .child(self.path.to_string_lossy().into_owned()),
            )
            .when_some(self.log.clone(), |el, log| {
                el.child(
                    div()
                        .id("offline-output")
                        .max_h(unit(160.))
                        .overflow_y_scroll()
                        .bg(rgb(palette::CANVAS))
                        .p(unit(8.))
                        .blue_text(TextRole::Body)
                        .font_family(cx.theme().mono_font_family.clone())
                        .child(crate::style::observed("export-log", log)),
                )
            })
            .child(
                div().flex().justify_end().child(
                    Button::new("offline-dismiss")
                        .debug_selector(|| "offline-dismiss".into())
                        .blue_label(if self.finished { "Close" } else { "Cancel" })
                        .disabled(!self.finished && self.job.cancel.cancelled())
                        .on_click(cx.listener(|status, _, window, cx| status.dismiss(window, cx))),
                ),
            )
    }
}

#[cfg(test)]
mod tests;
