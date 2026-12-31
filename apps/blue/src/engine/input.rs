//! The worker is the only producer of native input. Releasing a press
//! never waits for a free request slot and never needs the current target.
pub(crate) mod routing;

use super::{Log, next_run};
use blue_host::engine::{
    DeliveryError, EngineSession, EvaluationDisposition, EvaluationLanguage,
    ManagedInputDisposition, ManagedInputField as Field, ManagedInputNote,
};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
};

const PENDING: usize = 64;
pub(crate) const MOVED: &str =
    "The instrument for these notes changed. It is heard on the next Play.";

#[derive(Clone, Debug, Default)]
pub(crate) struct Port(Arc<Mutex<Queue>>, Option<u64>);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum MidiTarget {
    Number(u32),
    Named(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LiveTargets {
    pub(crate) orchestra_numeric: Vec<u32>,
    pub(crate) orchestra_named: Vec<String>,
    pub(crate) tracks: BTreeMap<String, u32>,
}

impl LiveTargets {
    pub(crate) fn from_startup(targets: &[blue_data::project::MidiInstrumentTarget]) -> Self {
        let mut result = Self::default();
        for target in targets {
            match target.kind {
                "track" => {
                    if let Some(track_id) = target.track_id.as_deref()
                        && let Ok(number) = target.runtime_instrument_id.parse::<u32>()
                        && number > 0
                    {
                        result.tracks.insert(track_id.to_owned(), number);
                    }
                }
                _ => {
                    if let Ok(number) = target.runtime_instrument_id.parse::<u32>()
                        && number > 0
                        && number.to_string() == target.runtime_instrument_id
                    {
                        result.orchestra_numeric.push(number);
                    } else if !target.runtime_instrument_id.is_empty() {
                        result
                            .orchestra_named
                            .push(target.runtime_instrument_id.clone());
                    }
                }
            }
        }
        result
    }

    // A private Machine number is installed for the scheduler, never for
    // external note input. Resolve p1 just as for moved instruments, so
    // fractional instances and numeric strings cannot alias a private voice.
    fn accepts(&self, instrument: &Field) -> bool {
        match named(instrument) {
            MidiTarget::Number(number) => {
                self.orchestra_numeric.contains(&number)
                    || self.tracks.values().any(|&target| target == number)
            }
            MidiTarget::Named(name) => self.orchestra_named.contains(&name),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.orchestra_numeric.is_empty()
            && self.orchestra_named.is_empty()
            && self.tracks.is_empty()
    }
}

type Instruments = HashMap<blue_data::project::AssignmentKey, MidiTarget>;

/// Where each playable instrument of the Orchestra takes its notes.
fn instruments(document: &blue_data::project::ProjectDocument) -> Instruments {
    use blue_data::project::OrchestraInputTarget;
    (document.instrument_targets().iter())
        .filter_map(|row| {
            let key = document.assignment_key(&row.id)?;
            let target = match document.orchestra_input_target(&key)? {
                OrchestraInputTarget::Number(number) => MidiTarget::Number(number),
                OrchestraInputTarget::Named(name) => MidiTarget::Named(name),
            };
            Some((key, target))
        })
        .collect()
}

/// The instrument that a note's first field names.
fn named(field: &Field) -> MidiTarget {
    match field {
        Field::Number(number) => MidiTarget::Number(number.abs() as u32),
        Field::Text(text) => {
            let name = text.trim_matches('"');
            name.parse::<f64>().map_or_else(
                |_| MidiTarget::Named(name.to_owned()),
                |number| MidiTarget::Number(number.abs() as u32),
            )
        }
    }
}

#[derive(Debug, Default)]
struct Queue {
    /// The instruments as the engine loaded them.
    compiled: Option<Arc<Instruments>>,
    /// Targets that edits have since given to another instrument.
    moved: BTreeSet<MidiTarget>,
    document: Option<(String, u32)>,
    epoch: u64,
    accepting: bool,
    live_only_targets: Option<Arc<LiveTargets>>,
    panic: bool,
    jobs: Vec<Job>,
    midi_presses: BTreeMap<(MidiTarget, u8), Weak<Press>>,
    evaluation: Option<Evaluation>,
}

#[derive(Debug)]
struct Evaluation {
    epoch: u64,
    language: EvaluationLanguage,
    source: String,
    current: Arc<AtomicBool>,
}

#[derive(Debug)]
struct Job {
    epoch: u64,
    owner: u64,
    held: Option<Arc<AtomicBool>>,
    notes: Vec<ManagedInputNote>,
}

impl Queue {
    fn follow(&mut self, document: &blue_data::project::ProjectDocument) {
        self.document = Some((document.document_id().to_owned(), document.revision()));
        if let Some(compiled) = &self.compiled {
            self.moved = instruments(document)
                .into_iter()
                .filter(|(key, target)| compiled.get(key) != Some(target))
                .map(|(_, target)| target)
                .collect();
        }
    }

    fn revoke_midi_presses(&mut self) {
        for press in self.midi_presses.values().filter_map(Weak::upgrade) {
            press.0.store(false, Ordering::Release);
        }
        self.midi_presses.clear();
    }

    fn push(
        &mut self,
        notes: Vec<ManagedInputNote>,
        held: Option<Arc<AtomicBool>>,
    ) -> Result<(), String> {
        // All producers, including direct MIDI presses, cross this boundary
        // before a batch receives an owner or any note is queued.
        if let Some(targets) = &self.live_only_targets
            && notes.iter().any(|note| !targets.accepts(&note.instrument))
        {
            return Err("Use an installed Orchestra or Track instrument for managed input.".into());
        }
        if self.jobs.len() >= PENDING {
            return Err("Too many pending notes.".into());
        }
        self.jobs.push(Job {
            epoch: self.epoch,
            owner: next_run(),
            held,
            notes,
        });
        Ok(())
    }
}

/// The input view keeps one guard for each physical or on-screen press.
pub(crate) struct Press(Arc<AtomicBool>);
impl Press {
    pub(crate) fn active(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

impl Drop for Press {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

impl Port {
    pub(crate) fn for_document(document: &blue_data::project::ProjectDocument) -> Self {
        let port = Self::default();
        if let Ok(mut q) = port.0.lock() {
            q.compiled = Some(Arc::new(instruments(document)));
        }
        port.bind(document);
        port
    }

    /// Where the engine takes notes for `key`, which edits may since have
    /// renumbered. `None` if this port doesn't know what was loaded.
    pub(crate) fn installed(
        &self,
        key: &blue_data::project::AssignmentKey,
    ) -> Option<Option<MidiTarget>> {
        let queue = self.0.lock().ok()?;
        Some(queue.compiled.as_ref()?.get(key).cloned())
    }

    /// Whether the engine's instrument at `target` is no longer the project's.
    pub(crate) fn moved(&self, target: &MidiTarget) -> bool {
        self.0
            .lock()
            .is_ok_and(|queue| queue.moved.contains(target))
    }

    pub(crate) fn bind(&self, document: &blue_data::project::ProjectDocument) {
        if let Ok(mut q) = self.0.lock() {
            q.follow(document);
            q.epoch = q.epoch.wrapping_add(1);
            q.jobs.clear();
            q.revoke_midi_presses();
            q.evaluation = None;
        }
    }

    /// Update the accepted document revision without incrementing the epoch
    /// or revoking held MIDI presses (used for live control/gate edits).
    pub(crate) fn advance_revision(&self, document: &blue_data::project::ProjectDocument) {
        if let Ok(mut q) = self.0.lock() {
            q.follow(document);
        }
    }

    /// Preferences and phrase edits keep the lease and accepted work.
    /// Input routing changes start a new lease.
    pub(crate) fn follow_edit(
        &self,
        document: &blue_data::project::ProjectDocument,
        kind: blue_data::project::LiveEdit,
    ) {
        if kind == blue_data::project::LiveEdit::Preference {
            self.advance_revision(document);
        } else {
            self.bind(document);
        }
    }

    pub(crate) fn trigger(&self, batch: blue_data::project::BlueLiveBatch) -> Result<(), String> {
        let notes = batch
            .notes
            .into_iter()
            .map(|note| ManagedInputNote {
                instrument: live_field(note.instrument),
                onset_seconds: note.onset_seconds,
                duration_seconds: note.duration_seconds,
                pfields: note.pfields.into_iter().map(live_field).collect(),
            })
            .collect();
        self.enqueue(notes, None, Some((batch.document, batch.revision)))
    }

    /// Note batches waiting for the engine worker.
    #[cfg(test)]
    pub(crate) fn queued_notes(&self) -> Vec<Vec<ManagedInputNote>> {
        let queue = self.0.lock().unwrap();
        queue.jobs.iter().map(|job| job.notes.clone()).collect()
    }

    /// One powered input run, across its panics and revisions.
    pub(crate) fn same_port(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub(crate) fn same_run(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) && self.1 == other.1
    }

    pub(crate) fn lease(&self) -> Option<Self> {
        let queue = self.0.lock().ok()?;
        self.accepts(&queue)
            .then(|| Self(self.0.clone(), Some(queue.epoch)))
    }

    fn accepts(&self, queue: &Queue) -> bool {
        queue.accepting && !queue.panic && self.1.is_none_or(|epoch| epoch == queue.epoch)
    }

    pub(crate) fn live_only_targets(&self) -> Option<Arc<LiveTargets>> {
        let queue = self.0.lock().ok()?;
        self.accepts(&queue).then_some(())?;
        queue.live_only_targets.clone()
    }

    pub(crate) fn ready(&self) -> bool {
        self.0.lock().is_ok_and(|queue| self.accepts(&queue))
    }

    #[cfg(test)]
    pub(crate) fn press(&self, target: u32, pitch: f64, velocity: f64) -> Result<Press, String> {
        self.press_notes(vec![midi_note(
            &MidiTarget::Number(target),
            0,
            pitch,
            velocity,
        )])
    }

    /// Aggregate MIDI sources by installed instrument and original MIDI key.
    /// The last release drops the single engine press. Piano Roll auditions
    /// still own independent note batches through press_notes.
    pub(crate) fn press_midi(
        &self,
        target: MidiTarget,
        key: u8,
        pitch: f64,
        velocity: f64,
    ) -> Result<Arc<Press>, String> {
        let mut queue = self.0.lock().map_err(|_| "Input is unavailable.")?;
        if !self.accepts(&queue) {
            return Err("Turn on Project Audio and wait for it to be ready.".into());
        }
        let identity = (target.clone(), key);
        if let Some(held) = queue.midi_presses.get(&identity).and_then(Weak::upgrade)
            && held.active()
        {
            return Ok(held);
        }
        queue
            .midi_presses
            .retain(|_, press| press.strong_count() > 0);
        let held = Arc::new(Press(Arc::new(AtomicBool::new(true))));
        queue.push(
            vec![midi_note(&target, key, pitch, velocity)],
            Some(held.0.clone()),
        )?;
        queue.midi_presses.insert(identity, Arc::downgrade(&held));
        Ok(held)
    }

    pub(crate) fn press_notes(&self, notes: Vec<ManagedInputNote>) -> Result<Press, String> {
        if notes.is_empty() {
            return Err("A held input batch requires at least one note.".into());
        }
        let held = Arc::new(AtomicBool::new(true));
        self.enqueue(notes, Some(held.clone()), None)?;
        Ok(Press(held))
    }

    fn enqueue(
        &self,
        notes: Vec<ManagedInputNote>,
        held: Option<Arc<AtomicBool>>,
        expected: Option<(String, u32)>,
    ) -> Result<(), String> {
        let mut queue = self.0.lock().map_err(|_| "Input is unavailable.")?;
        if expected.is_some() && expected != queue.document {
            return Err("The Live project changed before the trigger.".into());
        }
        if !self.accepts(&queue) {
            return Err("Turn on Project Audio and wait for it to be ready.".into());
        }
        if notes.is_empty() {
            return Ok(());
        }
        if (notes.iter()).any(|note| queue.moved.contains(&named(&note.instrument))) {
            return Err(MOVED.into());
        }
        queue.push(notes, held)
    }

    fn current_job(&self, job: &Job) -> bool {
        self.0
            .lock()
            .is_ok_and(|q| self.accepts(&q) && q.epoch == job.epoch)
    }

    /// A port is leased from the ready project before each editor command.
    /// Only one pending source buffer is retained. Never replay on a new lease.
    pub(crate) fn evaluate(
        &self,
        language: EvaluationLanguage,
        source: String,
        current: Arc<AtomicBool>,
    ) -> Result<(), String> {
        if source.len() > 4 * 1024 * 1024 || source.trim().is_empty() || source.contains('\0') {
            return Err("Invalid or oversized Csound source.".into());
        }
        let mut q = self.0.lock().map_err(|_| "Project Audio is unavailable.")?;
        if self.1.is_none() || !self.accepts(&q) {
            return Err("Project Audio changed. Evaluate again.".into());
        }
        if q.evaluation
            .as_ref()
            .is_some_and(|pending| pending.current.load(Ordering::Acquire))
        {
            return Err("A Csound evaluation is pending.".into());
        }
        q.evaluation = Some(Evaluation {
            epoch: q.epoch,
            language,
            source,
            current,
        });
        Ok(())
    }

    fn take_evaluation(&self) -> Option<Evaluation> {
        let mut q = self.0.lock().ok()?;
        let pending = q.evaluation.take()?;
        (self.accepts(&q) && q.epoch == pending.epoch && pending.current.load(Ordering::Acquire))
            .then_some(pending)
    }

    // Retain an epoch-bound lease through the host worker's final send attempt.
    fn evaluation_guard(&self, job: &Evaluation) -> impl Fn() -> bool + Send + 'static + use<> {
        let port = Self(self.0.clone(), Some(job.epoch));
        let current = job.current.clone();
        move || current.load(Ordering::Acquire) && port.ready()
    }

    #[cfg(test)]
    pub(crate) fn take_test_evaluation(&self) -> Option<(EvaluationLanguage, String)> {
        self.take_evaluation()
            .map(|pending| (pending.language, pending.source))
    }

    #[cfg(test)]
    pub(crate) fn consume_test_panic(&self) {
        assert!(std::mem::take(&mut self.0.lock().unwrap().panic));
    }

    pub(crate) fn all_notes_off(&self) {
        if let Ok(mut queue) = self.0.lock()
            && self.accepts(&queue)
        {
            queue.jobs.clear();
            queue.revoke_midi_presses();
            queue.evaluation = None;
            queue.epoch = queue.epoch.wrapping_add(1);
            queue.panic = true;
        }
    }
}

fn live_field(value: blue_data::project::BlueLiveField) -> Field {
    match value {
        blue_data::project::BlueLiveField::Number(number) => Field::Number(number),
        blue_data::project::BlueLiveField::Text(text) => Field::Text(text),
    }
}

fn midi_note(target: &MidiTarget, key: u8, pitch: f64, velocity: f64) -> ManagedInputNote {
    // Electron's managed keyboard uses the original MIDI key in p1, so
    // Csound can distinguish held notes even if they map to the same pitch.
    let instrument = match target {
        MidiTarget::Number(number) => {
            Field::Number(f64::from(*number) + f64::from(key.min(127)) / 1000.)
        }
        MidiTarget::Named(name) => Field::Text(name.clone()),
    };
    ManagedInputNote {
        instrument,
        onset_seconds: 0.,
        duration_seconds: -1.,
        pfields: vec![Field::Number(pitch), Field::Number(velocity)],
    }
}

pub(crate) struct Performer {
    port: Port,
    held: BTreeMap<u64, HeldBatch>,
    active: usize,
}

struct HeldBatch {
    press: Arc<AtomicBool>,
    remaining: usize,
}

impl Performer {
    pub(crate) fn new(port: Port) -> Self {
        Self::start(port, None)
    }

    pub(super) fn live_only(port: Port, targets: LiveTargets) -> Self {
        Self::start(port, Some(Arc::new(targets)))
    }

    fn start(port: Port, live_only_targets: Option<Arc<LiveTargets>>) -> Self {
        if let Ok(mut queue) = port.0.lock() {
            queue.live_only_targets = live_only_targets;
            queue.accepting = true;
        }
        Self {
            port,
            held: BTreeMap::new(),
            active: 0,
        }
    }

    pub(super) fn suspend_if_idle(&self) -> bool {
        self.active == 0
            && self.port.0.lock().is_ok_and(|mut queue| {
                if !queue.accepting
                    || queue.panic
                    || !queue.jobs.is_empty()
                    || queue
                        .evaluation
                        .as_ref()
                        .is_some_and(|job| job.current.load(Ordering::Acquire))
                {
                    return false;
                }
                queue.accepting = false;
                true
            })
    }

    // Release starts a tail. Continue reading until each voice has a
    // terminal receipt, including when no new key has been pressed.
    fn observe(&mut self, owner: u64, disposition: ManagedInputDisposition) {
        use ManagedInputDisposition::*;
        match disposition {
            Started | Released => {}
            Cancelled | Finished | RuntimeFailure => {
                self.active -= 1;
                if let Some(batch) = self.held.get_mut(&owner) {
                    batch.remaining -= 1;
                    if batch.remaining == 0 {
                        batch.press.store(false, Ordering::Release);
                        self.held.remove(&owner);
                    }
                }
            }
        }
    }

    pub(super) fn pump(&mut self, session: &mut EngineSession, log: &Log) -> Result<(), String> {
        let (panic, jobs) = {
            let mut q = self
                .port
                .0
                .lock()
                .map_err(|_| "Input worker is unavailable.")?;
            let count = q.jobs.len().min(8);
            (
                std::mem::take(&mut q.panic),
                q.jobs.drain(..count).collect::<Vec<_>>(),
            )
        };
        if panic {
            session.panic_managed_input().map_err(|e| e.to_string())?;
            self.held.clear();
        }
        // Release is processed before new attacks. A failed release must
        // retire this run, even if subsequent telemetry would be available.
        let released: Vec<_> = self
            .held
            .iter()
            .filter_map(|(owner, batch)| (!batch.press.load(Ordering::Acquire)).then_some(*owner))
            .collect();
        for owner in released {
            session
                .release_managed_input(owner, None)
                .map_err(|e| e.to_string())?;
            self.held.remove(&owner);
        }
        for job in jobs {
            if job
                .held
                .as_ref()
                .is_some_and(|h| !h.load(Ordering::Acquire))
                || !self.port.current_job(&job)
            {
                continue;
            }
            match session.submit_managed_input(job.owner, job.notes) {
                Ok(tokens) => {
                    self.active += tokens.len();
                    if let Some(press) = job.held {
                        self.held.insert(
                            job.owner,
                            HeldBatch {
                                press,
                                remaining: tokens.len(),
                            },
                        );
                    }
                }
                Err(DeliveryError::Unresolved(message)) => return Err(message.to_string()),
                Err(e) => {
                    if let Some(held) = job.held {
                        held.store(false, Ordering::Release);
                    }
                    log.lock()
                        .map_err(|_| "Input diagnostics failed.")?
                        .notice(e.to_string());
                }
            }
        }
        if self.active > 0 {
            for receipt in session
                .managed_input_receipts()
                .map_err(|e| e.to_string())?
            {
                self.observe(receipt.owner, receipt.disposition);
                if receipt.disposition == ManagedInputDisposition::RuntimeFailure {
                    log.lock()
                        .map_err(|_| "Input diagnostics failed.")?
                        .notice(receipt.diagnostic);
                }
            }
        }
        // Service note releases and input receipts before compiling editor code.
        // An uncertain submission retires this pass. Never resend it.
        if let Some(job) = self.port.take_evaluation() {
            let result = session.evaluate_project_code_if(
                job.language,
                &job.source,
                self.port.evaluation_guard(&job),
            );
            let failed = result.is_err();
            let notice = match result {
                Ok(EvaluationDisposition::Evaluated) => "Orchestra code evaluated.".into(),
                Ok(EvaluationDisposition::Submitted) => "Score submitted to Csound.".into(),
                Err(DeliveryError::Unresolved(error)) => {
                    return Err(format!("Csound may have received the code. {error}"));
                }
                Err(DeliveryError::Unsupported) => {
                    "This engine cannot evaluate editor code.".into()
                }
                Err(error) => format!("Csound evaluation failed. {error}"),
            };
            if self.port.evaluation_guard(&job)() {
                log.lock()
                    .map_err(|_| "Input diagnostics failed.")?
                    .evaluation(notice, failed);
            }
        }
        Ok(())
    }
}

impl Drop for Performer {
    fn drop(&mut self) {
        if let Ok(mut q) = self.port.0.lock() {
            q.accepting = false;
            q.jobs.clear();
            q.revoke_midi_presses();
            q.evaluation = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_machine_rejects_the_whole_managed_batch_but_keeps_public_and_track_input() {
        use blue_data::project::{
            BlueLiveBatch,
            BlueLiveField::{Number, Text},
            BlueLiveNote, ProjectDocument,
        };
        let xml = include_str!("../../../../rust/crates/blue-host/tests/fixtures/clips-launcher.blue")
            .replacen("blue.soundObject.GenericScore", "blue.soundObject.Machine", 1)
            .replace("<score>i1 0 3.9 220 0.12</score>", r#"<outputMode>AUDIO</outputMode>
                <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name>
                <instrumentText>outs 0, 0</instrumentText></instrument>
                <scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON"><code/><noteText/><commandLine/></scoreGeneration><comment/>"#);
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "clip.blue", "clip").ok);
        let score = doc.prepare_clip_score().unwrap();
        assert_eq!(score.clips[0].events[0].pfields[0], 2.);
        let targets = LiveTargets::from_startup(&score.startup.midi_instrument_targets);
        let port = Port::for_document(&doc);
        let performer = Performer::live_only(port.clone(), targets);
        let trigger = |instrument| {
            port.trigger(BlueLiveBatch {
                document: doc.document_id().to_owned(),
                revision: doc.revision(),
                notes: [Number(1.), instrument]
                    .into_iter()
                    .map(|instrument| BlueLiveNote {
                        instrument,
                        onset_seconds: 0.,
                        duration_seconds: 1.,
                        pfields: vec![],
                    })
                    .collect(),
            })
        };
        for private in [
            Number(2.),
            Number(2.25),
            Text("2".into()),
            Text("2.5".into()),
        ] {
            assert!(trigger(private).unwrap_err().contains("Orchestra"));
            assert!(port.queued_notes().is_empty());
        }
        assert!(
            port.press_midi(MidiTarget::Number(2), 60, 440., 0.2)
                .is_err()
        );
        assert!(port.queued_notes().is_empty());
        trigger(Number(1.25)).unwrap();
        assert_eq!(port.queued_notes()[0].len(), 2);
        drop(performer);
        let _next = Performer::live_only(
            port.clone(),
            LiveTargets {
                orchestra_numeric: vec![1],
                orchestra_named: vec!["Lead".into()],
                tracks: BTreeMap::from([("track".into(), 2)]),
            },
        );
        trigger(Number(2.25)).unwrap();
        trigger(Text("Lead".into())).unwrap();
        assert_eq!(port.queued_notes().len(), 2);
    }

    #[test]
    fn midi_guards_share_one_attack_per_target_and_key_until_the_last_release() {
        let port = Port::default();
        let _worker = Performer::new(port.clone());
        let lease = port.lease().unwrap();
        let virtual_press = lease
            .press_midi(MidiTarget::Number(1), 60, 440., 0.2)
            .unwrap();
        let hardware_press = lease
            .press_midi(MidiTarget::Number(1), 60, 440., 0.7)
            .unwrap();
        assert!(Arc::ptr_eq(&virtual_press, &hardware_press));
        assert_eq!(port.0.lock().unwrap().jobs.len(), 1);
        let flag = virtual_press.0.clone();
        let other_target = lease
            .press_midi(MidiTarget::Number(2), 60, 440., 0.2)
            .unwrap();
        let other_key = lease
            .press_midi(MidiTarget::Number(1), 61, 440., 0.2)
            .unwrap();
        let named_voice = lease
            .press_midi(MidiTarget::Named("Lead".into()), 60, 440., 0.2)
            .unwrap();
        {
            let queue = port.0.lock().unwrap();
            assert_eq!(queue.jobs.len(), 4);
            assert_eq!(queue.jobs[0].notes[0].instrument, Field::Number(1.060));
            assert_eq!(queue.jobs[1].notes[0].instrument, Field::Number(2.060));
            assert_eq!(queue.jobs[2].notes[0].instrument, Field::Number(1.061));
            assert_eq!(
                queue.jobs[3].notes[0].instrument,
                Field::Text("Lead".into())
            );
        }
        drop(virtual_press);
        assert!(flag.load(Ordering::Acquire));
        drop(hardware_press);
        assert!(!flag.load(Ordering::Acquire));
        assert!(other_target.active());
        assert!(other_key.active());
        assert!(named_voice.active());

        let doc = blue_data::project::ProjectDocument::default();
        port.advance_revision(&doc);
        assert!(other_target.active());
        assert!(other_key.active());
        assert!(named_voice.active());
        assert!(lease.ready());
        assert_eq!(
            port.0.lock().unwrap().document,
            Some((doc.document_id().to_owned(), doc.revision()))
        );

        port.bind(&doc);
        assert!(!other_target.active());
        assert!(!other_key.active());
        assert!(!named_voice.active());
        assert!(
            lease
                .press_midi(MidiTarget::Number(1), 60, 440., 0.2)
                .is_err()
        );
        let fresh = port.lease().unwrap();
        let new_voice = fresh
            .press_midi(MidiTarget::Number(1), 60, 440., 0.2)
            .unwrap();
        lease.all_notes_off();
        assert!(new_voice.active());
        fresh.all_notes_off();
        assert!(!new_voice.active());
    }

    #[test]
    fn powered_live_roll_edits_keep_accepted_input_but_reject_late_preparations() {
        use blue_data::project::{
            BlueLiveSlot, BlueLiveTrigger, PianoRollEdit, ProjectDocument, ProjectOperation,
        };

        let xml = include_str!("../../../../rust/fixtures/blue-live-piano-roll.blue");
        let mut doc = ProjectDocument::default();
        let loaded = doc.load_xml(xml, "live.blue", "live");
        assert!(loaded.ok, "{loaded:?}");
        let port = Port::for_document(&doc);
        let worker = Performer::new(port.clone());
        let mut player = crate::engine::Player::default();
        player.set_test_input_port(Some(port.clone()));
        let lease = player.input_port(&doc).unwrap();
        let held = lease
            .press_midi(MidiTarget::Number(1), 60, 440., 0.2)
            .unwrap();
        let prepare = |doc: &ProjectDocument| {
            doc.prepare_blue_live_trigger(BlueLiveTrigger::Enabled)
                .unwrap()
        };
        lease.trigger(prepare(&doc)).unwrap();
        let accepted = port.queued_notes();
        assert_eq!(accepted.len(), 2);
        lease
            .evaluate(
                EvaluationLanguage::Score,
                "i1 0 1".into(),
                Arc::new(AtomicBool::new(true)),
            )
            .unwrap();

        // The enabled phrase is already queued. Edit the disabled sibling,
        // including a display preference, without retriggering either one.
        let slot = BlueLiveSlot { column: 0, row: 1 };
        let roll = doc.blue_live_piano_roll(&slot, "two").unwrap();
        for edit in [
            PianoRollEdit::MoveNote {
                index: 0,
                start: 1.,
                octave: 8,
                scale_degree: 4,
            },
            PianoRollEdit::SetSnap {
                enabled: !roll.snap_enabled,
                value: roll.snap_value,
            },
        ] {
            let patch = doc.blue_live_piano_roll_patch(slot, "two".into(), edit);
            let mut late = prepare(&doc);
            let mut change = doc
                .submit(ProjectOperation::BlueLivePianoRoll(patch))
                .unwrap()
                .unwrap();
            for step in 0..3 {
                if step > 0 {
                    change = doc.replay(&change.inverse).unwrap();
                }
                assert!(
                    player.follow_test_input(Some((&doc, change.inverse.live_edit().unwrap())))
                );
                assert!(held.active());
                assert!(lease.ready());
                assert!(lease.trigger(late).is_err());
                late = prepare(&doc);
                assert_eq!(
                    port.0.lock().unwrap().document,
                    Some((late.document.clone(), late.revision))
                );
                assert_eq!(port.queued_notes(), accepted);
            }
        }
        assert!(lease.take_test_evaluation().is_some());
        lease.trigger(prepare(&doc)).unwrap();
        drop(worker);
        assert!(!held.active());
        assert!(port.queued_notes().is_empty());

        let replay = Port::for_document(&doc);
        let _worker = Performer::new(replay.clone());
        player.set_test_input_port(Some(replay.clone()));
        assert!(lease.trigger(prepare(&doc)).is_err());
        assert!(replay.queued_notes().is_empty());
        player
            .input_port(&doc)
            .unwrap()
            .trigger(prepare(&doc))
            .unwrap();
        assert_eq!(replay.queued_notes().len(), 1);
    }

    #[test]
    fn code_input_is_bound_to_one_epoch_and_one_editor() {
        let port = Port::default();
        let worker = Performer::new(port.clone());
        let current = Arc::new(AtomicBool::new(true));
        let lease = port.lease().unwrap();
        let submit = |port: &Port| {
            port.evaluate(EvaluationLanguage::Score, "i1 0 1".into(), current.clone())
        };
        assert!(submit(&port).is_err());
        submit(&lease).unwrap();
        assert!(!worker.suspend_if_idle());
        assert!(submit(&lease).is_err());
        current.store(false, Ordering::Release);
        assert!(port.take_evaluation().is_none());
        current.store(true, Ordering::Release);
        submit(&lease).unwrap();
        port.bind(&blue_data::project::ProjectDocument::default());
        assert!(port.take_evaluation().is_none());
        assert!(submit(&lease).is_err());
        let fresh = port.lease().unwrap();
        submit(&fresh).unwrap();
        port.all_notes_off();
        assert!(port.take_evaluation().is_none());
    }

    #[test]
    fn evaluation_can_be_withdrawn_after_dequeue() {
        let port = Port::default();
        let _worker = Performer::new(port.clone());
        let dequeue = || {
            let flag = Arc::new(AtomicBool::new(true));
            port.lease()
                .unwrap()
                .evaluate(EvaluationLanguage::Score, "i1 0 1".into(), flag.clone())
                .unwrap();
            let job = port.take_evaluation().unwrap();
            let current = port.evaluation_guard(&job);
            assert!(current());
            (flag, current)
        };
        let (flag, current) = dequeue();
        flag.store(false, Ordering::Release);
        assert!(!current());
        let (_, current) = dequeue();
        port.bind(&blue_data::project::ProjectDocument::default());
        assert!(!current());
        let (_, current) = dequeue();
        port.all_notes_off();
        assert!(!current());
    }

    #[test]
    fn rebind_revokes_drained_input_as_well_as_queued_notes() {
        let port = Port::default();
        let _worker = Performer::new(port.clone());
        let _press = port.press(1, 440., 0.1).unwrap();
        let job = port.0.lock().unwrap().jobs.pop().unwrap();
        assert!(port.current_job(&job));
        port.bind(&blue_data::project::ProjectDocument::default());
        assert!(!port.current_job(&job));
    }

    #[test]
    fn stale_device_cannot_replay_after_the_worker_consumed_panic() {
        let port = Port::default();
        let _worker = Performer::new(port.clone());
        let device = port.lease().unwrap();
        port.all_notes_off();
        port.0.lock().unwrap().panic = false;
        let fresh = port.lease().unwrap();
        assert!(!device.ready());
        assert!(!device.same_run(&fresh));
        assert!(device.press(1, 440., 0.1).is_err());
        let _held = fresh.press(1, 440., 0.1).unwrap();
    }

    #[test]
    fn overlapping_release_tails_keep_receipt_polling_active() {
        use ManagedInputDisposition::*;
        let mut worker = Performer::new(Port::default());
        worker.active = 2;
        for owner in [1, 2] {
            worker.held.insert(
                owner,
                HeldBatch {
                    press: Arc::new(AtomicBool::new(true)),
                    remaining: 1,
                },
            );
            worker.observe(owner, Started);
        }
        worker.observe(1, Released);
        assert_eq!(worker.active, 2);
        worker.observe(1, Finished);
        assert_eq!(worker.active, 1);
        assert!(worker.held.contains_key(&2));
        worker.observe(2, Released);
        assert_eq!(worker.active, 1);
        worker.observe(2, Finished);
        assert_eq!(worker.active, 0);
        assert!(worker.held.is_empty());
    }

    #[test]
    fn one_finished_voice_keeps_the_audition_batch_releasable() {
        use ManagedInputDisposition::*;
        let mut worker = Performer::new(Port::default());
        let press = Press(Arc::new(AtomicBool::new(true)));
        worker.active = 2;
        worker.held.insert(
            1,
            HeldBatch {
                press: press.0.clone(),
                remaining: 2,
            },
        );
        worker.observe(1, Finished);
        assert!(press.active());
        assert_eq!(worker.active, 1);
        drop(press);
        assert!(!worker.held[&1].press.load(Ordering::Acquire));
        worker.observe(1, Finished);
        assert!(worker.held.is_empty());
    }

    #[test]
    fn replacing_or_cancelling_held_batches_revokes_the_exact_queued_owners() {
        let port = Port::default();
        let _worker = Performer::new(port.clone());
        let lease = port.lease().unwrap();
        let note = ManagedInputNote {
            instrument: Field::Number(1.),
            onset_seconds: 0.,
            duration_seconds: -1.,
            pfields: vec![Field::Number(440.)],
        };
        let prior = lease.press_notes(vec![note.clone(), note.clone()]).unwrap();
        let replacement = lease.press_notes(vec![note.clone()]).unwrap();
        drop(prior);
        {
            let queue = port.0.lock().unwrap();
            assert_eq!(queue.jobs[0].notes.len(), 2);
            assert!(!queue.jobs[0].held.as_ref().unwrap().load(Ordering::Acquire));
            assert!(queue.jobs[1].held.as_ref().unwrap().load(Ordering::Acquire));
        }
        port.bind(&blue_data::project::ProjectDocument::default());
        assert!(lease.press_notes(vec![note]).is_err());
        drop(replacement);
        assert!(port.0.lock().unwrap().jobs.is_empty());
    }

    #[test]
    fn release_and_panic_are_independent_of_queue_capacity_and_later_sessions() {
        let port = Port::default();
        assert!(port.press(1, 440., 0.1).is_err());
        let worker = Performer::new(port.clone());
        let first = port.press(1, 440., 0.1).unwrap();
        let others = (1..PENDING)
            .map(|_| port.press(1, 440., 0.1).unwrap())
            .collect::<Vec<_>>();
        assert!(port.press(1, 440., 0.1).is_err());
        drop(first);
        {
            let q = port.0.lock().unwrap();
            assert!(!q.jobs[0].held.as_ref().unwrap().load(Ordering::Acquire));
            assert!(q.jobs[1].held.as_ref().unwrap().load(Ordering::Acquire));
        }
        port.all_notes_off();
        assert!(!port.ready());
        assert!(port.0.lock().unwrap().jobs.is_empty());
        drop(worker);
        let replacement = Port::default();
        let _worker = Performer::new(replacement.clone());
        let _p = replacement.press(1, 440., 0.1).unwrap();
        drop(others);
        assert!(
            replacement.0.lock().unwrap().jobs[0]
                .held
                .as_ref()
                .unwrap()
                .load(Ordering::Acquire)
        );
        assert!(!port.ready());
    }

    #[test]
    fn a_note_never_reaches_an_instrument_that_took_another_number() {
        use blue_data::project::{ArrangementEdit, ProjectDocument, ProjectOperation};
        let xml = include_str!("../../../../rust/fixtures/scheduled-parameter-mixer.blue");
        let mut document = ProjectDocument::default();
        let loaded = document.load_xml(xml, "moved.blue", "moved");
        assert!(loaded.ok, "{loaded:?}");
        let port = Port::for_document(&document);
        let _worker = Performer::new(port.clone());
        assert!(port.press(1, 440., 0.1).is_ok());
        // The engine's instrument 1 is no longer at 1 in the project.
        let target = document.instrument_targets()[0].id.clone();
        let edit = ArrangementEdit::Renumber {
            target,
            id: "7".into(),
        };
        let operation = ProjectOperation::Arrangement(document.arrangement_patch(edit));
        document.submit(operation).unwrap();
        port.advance_revision(&document);
        assert_eq!(port.press(7, 440., 0.1).err().as_deref(), Some(MOVED));
        assert!(port.press(1, 440., 0.1).is_ok());
    }
}
