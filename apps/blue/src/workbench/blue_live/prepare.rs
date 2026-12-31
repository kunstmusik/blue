//! Background preparation of Blue Live batches. One batch is generated at a
//! time, on a worker that keeps one script session for the powered input run.
//! A newer request of the same kind replaces the one before it, and a result
//! is published only while everything it was requested for still holds.
use super::{BlueLive, Repeat, document};
use crate::engine::input::Port;
use blue_data::project::{BlueLiveBatch, BlueLiveEdit, BlueLiveTrigger, ProjectDocument};
use gpui_kit::*;
use std::{
    collections::VecDeque,
    rc::{Rc, Weak},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub(super) const AUDITION_WAIT: &str = "Wait for Project Audio to return from audition.";
const EDITED: &str = "The project changed before the trigger could complete.";
const SKIPPED: &str = "Live Repeat was not ready and skipped a beat.";

#[derive(Clone)]
pub(super) enum Purpose {
    /// A manual trigger, submitted as soon as it is ready.
    Trigger,
    /// The first batch of a repeat. Success saves the preference and arms it.
    Arm(super::Scope, std::time::Duration),
    /// The batch for the next beat of this repeat.
    Beat(u64),
}

impl Purpose {
    fn repeats(&self) -> bool {
        !matches!(self, Self::Trigger)
    }
}

pub(super) struct Job {
    purpose: Purpose,
    pub(super) trigger: BlueLiveTrigger,
    pub(super) document: Arc<ProjectDocument>,
    revision: u32,
    port: Port,
    pub(super) revocations: [u32; 4],
}

pub(super) struct Running {
    pub(super) job: Job,
    cancelled: Arc<AtomicBool>,
    /// Its result is no longer wanted. The script runs on, within its time
    /// limit, so that the session keeps its state.
    pub(super) replaced: bool,
    _task: Task<()>,
}

/// At most one running job and one waiting job of each kind.
#[derive(Default)]
pub(super) struct Preparer {
    // Only the deferred Pattern callback holds the strong token. Returning
    // early or losing the window therefore ends preparation automatically.
    deferred_trigger: Weak<()>,
    pub(super) running: Option<Running>,
    waiting: VecDeque<(Job, blue_host::Options)>,
    /// The thread and script session of one input run.
    pub(super) worker: Option<(Port, blue_host::BlueLiveWorker)>,
    /// The committed document, copied once per revision.
    snapshot: Option<Arc<ProjectDocument>>,
    #[cfg(test)]
    pub(super) started: usize,
    #[cfg(test)]
    pub(super) snapshots: usize,
}

impl Preparer {
    pub(super) fn defer_trigger(&mut self) -> Rc<()> {
        let token = Rc::new(());
        self.deferred_trigger = Rc::downgrade(&token);
        token
    }

    pub(super) fn wants_trigger(&self, token: &Rc<()>) -> bool {
        self.deferred_trigger.ptr_eq(&Rc::downgrade(token))
    }

    pub(super) fn cancel_deferred_trigger(&mut self) {
        self.deferred_trigger = Weak::new();
    }

    /// Drop results that newer work or an edit has overtaken.
    fn supersede(&mut self, stale: impl Fn(&Job) -> bool) {
        self.waiting.retain(|(job, _)| !stale(job));
        if let Some(running) = &mut self.running
            && stale(&running.job)
        {
            running.replaced = true;
        }
    }

    /// Also stop the running script, for stop, panic, power off and close.
    fn discard(&mut self, stale: impl Fn(&Job) -> bool) {
        self.waiting.retain(|(job, _)| !stale(job));
        if let Some(running) = &self.running
            && stale(&running.job)
        {
            running.cancelled.store(true, Ordering::Release);
        }
    }

    fn jobs(&self) -> impl Iterator<Item = &Job> {
        let running = self
            .running
            .as_ref()
            .filter(|running| !running.replaced && !running.cancelled.load(Ordering::Acquire));
        running
            .map(|running| &running.job)
            .into_iter()
            .chain(self.waiting.iter().map(|(job, _)| job))
    }

    fn snapshot(&mut self, document: &ProjectDocument) -> Arc<ProjectDocument> {
        match &self.snapshot {
            Some(snapshot)
                if snapshot.document_id() == document.document_id()
                    && snapshot.revision() == document.revision() =>
            {
                snapshot.clone()
            }
            _ => {
                #[cfg(test)]
                {
                    self.snapshots += 1;
                }
                self.snapshot.insert(Arc::new(document.clone())).clone()
            }
        }
    }

    /// Carry manual triggers over an edit that changes no cell.
    fn carry(&mut self, lease: &Port, from: u32, to: Arc<ProjectDocument>) {
        let carry = |job: &mut Job| {
            if !job.purpose.repeats() && job.revision == from && job.port.same_run(lease) {
                job.revision = to.revision();
                job.document = to.clone();
            }
        };
        if let Some(running) = &mut self.running
            && !running.cancelled.load(Ordering::Acquire)
        {
            carry(&mut running.job);
        }
        for (job, _) in &mut self.waiting {
            carry(job);
        }
    }

    /// Whether a result of this kind is still expected.
    fn expects(&self, stale: impl Fn(&Purpose) -> bool) -> bool {
        (self.deferred_trigger.strong_count() > 0 && stale(&Purpose::Trigger))
            || self.jobs().any(|job| stale(&job.purpose))
    }

    /// A running job without a worker, for lifecycle tests.
    #[cfg(test)]
    pub(super) fn with_running(purpose: Purpose) -> (Self, Arc<AtomicBool>) {
        let cancelled = Arc::new(AtomicBool::new(false));
        let running = Running {
            job: Job {
                purpose,
                trigger: BlueLiveTrigger::Enabled,
                document: Arc::default(),
                revision: 0,
                port: Port::default(),
                revocations: [0; 4],
            },
            cancelled: cancelled.clone(),
            replaced: false,
            _task: Task::ready(()),
        };
        let mut preparer = Self::default();
        preparer.running = Some(running);
        (preparer, cancelled)
    }

    #[cfg(test)]
    pub(super) fn pending(&self) -> usize {
        usize::from(self.running.is_some()) + self.waiting.len()
    }
}

impl Drop for Preparer {
    // Closing or replacing the project stops its scripts.
    fn drop(&mut self) {
        self.discard(|_| true);
    }
}

impl BlueLive {
    /// Stop, panic and power off discard everything, including the repeat.
    pub(in crate::workbench) fn discard_all(&mut self, cx: &mut Context<Self>) {
        self.preparer.cancel_deferred_trigger();
        self.preparer.discard(|_| true);
        self.cancel(cx);
    }

    /// Stop Repeat and discard running/queued preparation jobs that used a
    /// revoked script or Clojure library permission.
    pub(in crate::workbench) fn end_revoked(&mut self, now: [u32; 4], cx: &mut Context<Self>) {
        if now == self.revocations {
            return;
        }
        self.revocations = now;
        let uses_revoked = |job: &Job| {
            let needs = job.document.blue_live_script_needs(&job.trigger);
            crate::script_permission::revoked(&needs, job.revocations, now)
        };
        let mut affected = self.preparer.jobs().any(uses_revoked);
        self.preparer.discard(uses_revoked);
        // An unrelated running batch can share a worker with an earlier
        // script. Let that batch finish, but never reuse its interpreter
        // after a permission is revoked, even if granted again immediately.
        self.preparer.worker = None;
        let repeat_revoked = self.repeat.as_ref().is_some_and(|repeat| {
            let Some(doc) = document(&self.project, cx) else {
                return true;
            };
            let needs = doc.blue_live_script_needs(&BlueLiveTrigger::Enabled);
            crate::script_permission::revoked(&needs, repeat.revocations, now)
        });
        if repeat_revoked {
            affected = true;
            self.cancel(cx);
        }
        if affected {
            self.report(crate::script_permission::REVOKED, cx);
        }
    }

    pub(super) fn discard_repeat_jobs(&mut self) {
        self.preparer.supersede(|job| job.purpose.repeats());
    }

    /// Drop what an edit or a change of engine run has overtaken. An edit
    /// that loses a manual trigger is worth mentioning, also when it stopped
    /// the engine. Stop, panic and power off cancelled their jobs already.
    pub(super) fn discard_stale(&mut self, cx: &mut Context<Self>) {
        let current =
            document(&self.project, cx).map(|doc| (doc.document_id().to_owned(), doc.revision()));
        let run = self.player.read(cx).input_run();
        let lease = document(&self.project, cx)
            .and_then(|doc| self.player.read(cx).input_port(doc))
            .filter(Port::ready);
        let edited = |job: &Job| {
            current.as_ref().is_none_or(|(id, revision)| {
                job.document.document_id() != id || job.revision != *revision
            })
        };
        let lost = self
            .preparer
            .jobs()
            .any(|job| !job.purpose.repeats() && edited(job));
        self.preparer.supersede(edited);
        self.preparer.discard(|job| {
            run.as_ref().is_none_or(|run| !run.same_port(&job.port))
                || !edited(job)
                    && lease
                        .as_ref()
                        .is_some_and(|lease| !lease.same_run(&job.port))
        });
        // Power off and a new run end the script session.
        if self
            .preparer
            .worker
            .as_ref()
            .is_some_and(|(port, _)| run.as_ref().is_none_or(|run| !run.same_port(port)))
        {
            self.preparer.worker = None;
        }
        if lost {
            self.report(EDITED, cx);
        }
    }

    /// Change the saved Repeat preference. It changes no cell and keeps the
    /// lease, so manual triggers still pending follow onto the new revision.
    pub(super) fn apply_repeat_preference(
        &mut self,
        scope: &super::Scope,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let lease = self.input(cx).ok().map(|(_, port)| port);
        if !self.apply(
            scope,
            BlueLiveEdit::SetRepeatEnabled { enabled },
            window,
            cx,
        ) {
            return false;
        }
        if let Some(lease) = lease
            && let Some(doc) = document(&self.project, cx)
        {
            let snapshot = self.preparer.snapshot(doc);
            self.preparer.carry(&lease, scope.revision, snapshot);
        }
        true
    }

    pub(super) fn arming(&self) -> bool {
        self.preparer
            .expects(|purpose| matches!(purpose, Purpose::Arm(..)))
    }

    pub(in crate::workbench) fn preparing(&self) -> bool {
        self.preparer.expects(|_| true)
    }

    pub(super) fn input<'a>(&'a self, cx: &'a App) -> Result<(&'a ProjectDocument, Port), String> {
        let doc = document(&self.project, cx).ok_or_else(|| "No editable project.".to_owned())?;
        let player = self.player.read(cx);
        if player.audition_handoff_active() {
            return Err(AUDITION_WAIT.into());
        }
        let port = player
            .input_port(doc)
            .filter(Port::ready)
            .ok_or_else(|| "Turn on Project Audio to trigger Live cells.".to_owned())?;
        Ok((doc, port))
    }

    /// Queue a batch for the committed document and the current engine run.
    pub(super) fn request(
        &mut self,
        purpose: Purpose,
        trigger: BlueLiveTrigger,
        cx: &mut Context<Self>,
    ) {
        let port = match self.input(cx) {
            Ok((_, port)) => port,
            Err(error) => return self.report(error, cx),
        };
        // Borrowed apart from `self`, so the preparer can copy it.
        let project = self.project.read(cx);
        let Some(current) = project.history().map(|history| history.document()) else {
            return;
        };
        let job = Job {
            trigger,
            revision: current.revision(),
            document: self.preparer.snapshot(current),
            port,
            purpose,
            revocations: project.revocations(),
        };
        let options = project.host_options().unwrap_or_default();
        let repeats = job.purpose.repeats();
        self.preparer
            .supersede(|other| other.purpose.repeats() == repeats);
        self.preparer.waiting.push_back((job, options));
        self.start_next(cx);
    }

    /// Hand a job to the worker of its input run, starting one if needed.
    fn submit(
        &mut self,
        job: &Job,
        options: blue_host::Options,
    ) -> Result<std::sync::mpsc::Receiver<Result<BlueLiveBatch, String>>, String> {
        let worker = match self.preparer.worker.take() {
            Some((port, worker)) if port.same_port(&job.port) => worker,
            _ => blue_host::BlueLiveWorker::start()?,
        };
        // A worker that cannot take a batch is replaced by the next request.
        let response = worker.submit(job.document.clone(), job.trigger.clone(), options)?;
        self.preparer.worker = Some((job.port.clone(), worker));
        Ok(response)
    }

    fn start_next(&mut self, cx: &mut Context<Self>) {
        if self.preparer.running.is_some() {
            return;
        }
        let Some((job, mut options)) = self.preparer.waiting.pop_front() else {
            return;
        };
        #[cfg(test)]
        {
            self.preparer.started += 1;
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        options.cancelled = cancelled.clone();
        let response = match self.submit(&job, options) {
            Ok(response) => response,
            Err(error) => return self.report(crate::script_permission::app_wording(error), cx),
        };
        let work = cx.background_executor().spawn(async move {
            response
                .recv()
                .unwrap_or_else(|_| Err("The Blue Live worker stopped.".into()))
        });
        let task = cx.spawn(async move |weak, cx| {
            let result = work.await;
            let Ok(host) = weak.read_with(cx, |this, _| this.host) else {
                return;
            };
            let published = cx.update_window(host, |_, window, cx| {
                weak.update(cx, |this, cx| this.finished(Some(result), window, cx))
            });
            if published.is_err() {
                // The window that showed Blue Live is gone.
                let _ = weak.update(cx, |this, cx| {
                    this.preparer.running = None;
                    this.cancel(cx);
                    this.start_next(cx);
                });
            }
        });
        self.preparer.running = Some(Running {
            job,
            cancelled,
            replaced: false,
            _task: task,
        });
    }

    fn finished(
        &mut self,
        result: Option<Result<BlueLiveBatch, String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Running {
            job,
            cancelled,
            replaced,
            ..
        }) = self.preparer.running.take()
        else {
            return;
        };
        if !replaced
            && !cancelled.load(Ordering::Acquire)
            && let Some(mut result) = result
        {
            let now = self.project.read(cx).revocations();
            let needs = job.document.blue_live_script_needs(&job.trigger);
            if crate::script_permission::revoked(&needs, job.revocations, now) {
                self.preparer.worker = None;
                if job.purpose.repeats() {
                    self.cancel(cx);
                }
                self.report(crate::script_permission::REVOKED, cx);
            } else if self.input(cx).is_ok_and(|(doc, port)| {
                doc.document_id() == job.document.document_id()
                    && doc.revision() == job.revision
                    && port.same_run(&job.port)
            }) {
                // A batch carried over the Repeat preference keeps its notes.
                if let Ok(batch) = &mut result {
                    batch.revision = job.revision;
                }
                self.publish(job, result, window, cx);
            }
        }
        self.start_next(cx);
    }

    fn publish(
        &mut self,
        job: Job,
        result: Result<BlueLiveBatch, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (job.purpose, result) {
            (Purpose::Trigger, Ok(batch)) => match job.port.trigger(batch) {
                Ok(()) => {
                    self.notice = None;
                    cx.notify();
                }
                Err(error) => self.report(error, cx),
            },
            (Purpose::Arm(scope, interval), Ok(batch)) => {
                if self.current(&scope, window, cx) {
                    self.arm(job.port, batch, interval, job.revocations, window, cx);
                }
            }
            (Purpose::Beat(id), Ok(batch)) => {
                if let Some(repeat) = self.repeat.as_mut().filter(|repeat| repeat.id == id) {
                    repeat.ready = Some(batch);
                }
            }
            (Purpose::Beat(_), Err(error)) => {
                self.cancel(cx);
                self.report(crate::script_permission::app_wording(error), cx);
            }
            (_, Err(error)) => self.report(crate::script_permission::app_wording(error), cx),
        }
    }

    /// Save the preference only after the first batch proved possible.
    fn arm(
        &mut self,
        port: Port,
        mut batch: BlueLiveBatch,
        interval: std::time::Duration,
        revocations: [u32; 4],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(scope), Some(enabled)) = (
            self.scope(window, cx),
            self.projection
                .as_ref()
                .map(|view| view.data.repeat_enabled),
        ) else {
            return;
        };
        // Checked before the edit, which moves the run onto a new lease.
        let changed = "Project Audio changed. Arm Repeat again when it is ready.";
        if !self
            .input(cx)
            .is_ok_and(|(_, current)| current.same_run(&port))
        {
            return self.report(changed, cx);
        }
        if !enabled && !self.apply_repeat_preference(&scope, true, window, cx) {
            return;
        }
        // The preference keeps the lease, so anything else here is a change.
        let (Some(scope), Ok((_, current))) = (self.scope(window, cx), self.input(cx)) else {
            return self.report(changed, cx);
        };
        if !current.same_run(&port) {
            return self.report(changed, cx);
        }
        // Saving the preference changes no cell, so the batch still holds.
        batch.revision = scope.revision;
        self.focus.focus(window, cx);
        self.port = Some(port.clone());
        self.repeats += 1;
        let id = self.repeats;
        let task = cx.spawn_in(window, async move |weak, cx| {
            // The executor's clock, so beats follow its timers.
            let clock = cx.background_executor().clone();
            let mut deadline = clock.now() + interval;
            loop {
                clock
                    .timer(deadline.saturating_duration_since(clock.now()))
                    .await;
                let now = clock.now();
                if now >= deadline + interval {
                    deadline = now + interval;
                    continue;
                }
                deadline += interval;
                let again = cx
                    .update(|window, cx| {
                        weak.update(cx, |this, cx| this.repeat_tick(id, &port, window, cx))
                            .unwrap_or(false)
                    })
                    .unwrap_or(false);
                if !again {
                    break;
                }
            }
        });
        self.repeat = Some(Repeat {
            id,
            scope,
            revocations,
            ready: Some(batch),
            _task: task,
        });
        self.notice = None;
        cx.notify();
    }

    /// Submit the batch that is ready for this beat and prepare the next one.
    pub(super) fn repeat_tick(
        &mut self,
        id: u64,
        port: &Port,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(scope) = self
            .repeat
            .as_ref()
            .filter(|repeat| repeat.id == id)
            .map(|repeat| repeat.scope.clone())
        else {
            return false;
        };
        if !window.is_window_active()
            || !self.current(&scope, window, cx)
            || !self
                .input(cx)
                .is_ok_and(|(_, current)| current.same_run(port))
        {
            self.cancel(cx);
            return false;
        }
        match self.repeat.as_mut().and_then(|repeat| repeat.ready.take()) {
            Some(batch) => {
                if let Err(error) = port.trigger(batch) {
                    self.cancel(cx);
                    self.report(error, cx);
                    return false;
                }
                if self.notice.as_deref() == Some(SKIPPED) {
                    self.notice = None;
                    cx.notify();
                }
            }
            None => {
                // What is still being prepared plays on a later beat.
                self.report(SKIPPED, cx);
                if self.preparer.expects(Purpose::repeats) {
                    return true;
                }
            }
        }
        self.request(Purpose::Beat(id), BlueLiveTrigger::Enabled, cx);
        true
    }
}
