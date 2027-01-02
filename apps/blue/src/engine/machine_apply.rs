//! Apply to Audio: one Machine's committed code sent to the running pass.
//!
//! The editor asks, the plan is compiled off the UI thread, and only the
//! playback worker talks to the engine. A reply belongs to the run, document
//! and request that asked for it. Nothing here stops a performance.
use super::Player;
use blue_data::project::{
    EnginePlan, MachineApplyReport, MachineAudioSource, MachineReplacement, ProjectDocument,
};
use blue_host::engine::EngineSession;
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// How long the engine has to report on a replacement.
const REPLY_LIMIT: Duration = Duration::from_secs(10);
const DELAYED: &str = "The engine has not answered yet, so the instrument is not confirmed. Apply is available again when it answers or the pass ends.";
/// Appended to the reason when correcting the code can help.
const CORRECT: &str = "Correct the instrument and apply again.";
/// Appended to the reason when only a new pass can.
const PLAY_AGAIN: &str = "Stop and play again to hear the instrument.";

/// What the Machine editor shows for the running pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum MachineApplyStatus {
    /// No running pass sounds this Machine and can take new code.
    Unavailable,
    /// The pass has the committed code.
    Current,
    /// The editor returned to the confirmed code while a request is in flight.
    CurrentBusy,
    Pending,
    /// Another version is compiling or awaiting its receipt.
    PendingBusy,
    Applying,
    /// Sent, and not yet answered in the usual time.
    Delayed(String),
    Applied,
    Failed(String),
    NeedsPlay(String),
}

/// What a message is about, so that it goes away when that changes.
enum Mark {
    Plan(Arc<EnginePlan>),
    Revision(u32, Arc<MachineAudioSource>),
}

impl Mark {
    fn holds(&self, document: &ProjectDocument, source: &MachineAudioSource) -> bool {
        match self {
            Self::Plan(plan) => source.matches(plan),
            Self::Revision(revision, submitted) => {
                *revision == document.revision() && submitted.as_ref() == source
            }
        }
    }
}

enum Phase {
    Compiling(Arc<MachineAudioSource>),
    Sending(Arc<EnginePlan>),
    Delayed(Arc<EnginePlan>),
    Applied,
    Failed(String, Mark),
    NeedsPlay(String, Mark),
}

/// The editor's requests in one pass. Dropped with the pass.
#[derive(Default)]
pub(super) struct Applies(HashMap<String, (u64, Phase)>);

/// What the worker knows about a replacement it was given.
enum Report {
    /// No answer yet, though one can still come.
    Delayed,
    Done(Result<(), String>),
    /// The next loop pass could not start with the replacement, so the pass
    /// repeats the code of this plan.
    Reverted(Arc<EnginePlan>, String),
}

/// What passes between the UI and the worker.
#[derive(Default)]
pub(super) struct Mail {
    /// The worker's session can take replacements.
    pub(super) serves: bool,
    jobs: VecDeque<Box<MachineReplacement>>,
    reports: Vec<(Box<MachineReplacement>, Report)>,
}

/// One request while its plan compiles.
pub(crate) struct MachineTicket {
    run: Arc<AtomicBool>,
    document: String,
    target: String,
    revision: u32,
    request: u64,
}

impl MachineTicket {
    /// Set when the run that asked is stopped.
    pub(crate) fn cancelled(&self) -> Arc<AtomicBool> {
        self.run.clone()
    }

    pub(crate) fn request(&self) -> u64 {
        self.request
    }
}

impl Player {
    pub(crate) fn machine_apply_run(&self) -> Option<Arc<AtomicBool>> {
        self.server
            .as_ref()
            .filter(|run| run.accepts_publication())
            .map(super::server::Run::token)
    }

    pub(crate) fn machine_apply_status(
        &self,
        document: &ProjectDocument,
        target: &str,
    ) -> MachineApplyStatus {
        let Some(source) = document.machine_audio_source(target, &[]) else {
            return MachineApplyStatus::Unavailable;
        };
        self.machine_source_status(document, target, &source)
    }

    pub(crate) fn machine_source_status(
        &self,
        document: &ProjectDocument,
        target: &str,
        source: &MachineAudioSource,
    ) -> MachineApplyStatus {
        use MachineApplyStatus as Status;
        let Some(live) = self.live.as_ref().filter(|live| {
            !live.live_input
                && self
                    .server
                    .as_ref()
                    .is_some_and(super::server::Run::accepts_publication)
                && live.plan.document == document.document_id()
                && live.plan.has_machine(target)
                && live.queue().serves_machines()
        }) else {
            return Status::Unavailable;
        };
        let phase = live.applies.0.get(target).map(|(_, phase)| phase);
        if source.matches(&live.plan) {
            return match phase {
                Some(Phase::Compiling(_) | Phase::Sending(_) | Phase::Delayed(_)) => {
                    Status::CurrentBusy
                }
                Some(Phase::Applied) => Status::Applied,
                _ => Status::Current,
            };
        }
        match phase {
            Some(Phase::Compiling(submitted)) if submitted.as_ref() != source => {
                return Status::PendingBusy;
            }
            Some(Phase::Sending(plan) | Phase::Delayed(plan)) if !source.matches(plan) => {
                return Status::PendingBusy;
            }
            Some(Phase::Compiling(_) | Phase::Sending(_)) => return Status::Applying,
            Some(Phase::Delayed(_)) => return Status::Delayed(DELAYED.into()),
            Some(Phase::Failed(reason, mark)) if mark.holds(document, source) => {
                return Status::Failed(reason.clone());
            }
            Some(Phase::NeedsPlay(reason, mark)) if mark.holds(document, source) => {
                return Status::NeedsPlay(reason.clone());
            }
            _ => {}
        }
        Status::Pending
    }

    /// Ask for `target`'s committed code to be sent. `None` when no pass can
    /// take it or a request for it is already on its way.
    pub(crate) fn begin_machine_apply(
        &mut self,
        document: &ProjectDocument,
        target: &str,
    ) -> Option<MachineTicket> {
        if !matches!(
            self.machine_apply_status(document, target),
            MachineApplyStatus::Pending | MachineApplyStatus::Failed(_)
        ) {
            return None;
        }
        let run = self.machine_apply_run()?;
        let source = Arc::new(document.machine_audio_source(target, &[])?);
        let request = super::next_run();
        self.live
            .as_mut()?
            .applies
            .0
            .insert(target.to_owned(), (request, Phase::Compiling(source)));
        Some(MachineTicket {
            run,
            document: document.document_id().to_owned(),
            target: target.to_owned(),
            revision: document.revision(),
            request,
        })
    }

    pub(crate) fn register_machine_apply_cancel(
        &mut self,
        request: u64,
        cancel: Arc<AtomicBool>,
        runs: [bool; 4],
    ) {
        self.machine_apply_cancels.push((request, cancel, runs));
    }

    /// Take the plan compiled for `ticket` and hand the replacement to the
    /// worker. A reply for another run, document, request or Machine
    /// revision is dropped.
    pub(crate) fn finish_machine_apply(
        &mut self,
        ticket: MachineTicket,
        document: Option<&ProjectDocument>,
        candidate: Result<Arc<EnginePlan>, String>,
    ) {
        self.machine_apply_cancels
            .retain(|(request, _, _)| *request != ticket.request);
        let same_run = self
            .machine_apply_run()
            .is_some_and(|run| Arc::ptr_eq(&run, &ticket.run));
        let Some(live) = self.live.as_mut().filter(|_| same_run) else {
            return;
        };
        let target = ticket.target.as_str();
        let Some((request, Phase::Compiling(source))) = live.applies.0.get(target) else {
            return;
        };
        if *request != ticket.request {
            return;
        }
        let Some(document) = document.filter(|d| d.document_id() == ticket.document) else {
            live.applies.0.remove(target);
            return;
        };
        // Compilation also depends on project global code, UDOs and routing.
        // Discard stale work before sending. Once sent, the engine's receipt
        // determines the sounding version even across further edits.
        if document.machine_audio_source(target, &[]).as_ref() != Some(source.as_ref())
            || ticket.revision != document.revision()
        {
            live.applies.0.remove(target);
            return;
        }
        let phase = match candidate {
            Err(reason) => Phase::Failed(
                format!("{reason} {CORRECT}"),
                Mark::Revision(ticket.revision, source.clone()),
            ),
            // A muted or out-of-range placement has no candidate voice.
            // Let machine_replacement explain that refusal below.
            Ok(plan) if plan.has_machine(target) && !source.matches(&plan) => {
                live.applies.0.remove(target);
                return;
            }
            Ok(plan) => match live.plan.machine_replacement(&plan, target, ticket.request) {
                Err(reason) => Phase::NeedsPlay(
                    format!("{reason} {PLAY_AGAIN}"),
                    Mark::Revision(ticket.revision, source.clone()),
                ),
                // An unused private opcode may differ without changing any
                // emitted voice. No receipt can confirm that source.
                Ok(None) if !source.matches(&live.plan) => Phase::NeedsPlay(
                    format!("The edit changes no running instrument. {PLAY_AGAIN}"),
                    Mark::Revision(ticket.revision, source.clone()),
                ),
                Ok(None) => Phase::Applied,
                Ok(Some(replacement)) => {
                    if let Err(reason) = live.queue().post_machine(replacement) {
                        return self.fail_live(reason);
                    }
                    Phase::Sending(plan)
                }
            },
        };
        live.applies
            .0
            .insert(ticket.target, (ticket.request, phase));
    }

    /// Adopt what the worker reported.
    pub(super) fn take_machine_reports(&mut self) {
        let Some(live) = self.live.as_mut() else {
            return;
        };
        let reports = match live.queue().take_machine_reports() {
            Ok(reports) => reports,
            Err(reason) => return self.fail_live(reason),
        };
        for (replacement, report) in reports {
            let target = replacement.target();
            if let Report::Reverted(good, reason) = &report {
                live.plan = Arc::new(live.plan.with_code_of(good));
                if let Some((request, phase)) = live.applies.0.get_mut(target)
                    && *request == replacement.request()
                {
                    let refused = Arc::new(good.with_machine(&replacement));
                    *phase = Phase::Failed(format!("{reason} {CORRECT}"), Mark::Plan(refused));
                }
                continue;
            }
            if matches!(report, Report::Done(Ok(()))) {
                live.plan = Arc::new(live.plan.with_machine(&replacement));
                live.offered.retain(|(offered, _)| offered != target);
            }
            let Some((request, phase)) = live.applies.0.get_mut(target) else {
                continue;
            };
            if *request != replacement.request() {
                continue;
            }
            let (Phase::Sending(candidate) | Phase::Delayed(candidate)) = phase else {
                continue;
            };
            let candidate = candidate.clone();
            *phase = match report {
                Report::Reverted(..) => continue,
                Report::Delayed => Phase::Delayed(candidate),
                Report::Done(Ok(())) => Phase::Applied,
                Report::Done(Err(reason)) => {
                    Phase::Failed(format!("{reason} {CORRECT}"), Mark::Plan(candidate))
                }
            };
        }
    }
}

impl super::live::Queue {
    pub(super) fn serve_machines(&self) -> Result<(), String> {
        self.machine_mail(|mail| mail.serves = true)
    }

    fn serves_machines(&self) -> bool {
        self.machine_mail(|mail| mail.serves).unwrap_or(false)
    }

    fn post_machine(&self, job: MachineReplacement) -> Result<(), String> {
        self.machine_mail(|mail| mail.jobs.push_back(Box::new(job)))
    }

    fn next_machine(&self) -> Option<Box<MachineReplacement>> {
        // No command can leave an unavailable queue. The worker checks
        // the terminal state after each delivery step.
        self.machine_mail(|mail| mail.jobs.pop_front())
            .ok()
            .flatten()
    }

    fn report_machine(&self, job: Box<MachineReplacement>, report: Report) {
        if self
            .machine_mail(|mail| mail.reports.push((job, report)))
            .is_err()
        {
            self.fail();
        }
    }

    fn take_machine_reports(&self) -> Result<Vec<(Box<MachineReplacement>, Report)>, String> {
        self.machine_mail(|mail| std::mem::take(&mut mail.reports))
    }
}

#[cfg(test)]
impl Player {
    /// A pass that can take replacements, with no engine behind it.
    pub(crate) fn enable_apply_test(&mut self, document: &ProjectDocument) {
        self.enable_preview_test(document);
        self.install_test_ordinary_run(false);
        self.live
            .as_ref()
            .unwrap()
            .queue()
            .serve_machines()
            .unwrap();
    }

    /// Answer the oldest request as the engine would, with `report` following
    /// the request number. Returns the instruments that were sent.
    pub(crate) fn reply_test_machine(&mut self, report: &str) -> Option<String> {
        let live = self.live.as_ref()?;
        let (queue, mut base) = (live.queue(), live.plan.clone());
        let job = queue.next_machine()?;
        let (commit, request) = (job.commit.clone(), job.request());
        let mut sender = Sender::awaiting(job);
        let output = format!("BLUE APPLY {request} {report}\n");
        sender.observe(output.as_bytes(), &mut base, &queue);
        self.take_machine_reports();
        Some(commit)
    }
}

#[cfg(test)]
impl Sender {
    /// A sender whose replacement the engine has not yet reported on.
    fn awaiting(job: Box<MachineReplacement>) -> Self {
        Self {
            sent: Some(Sent {
                job,
                errors: Vec::new(),
                since: Instant::now(),
                delayed: false,
                deleted: 0,
            }),
            ..Default::default()
        }
    }
}

struct Sent {
    job: Box<MachineReplacement>,
    errors: Vec<String>,
    since: Instant,
    /// The UI was told that the answer is late.
    delayed: bool,
    /// Instruments whose start Csound has given up since this was sent. Each
    /// is one error that it counts.
    deleted: usize,
}

/// The worker's side, which outlives loop passes. A job not yet sent waits
/// for the next one.
#[derive(Default)]
pub(super) struct Sender {
    sent: Option<Sent>,
    /// Replacements no pass has started with.
    unproven: Vec<MachineReplacement>,
    /// An instrument has been replaced in this run.
    replaced: bool,
    /// Output up to the next line end.
    partial: String,
}

impl Sender {
    /// Whether errors Csound counted can be from replaced or tried code. Once
    /// an instrument is replaced they must never end the performance, and an
    /// error can show only in the pass's final report, so no line of output
    /// decides this.
    pub(super) fn explains_errors(&self) -> bool {
        self.replaced || self.sent.is_some()
    }

    /// A pass started with everything replaced so far.
    pub(super) fn started(&mut self) {
        self.unproven.clear();
    }

    /// Whether a pass that does not start can be blamed on a replacement.
    pub(super) fn has_unproven(&self) -> bool {
        !self.unproven.is_empty()
    }

    /// The pass goes back to `good`, which started before.
    pub(super) fn revert(
        &mut self,
        queue: &super::live::Queue,
        good: &Arc<EnginePlan>,
        reason: &str,
    ) {
        for job in self.unproven.drain(..) {
            let report = Report::Reverted(good.clone(), reason.to_owned());
            queue.report_machine(Box::new(job), report);
        }
    }

    pub(super) fn send(
        &mut self,
        base: &EnginePlan,
        queue: &super::live::Queue,
        session: &mut EngineSession,
    ) {
        if self.sent.is_some() {
            return;
        }
        let Some(job) = queue.next_machine() else {
            return;
        };
        if !base.takes(&job) {
            let reason = "The pass went back to its previous instrument.";
            queue.report_machine(job, Report::Done(Err(reason.to_owned())));
            return;
        }
        match session.replace_instruments((*job).clone()) {
            Ok(()) => {
                self.sent = Some(Sent {
                    job,
                    errors: Vec::new(),
                    since: Instant::now(),
                    delayed: false,
                    deleted: 0,
                })
            }
            Err(error) => queue.report_machine(job, Report::Done(Err(error.to_string()))),
        }
    }

    /// Follow engine output. Returns how many tried instruments failed to
    /// start, each of which left one Csound error behind.
    pub(super) fn observe(
        &mut self,
        output: &[u8],
        base: &mut Arc<EnginePlan>,
        queue: &super::live::Queue,
    ) -> usize {
        self.partial.push_str(&String::from_utf8_lossy(output));
        let Some(end) = self.partial.rfind('\n') else {
            return self.expire(queue);
        };
        let rest = self.partial.split_off(end + 1);
        let lines = std::mem::replace(&mut self.partial, rest);
        let mut failed = 0;
        for line in lines.split_inclusive('\n') {
            let Some(sent) = &mut self.sent else {
                continue;
            };
            sent.deleted +=
                usize::from(line.contains("INIT ERROR in instr ") && line.contains("note deleted"));
            let Some(report) = MachineApplyReport::find(line, sent.job.request()) else {
                if sent.errors.len() < 4 && line.to_ascii_lowercase().contains("error") {
                    sent.errors.push(line.trim().to_owned());
                }
                continue;
            };
            let Sent {
                job,
                errors,
                deleted,
                ..
            } = self.sent.take().expect("sent replacement");
            let reason = |fallback: &str| {
                if errors.is_empty() {
                    fallback.to_owned()
                } else {
                    errors.join("\n")
                }
            };
            let result = match report {
                MachineApplyReport::Applied => {
                    *base = Arc::new(base.with_machine(&job));
                    self.replaced = true;
                    self.unproven.push((*job).clone());
                    Ok(())
                }
                MachineApplyReport::Rejected => Err(reason("The engine rejected the instrument.")),
                MachineApplyReport::Failed(count) => {
                    // A try that never started left no error behind.
                    failed += count.min(deleted);
                    Err(reason("The instrument failed to start."))
                }
            };
            queue.report_machine(job, Report::Done(result));
        }
        failed + self.expire(queue)
    }

    /// Say that an answer is late. The request stays, so that a late answer
    /// is still adopted and nothing else is sent meanwhile: every request
    /// shares the helper's ready count.
    fn expire(&mut self, queue: &super::live::Queue) -> usize {
        if let Some(sent) = &mut self.sent
            && !sent.delayed
            && sent.since.elapsed() > REPLY_LIMIT
        {
            sent.delayed = true;
            queue.report_machine(sent.job.clone(), Report::Delayed);
        }
        0
    }

    pub(super) fn abandon(&mut self, queue: &super::live::Queue, reason: &str) {
        if let Some(sent) = self.sent.take() {
            queue.report_machine(sent.job, Report::Done(Err(reason.to_owned())));
        }
    }

    /// The next pass counts its own errors.
    pub(super) fn end_pass(&mut self, queue: &super::live::Queue, cancelled: &AtomicBool) {
        if !cancelled.load(Ordering::Acquire) {
            self.abandon(queue, "The pass ended before the instrument was replaced.");
        }
        self.partial.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use MachineApplyStatus as Status;
    use blue_data::project::{
        LiveEdit, MachineEdit, MachineTextChange, MachineTextField, ObjectPropertiesKind,
        ProjectOperation, SoundObjectEdit,
    };

    const BODY: &str = "kLevel = <level>\naTone poscil 0.3 * kLevel, 440\nouts aTone, aTone";

    struct Pass {
        player: Player,
        document: ProjectDocument,
        target: String,
    }

    impl Pass {
        fn new() -> Self {
            let mut document = ProjectDocument::default();
            let xml = crate::test_support::machine_project();
            assert!(document.load_xml(&xml, "apply.blue", "apply").ok);
            let target = document
                .object_properties_targets()
                .into_iter()
                .find(|target| target.kind == ObjectPropertiesKind::Machine)
                .unwrap()
                .id;
            let mut player = Player::default();
            player.enable_apply_test(&document);
            Self {
                player,
                document,
                target,
            }
        }

        fn status(&self) -> Status {
            self.player
                .machine_apply_status(&self.document, &self.target)
        }

        /// Commit an edit and hand it to the pass, as the Workbench does.
        fn commit(&mut self, edit: MachineEdit) {
            let edit = SoundObjectEdit::Machine { edit };
            let patch = self.document.sound_object_patch(self.target.clone(), edit);
            let change = self
                .document
                .submit(ProjectOperation::SoundObject(patch))
                .unwrap()
                .unwrap();
            self.player
                .reconcile(Some((&self.document, change.inverse.live_edit().unwrap())));
        }

        fn code(&mut self, value: &str) {
            self.commit(MachineEdit::SetTexts {
                changes: vec![MachineTextChange {
                    field: MachineTextField::InstrumentText,
                    value: value.into(),
                }],
            });
        }

        fn begin(&mut self) -> Option<(MachineTicket, Result<Arc<EnginePlan>, String>)> {
            let ticket = self
                .player
                .begin_machine_apply(&self.document, &self.target)?;
            let plan = self.document.to_realtime_engine_plan();
            Some((
                ticket,
                plan.map(Arc::new).map_err(|error| error.to_string()),
            ))
        }

        fn finish(&mut self, request: (MachineTicket, Result<Arc<EnginePlan>, String>)) {
            self.player
                .finish_machine_apply(request.0, Some(&self.document), request.1);
        }

        fn notices(&self) -> Option<String> {
            self.player.live.as_ref().unwrap().queue().take_notice()
        }
    }

    #[test]
    fn cancelled_machine_run_accepts_no_work_while_waiting_for_the_next_poll() {
        let mut pass = Pass::new();
        pass.code(&BODY.replace("440", "660"));
        let request = pass.begin().unwrap();
        request.0.run.store(true, Ordering::Release);
        pass.finish(request);
        assert_eq!(pass.status(), Status::Unavailable);
        assert!(pass.begin().is_none());
        assert!(
            pass.player
                .live
                .as_ref()
                .unwrap()
                .queue()
                .next_machine()
                .is_none()
        );
    }

    #[test]
    fn an_applied_edit_is_pending_again_once_it_is_taken_back() {
        let mut pass = Pass::new();
        assert_eq!(pass.status(), Status::Current);
        assert!(pass.begin().is_none());
        pass.code(&BODY.replace("440", "660"));
        assert_eq!(pass.status(), Status::Pending);
        // The notice for the edit offers Apply.
        let notice = pass.notices().unwrap();
        assert!(notice.contains("Apply to Audio"), "{notice}");

        let request = pass.begin().unwrap();
        assert_eq!(pass.status(), Status::Applying);
        assert!(pass.begin().is_none(), "a second press sends nothing");
        pass.finish(request);
        assert_eq!(pass.status(), Status::Applying);
        let sent = pass.player.reply_test_machine("RESULT 0").unwrap();
        assert!(sent.contains("660"), "{sent}");
        assert!(pass.player.reply_test_machine("RESULT 0").is_none());
        assert_eq!(pass.status(), Status::Applied);
        assert!(pass.begin().is_none());

        pass.code(BODY);
        assert_eq!(pass.status(), Status::Pending);
        let request = pass.begin().unwrap();
        pass.finish(request);
        let sent = pass.player.reply_test_machine("RESULT 0").unwrap();
        assert!(sent.contains("440"), "{sent}");
        assert_eq!(pass.status(), Status::Applied);
    }

    #[test]
    fn machine_apply_never_attributes_an_old_compile_error_to_new_code() {
        let mut pass = Pass::new();
        pass.code(&BODY.replace("440", "660"));
        let (ticket, _) = pass.begin().unwrap();
        pass.code(BODY);
        assert_eq!(pass.status(), Status::CurrentBusy);
        assert!(pass.begin().is_none());
        pass.code(&BODY.replace("440", "880"));
        assert_eq!(pass.status(), Status::PendingBusy);
        assert!(pass.begin().is_none());
        pass.player
            .finish_machine_apply(ticket, Some(&pass.document), Err("old error".into()));
        assert_eq!(pass.status(), Status::Pending);
        assert!(pass.player.reply_test_machine("RESULT 0").is_none());
        assert!(pass.begin().is_some());
    }

    #[test]
    fn machine_apply_checks_global_dependencies_until_sent() {
        let mut pass = Pass::new();
        pass.code(&BODY.replace("440", "660"));
        let request = pass.begin().unwrap();
        let patch = pass.document.project_code_patch(
            blue_data::project::ProjectCodeField::GlobalOrchestra,
            "giExtra = 1".into(),
        );
        let change = pass
            .document
            .submit(ProjectOperation::ProjectCode(patch))
            .unwrap()
            .unwrap();
        pass.finish(request);
        assert_eq!(pass.status(), Status::Pending);
        assert!(pass.player.reply_test_machine("RESULT 0").is_none());

        let request = pass.begin().unwrap();
        pass.finish(request);
        assert!(
            matches!(pass.status(), Status::NeedsPlay(reason) if reason.contains("Project global"))
        );
        assert!(pass.player.reply_test_machine("RESULT 0").is_none());
        pass.document.replay(&change.inverse).unwrap();
        assert_eq!(pass.status(), Status::Pending);
        let request = pass.begin().unwrap();
        pass.finish(request);
        pass.code(&BODY.replace("440", "880"));
        assert!(
            pass.player
                .reply_test_machine("RESULT 0")
                .unwrap()
                .contains("660")
        );
        assert_eq!(pass.status(), Status::Pending);
        pass.code(&BODY.replace("440", "660"));
        assert_eq!(pass.status(), Status::Applied);
    }

    #[test]
    fn machine_apply_explains_a_muted_placement_without_sending() {
        let mut pass = Pass::new();
        pass.code(&BODY.replace("440", "660"));
        let key = pass.document.keyed_score_timeline()[0].layers[0]
            .key
            .to_opaque_id();
        let patch = pass
            .document
            .layer_patch(key, blue_data::project::LayerEdit::SetMuted { muted: true });
        let change = pass
            .document
            .submit(ProjectOperation::Layer(patch))
            .unwrap()
            .unwrap();
        let request = pass.begin().unwrap();
        pass.finish(request);
        assert!(
            matches!(pass.status(), Status::NeedsPlay(reason) if reason.contains("no longer sounds"))
        );
        assert!(pass.player.reply_test_machine("RESULT 0").is_none());
        pass.document.replay(&change.inverse).unwrap();
        assert_eq!(pass.status(), Status::Pending);
    }

    #[test]
    fn machine_apply_does_not_claim_an_unused_opcode_was_sent() {
        use blue_data::project::{OpcodeDefinition, ProjectOpcodeEdit, ProjectOpcodeStyle};
        let mut pass = Pass::new();
        pass.commit(MachineEdit::Opcode {
            edit: ProjectOpcodeEdit::Insert {
                after: None,
                definitions: vec![OpcodeDefinition {
                    name: "LocalGain".into(),
                    style: ProjectOpcodeStyle::Classic,
                    inputs: "k".into(),
                    out_types: "k".into(),
                    code: "kIn xin\nxout kIn".into(),
                    comments: String::new(),
                }],
            },
        });
        assert_eq!(pass.status(), Status::Pending);
        let request = pass.begin().unwrap();
        pass.finish(request);
        assert!(
            matches!(pass.status(), Status::NeedsPlay(reason) if reason.contains("no running instrument"))
        );
        assert!(pass.player.reply_test_machine("RESULT 0").is_none());
    }

    #[test]
    fn a_reply_for_an_older_machine_or_a_stopped_pass_is_dropped() {
        let mut pass = Pass::new();
        pass.code(&BODY.replace("440", "660"));
        let request = pass.begin().unwrap();
        pass.code(&BODY.replace("440", "880"));
        pass.finish(request);
        assert_eq!(pass.status(), Status::Pending);
        assert!(pass.player.reply_test_machine("RESULT 0").is_none());

        let request = pass.begin().unwrap();
        pass.player.stop();
        assert!(request.0.cancelled().load(Ordering::Acquire));
        // The next pass must not take what the stopped one asked for.
        pass.player.enable_apply_test(&pass.document);
        pass.finish(request);
        assert!(pass.player.reply_test_machine("RESULT 0").is_none());
        assert_eq!(pass.status(), Status::Current);
    }

    #[test]
    fn a_rejected_replacement_leaves_the_pass_and_says_why() {
        let mut pass = Pass::new();
        pass.code(&BODY.replace("poscil", "nothing_like_this"));
        let sounding = pass.player.live.as_ref().unwrap().plan.clone();
        let request = pass.begin().unwrap();
        pass.finish(request);
        pass.player.reply_test_machine("REJECTED").unwrap();
        let Status::Failed(reason) = pass.status() else {
            panic!("{:?}", pass.status());
        };
        assert!(reason.ends_with(CORRECT), "{reason}");
        assert!(Arc::ptr_eq(
            &sounding,
            &pass.player.live.as_ref().unwrap().plan
        ));
        assert!(pass.player.server.is_some());

        // Corrected code is a new request.
        pass.code(&BODY.replace("440", "660"));
        assert_eq!(pass.status(), Status::Pending);
        let request = pass.begin().unwrap();
        pass.finish(request);
        pass.player.reply_test_machine("RESULT 0").unwrap();
        assert_eq!(pass.status(), Status::Applied);
    }

    #[test]
    fn a_change_that_needs_another_start_says_so() {
        let mut pass = Pass::new();
        pass.commit(MachineEdit::SetTexts {
            changes: vec![MachineTextChange {
                field: MachineTextField::GlobalOrc,
                value: "giExtra = 1".into(),
            }],
        });
        let request = pass.begin().unwrap();
        pass.finish(request);
        let Status::NeedsPlay(reason) = pass.status() else {
            panic!("{:?}", pass.status());
        };
        assert!(reason.ends_with(PLAY_AGAIN), "{reason}");
        assert!(pass.player.reply_test_machine("RESULT 0").is_none());
    }

    #[test]
    fn a_later_pass_and_its_knobs_keep_what_was_applied() {
        let mut pass = Pass::new();
        let queue = pass.player.live.as_ref().unwrap().queue();
        pass.code(&BODY.replace("440", "660"));
        let request = pass.begin().unwrap();
        pass.finish(request);
        let mut base = pass.player.live.as_ref().unwrap().plan.clone();
        let job = queue.next_machine().unwrap();
        let report = format!("BLUE APPLY {} RESULT 0\n", job.request());
        let mut sender = Sender::awaiting(job);
        // A report can arrive in pieces.
        let (head, tail) = report.split_at(9);
        assert_eq!(sender.observe(head.as_bytes(), &mut base, &queue), 0);
        assert_eq!(sender.observe(tail.as_bytes(), &mut base, &queue), 0);
        pass.player.take_machine_reports();

        let mut delivery = super::super::live::Delivery::default();
        let repeated = delivery.repeat(&base).unwrap();
        assert!(repeated.playback.csd_text.contains("660"));
        assert!(!repeated.playback.csd_text.contains("440"));

        pass.player.take_committed_values();
        pass.commit(MachineEdit::Bsb {
            edit: Box::new(blue_data::project::BsbEdit::SetValue {
                widget: "slider".into(),
                value: 0.6,
            }),
            phase: None,
        });
        let written = pass.player.take_committed_values().unwrap();
        assert_eq!(written.concat()[0].1, 0.6, "{written:?}");
        assert_eq!(pass.status(), Status::Applied);

        // Errors from here on can't end the run, even ones no line has shown.
        sender.end_pass(&queue, &AtomicBool::new(false));
        assert!(sender.explains_errors());
        assert!(!Sender::default().explains_errors());
    }

    #[test]
    fn a_late_answer_is_still_adopted_and_nothing_overlaps_it() {
        let mut pass = Pass::new();
        let queue = pass.player.live.as_ref().unwrap().queue();
        let mut base = pass.player.live.as_ref().unwrap().plan.clone();
        pass.code(&BODY.replace("440", "660"));
        let request = pass.begin().unwrap();
        pass.finish(request);
        let job = queue.next_machine().unwrap();
        let report = format!("BLUE APPLY {} RESULT 0\n", job.request());
        let mut sender = Sender::awaiting(job);
        sender.sent.as_mut().unwrap().since -= REPLY_LIMIT + Duration::from_secs(1);
        assert_eq!(sender.observe(b"", &mut base, &queue), 0);
        pass.player.take_machine_reports();
        let Status::Delayed(message) = pass.status() else {
            panic!("{:?}", pass.status());
        };
        assert_eq!(message, DELAYED);
        assert!(pass.begin().is_none());
        assert!(sender.sent.is_some(), "the helper's count stays in use");
        // Told once.
        sender.observe(b"", &mut base, &queue);
        assert!(queue.take_machine_reports().unwrap().is_empty());

        sender.observe(report.as_bytes(), &mut base, &queue);
        pass.player.take_machine_reports();
        assert_eq!(pass.status(), Status::Applied);
        assert!(base.playback.csd_text.contains("660"));
        assert!(sender.explains_errors());
    }

    #[test]
    fn a_loop_that_cannot_start_reports_the_machine_as_not_applied() {
        let mut pass = Pass::new();
        let queue = pass.player.live.as_ref().unwrap().queue();
        let good = pass.player.live.as_ref().unwrap().plan.clone();
        let mut base = good.clone();
        pass.code(&BODY.replace("440", "660"));
        let request = pass.begin().unwrap();
        pass.finish(request);
        let job = queue.next_machine().unwrap();
        let report = format!("BLUE APPLY {} RESULT 0\n", job.request());
        let mut sender = Sender::awaiting(job);
        assert!(!sender.has_unproven());
        sender.observe(report.as_bytes(), &mut base, &queue);
        assert!(sender.has_unproven());
        pass.player.take_machine_reports();
        assert_eq!(pass.status(), Status::Applied);

        sender.revert(&queue, &good, "It does not start.");
        assert!(!sender.has_unproven(), "one return only");
        pass.player.take_machine_reports();
        let Status::Failed(message) = pass.status() else {
            panic!("{:?}", pass.status());
        };
        assert!(message.starts_with("It does not start."), "{message}");
        let live = pass.player.live.as_ref().unwrap();
        assert_eq!(live.plan.playback.csd_text, good.playback.csd_text);
        // Errors the replaced instrument left stay explained.
        assert!(sender.explains_errors());

        // A pass that starts keeps what was replaced before it.
        let request = pass.begin().unwrap();
        pass.finish(request);
        let job = queue.next_machine().unwrap();
        let report = format!("BLUE APPLY {} RESULT 0\n", job.request());
        let mut sender = Sender::awaiting(job);
        sender.observe(report.as_bytes(), &mut base, &queue);
        sender.started();
        assert!(!sender.has_unproven());
    }

    #[test]
    fn a_pass_that_ends_first_reports_the_request_and_counts_failed_tries() {
        let mut pass = Pass::new();
        let queue = pass.player.live.as_ref().unwrap().queue();
        let mut base = pass.player.live.as_ref().unwrap().plan.clone();
        // Only tries that Csound gave up have left an error to account for.
        let deleted = "INIT ERROR in instr 9: note deleted (2 init errors)\n";
        for (report, errors, counted, cancelled) in [
            (Some("INIT 2"), 2, 2, false),
            (Some("INIT 2"), 1, 1, false),
            (Some("INIT 1"), 0, 0, false),
            (None, 0, 0, false),
            (None, 0, 0, true),
        ] {
            pass.code(&BODY.replace("440", "660"));
            let request = pass.begin().unwrap();
            pass.finish(request);
            let job = queue.next_machine().unwrap();
            let request = job.request();
            let mut sender = Sender::awaiting(job);
            assert!(sender.explains_errors(), "a try is under way");
            if let Some(report) = report {
                let output = format!("{}BLUE APPLY {request} {report}\n", deleted.repeat(errors));
                assert_eq!(
                    sender.observe(output.as_bytes(), &mut base, &queue),
                    counted
                );
            }
            sender.end_pass(&queue, &AtomicBool::new(cancelled));
            pass.player.take_machine_reports();
            if cancelled {
                assert_eq!(pass.status(), Status::Applying);
            } else {
                assert!(matches!(pass.status(), Status::Failed(_)), "{report:?}");
            }
            pass.code(BODY);
        }
    }

    #[test]
    fn a_pass_without_a_machine_writer_takes_nothing() {
        let mut pass = Pass::new();
        pass.player.stop();
        assert_eq!(pass.status(), Status::Unavailable);
        pass.player.enable_preview_test(&pass.document);
        pass.player.install_test_ordinary_run(false);
        assert_eq!(pass.status(), Status::Unavailable);
        assert!(pass.begin().is_none());
        assert_eq!(
            pass.player.machine_apply_status(&pass.document, "x"),
            Status::Unavailable
        );
    }

    #[test]
    fn the_same_live_edit_without_a_machine_change_keeps_the_usual_notice() {
        let mut pass = Pass::new();
        let patch = pass
            .document
            .arrangement_patch(blue_data::project::ArrangementEdit::Add {});
        let change = pass.document.submit(ProjectOperation::Arrangement(patch));
        assert!(change.unwrap().is_some());
        pass.player
            .reconcile(Some((&pass.document, LiveEdit::Compiled)));
        let notice = pass.notices().unwrap();
        assert!(!notice.contains("Apply to Audio"), "{notice}");

        // Nor does an unrelated edit while a Machine's change still waits.
        pass.code(&BODY.replace("440", "660"));
        assert!(pass.notices().unwrap().contains("Apply to Audio"));
        pass.player
            .reconcile(Some((&pass.document, LiveEdit::Compiled)));
        let notice = pass.notices().unwrap();
        assert!(!notice.contains("Apply to Audio"), "{notice}");
    }
}
