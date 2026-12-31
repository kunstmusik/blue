//! Background single-clip preparation and incremental launcher graph updates.
//!
//! Ownership and lifecycle:
//! - One `ClipRefreshChannel` belongs to a single launcher session (`run`).
//! - The UI thread only writes the latest `ProjectDocument` snapshot into the
//!   single coalesced `waiting` slot and never prepares clips.
//! - One dedicated background worker (`blue-clip-refresh`) pops `waiting`,
//!   calls `ProjectDocument::prepare_clip_updates` (no scripts), and writes
//!   the result into the single coalesced `prepared` slot.
//! - Only the engine-serving thread (`perform`) owns `ClipGraphState` and
//!   calls `EngineSession::publish_clips_revision`.
//! - Stop, Drop, project replacement, or session loss sets `cancelled` and
//!   wakes the prep worker; late results are discarded and never reach
//!   another session.
use super::LauncherBinding;
use blue_data::project::{
    ClipUpdateBatch, CompiledClipGraph, PreparedClip, PreparedClipEvent, PreparedClipScore,
    PreparedClipUpdate, ProjectDocument,
};
use blue_host::engine::{ClipLimits, ClipSessionState, ClipSource};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    sync::{
        Arc, Condvar, LockResult, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    thread,
};

const MAX_ENGINE_EVENTS: usize = 8192;
const MAX_WIRE_BYTES: usize = 4 * 1024 * 1024;

// Consumption retires the control packet, not its quantized reservation.
// Even a different Track's loop update advances the entire graph revision.
pub(super) fn can_refresh_clips(state: &ClipSessionState) -> bool {
    !state.audition_active
        && !state.commands_in_flight
        && state.tracks.iter().all(|track| track.pending.is_none())
}

/// Compiled metadata shared by one launcher session.
pub(super) struct ClipGraphBase {
    pub(super) compiled: CompiledClipGraph,
}

impl ClipGraphBase {
    pub(super) fn from_prepared(score: &PreparedClipScore) -> Option<Self> {
        Some(Self {
            compiled: score.compiled_graph.clone()?,
        })
    }
}

pub(super) enum Publication {
    Superseded,
    Applied,
    Rejected(blue_host::engine::DeliveryError),
}

pub(super) struct ClipRefreshPrepared {
    baseline: Arc<KnownClipState>,
    document: Box<ProjectDocument>,
    pub(super) failure: Option<String>,
    pub(super) document_revision: u32,
    pub(super) batch: ClipUpdateBatch,
}

type KnownClipState = (BTreeMap<String, u64>, BTreeMap<String, BTreeSet<u32>>);

pub(super) struct ClipRefreshChannel {
    cancelled: Arc<AtomicBool>,
    // Independent from Stop: the launcher must surface this failure rather
    // than classify it as a normal end or retry on an ordinary Score pass.
    failed: AtomicBool,
    base: OnceLock<Arc<ClipGraphBase>>,
    known_state: Mutex<Option<Arc<KnownClipState>>>,
    requested: AtomicU32,
    cancelled_start: AtomicU64,
    waiting: Mutex<Option<Box<ProjectDocument>>>,
    prepared: Mutex<Option<ClipRefreshPrepared>>,
    engine_thread: OnceLock<thread::Thread>,
    wake: Condvar,
}

const REFRESH_FAILED: &str = "Clip refresh failed. Stop and start playback again.";

impl ClipRefreshChannel {
    pub(super) fn new(cancelled: Arc<AtomicBool>) -> Arc<Self> {
        Arc::new(Self {
            cancelled,
            failed: AtomicBool::new(false),
            base: OnceLock::new(),
            known_state: Mutex::new(None),
            requested: AtomicU32::new(0),
            cancelled_start: AtomicU64::new(0),
            waiting: Mutex::new(None),
            prepared: Mutex::new(None),
            engine_thread: OnceLock::new(),
            wake: Condvar::new(),
        })
    }

    fn wake_engine(&self) {
        if let Some(engine) = self.engine_thread.get() {
            engine.unpark();
        }
    }

    // Called outside every channel lock. Synchronize with the worker's
    // predicate check even on poison, without accessing a poisoned payload.
    fn fail(&self) {
        if !self.failed.swap(true, Ordering::AcqRel) {
            drop(self.waiting.lock());
            self.wake.notify_all();
            self.wake_engine();
        }
    }

    pub(super) fn check(&self) -> Result<(), &'static str> {
        if self.waiting.is_poisoned()
            || self.prepared.is_poisoned()
            || self.known_state.is_poisoned()
        {
            self.fail();
        }
        if self.failed.load(Ordering::Acquire) {
            Err(REFRESH_FAILED)
        } else {
            Ok(())
        }
    }

    fn retired(&self) -> bool {
        self.failed.load(Ordering::Acquire) || self.cancelled.load(Ordering::Acquire)
    }

    pub(super) fn current(&self, revision: u32) -> bool {
        self.check().is_ok() && !self.retired() && self.requested() == revision
    }

    fn acquire<'a, T>(&self, result: LockResult<MutexGuard<'a, T>>) -> Option<MutexGuard<'a, T>> {
        match result {
            Ok(guard) => Some(guard),
            Err(poison) => {
                drop(poison);
                self.fail();
                None
            }
        }
    }

    pub(super) fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        if let Some(mut waiting) = self.acquire(self.waiting.lock()) {
            *waiting = None;
        }
        self.wake.notify_all();
        self.wake_engine();
        if let Some(mut prepared) = self.acquire(self.prepared.lock()) {
            *prepared = None;
        }
    }

    pub(super) fn install_base(&self, base: Arc<ClipGraphBase>) {
        let known = (
            base.compiled.clip_fingerprints.clone(),
            base.compiled.clip_used_targets.clone(),
        );
        let Some(mut slot) = self.acquire(self.known_state.lock()) else {
            return;
        };
        if self.retired() {
            return;
        }
        *slot = Some(Arc::new(known));
        if self.base.set(base).is_err() {
            drop(slot);
            self.fail();
        }
    }

    pub(super) fn has_base(&self) -> bool {
        self.check().is_ok() && !self.retired() && self.base.get().is_some()
    }

    pub(super) fn set_engine_thread(&self, thread: thread::Thread) {
        if self.engine_thread.set(thread).is_err() {
            self.fail();
        }
    }

    /// Only this session's document may enter the coalesced slot.
    pub(super) fn enqueue(&self, document: &ProjectDocument) {
        if self.has_base()
            && self
                .base
                .get()
                .is_some_and(|base| base.compiled.document == document.document_id())
        {
            self.schedule(Box::new(document.clone()));
        }
    }

    fn schedule(&self, document: Box<ProjectDocument>) {
        let Some(mut waiting) = self.acquire(self.waiting.lock()) else {
            return;
        };
        if self.retired() || self.requested() > document.revision() {
            return;
        }
        self.requested.store(document.revision(), Ordering::Release);
        *waiting = Some(document);
        self.wake.notify_all();
    }

    pub(super) fn cancelled_launch(&self, id: u64) -> bool {
        self.cancelled_start.load(Ordering::Acquire) == id
    }

    pub(super) fn requested(&self) -> u32 {
        self.requested.load(Ordering::Acquire)
    }

    pub(super) fn take_prepared(&self) -> Option<ClipRefreshPrepared> {
        let item = self.acquire(self.prepared.lock())?.take()?;
        if !self.current(item.document_revision) {
            return None;
        }
        // Undo prepared during publish must use the acknowledged graph.
        let current = self
            .acquire(self.known_state.lock())?
            .as_ref()
            .is_some_and(|known| Arc::ptr_eq(known, &item.baseline));
        if !current {
            self.schedule(item.document);
            return None;
        }
        Some(item)
    }

    /// Recheck at the submission boundary. Acknowledgements always advance
    /// the baseline, including when Undo arrived during the call.
    pub(super) fn try_publish(
        &self,
        prepared: &ClipRefreshPrepared,
        publish: impl FnOnce() -> Result<u64, blue_host::engine::DeliveryError>,
    ) -> Result<Publication, &'static str> {
        if !self.current(prepared.document_revision) {
            self.check()?;
            return Ok(Publication::Superseded);
        }
        let result = publish();
        if result.is_ok() && !self.record_applied(&prepared.batch) {
            self.check()?;
            return Ok(Publication::Superseded);
        }
        self.check()?;
        Ok(match result {
            Ok(_) => Publication::Applied,
            Err(reason) => Publication::Rejected(reason),
        })
    }

    /// After acknowledgement even an older revision must update the baseline
    /// for Undo. Failure to record it retires this pass before local commit.
    pub(super) fn record_applied(&self, batch: &ClipUpdateBatch) -> bool {
        if self.check().is_err() || self.retired() {
            return false;
        }
        let Some(mut slot) = self.acquire(self.known_state.lock()) else {
            return false;
        };
        let Some(known) = slot.as_mut() else {
            drop(slot);
            self.fail();
            return false;
        };
        let (known_fp, known_targets) = Arc::make_mut(known);
        known_fp.retain(|id, _| batch.present_clip_ids.contains(id));
        known_targets.retain(|id, _| batch.present_clip_ids.contains(id));
        for (id, fp) in &batch.fingerprints {
            known_fp.insert(id.clone(), *fp);
        }
        for (id, targets) in &batch.used_targets {
            known_targets.insert(id.clone(), targets.clone());
        }
        drop(slot);
        self.check().is_ok() && !self.retired()
    }

    #[cfg(test)]
    pub(super) fn has_waiting(&self) -> bool {
        self.acquire(self.waiting.lock())
            .is_some_and(|w| w.is_some())
    }

    fn take_next_job(&self) -> Option<(Arc<ClipGraphBase>, Box<ProjectDocument>)> {
        let mut waiting = self.acquire(self.waiting.lock())?;
        loop {
            if self.retired() {
                return None;
            }
            if let Some(doc) = waiting.take() {
                return Some((self.base.get()?.clone(), doc));
            }
            waiting = self.acquire(self.wake.wait(waiting))?;
        }
    }

    fn prepare(
        &self,
        base: &ClipGraphBase,
        document: Box<ProjectDocument>,
    ) -> Option<ClipRefreshPrepared> {
        let baseline = self.acquire(self.known_state.lock())?.clone()?;
        let result = document.prepare_clip_updates_incremental(
            &base.compiled,
            None,
            &baseline.0,
            &baseline.1,
        );
        let (batch, failure) = match result {
            Ok(batch) => (batch, None),
            Err(error) => (ClipUpdateBatch::default(), Some(error.message)),
        };
        Some(ClipRefreshPrepared {
            document_revision: document.revision(),
            document,
            baseline,
            batch,
            failure,
        })
    }

    fn publish_prepared(&self, item: ClipRefreshPrepared) {
        let Some(mut prepared) = self.acquire(self.prepared.lock()) else {
            return;
        };
        if self.retired() || item.document_revision != self.requested() {
            return;
        }
        *prepared = Some(item);
        drop(prepared);
        self.wake_engine();
    }

    fn run(
        &self,
        prepare: impl Fn(&Self, &ClipGraphBase, Box<ProjectDocument>) -> Option<ClipRefreshPrepared>,
    ) {
        // Dropped after unwinding out of prepare or a lock-owning method.
        // Even a clean unexpected exit must not leave the engine waiting.
        struct OnExit<'a>(&'a ClipRefreshChannel);
        impl Drop for OnExit<'_> {
            fn drop(&mut self) {
                if thread::panicking() || !self.0.retired() {
                    self.0.fail();
                }
            }
        }
        let _exit = OnExit(self);
        while let Some((base, document)) = self.take_next_job() {
            if document.document_id() != base.compiled.document {
                return;
            }
            if !self.current(document.revision()) {
                continue;
            }
            let Some(item) = prepare(self, &base, document) else {
                return;
            };
            self.publish_prepared(item);
        }
    }
}

/// Owns the single background preparation thread for a launcher session.
pub(super) struct ClipRefresher {
    channel: Arc<ClipRefreshChannel>,
}

impl ClipRefresher {
    pub(super) fn spawn(channel: Arc<ClipRefreshChannel>) -> std::io::Result<Self> {
        let worker_channel = channel.clone();
        thread::Builder::new()
            .name("blue-clip-refresh".into())
            .spawn(move || worker_channel.run(ClipRefreshChannel::prepare))?;
        Ok(Self { channel })
    }

    pub(super) fn check(&self) -> Result<(), &'static str> {
        self.channel.check()
    }

    #[cfg(test)]
    pub(super) fn fail(&self) {
        self.channel.fail();
    }

    pub(super) fn has_base(&self) -> bool {
        self.channel.has_base()
    }

    pub(super) fn requested(&self) -> u32 {
        self.channel.requested()
    }

    pub(super) fn enqueue(&self, document: &ProjectDocument) {
        self.channel.enqueue(document);
    }

    /// A powered session cannot send Park until its pending start has a run
    /// token. Cancel the unsent start while still allowing a sent one to park.
    pub(super) fn cancel_parked_launch(&self, id: u64) {
        self.channel.cancelled_start.store(id, Ordering::Release);
    }

    #[cfg(test)]
    pub(super) fn cancel(&self) {
        self.channel.cancel();
    }
}

impl Drop for ClipRefresher {
    fn drop(&mut self) {
        self.channel.cancel();
    }
}

/// Engine-thread owner of the currently applied clip instances and bindings.
/// Holds no history beyond the launchable clips and instances still retained
/// by Blue Engine.
pub(super) struct ClipGraphState {
    score_base: PreparedClipScore,
    next_instance_id: u64,
    active_instances: HashMap<u64, PreparedClip>,
    applied_clip_ids: HashMap<String, u64>,
    refusals: BTreeMap<String, String>,
    failed_batch: Option<(String, BTreeSet<String>)>,
    settled_revision: u32,
}

pub(super) struct CandidateRevision {
    pub(super) score: PreparedClipScore,
    pub(super) next_instance_id: u64,
    pub(super) active_instances: HashMap<u64, PreparedClip>,
    pub(super) applied_clip_ids: HashMap<String, u64>,
    pub(super) bindings: Vec<LauncherBinding>,
}

pub(super) struct BatchPlan {
    pub(super) candidate: Option<CandidateRevision>,
    pub(super) refusals: BTreeMap<String, String>,
    pub(super) over_limit: Option<String>,
}

impl ClipGraphState {
    pub(super) fn from_initial(initial: &PreparedClipScore) -> Self {
        let mut score_base = initial.clone();
        score_base.startup.csd_text.clear();
        score_base.startup.csd_text.shrink_to_fit();
        score_base.clips.clear();
        score_base.compiled_graph = None;
        let next_instance_id = initial
            .clips
            .iter()
            .map(|clip| clip.instance_id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let active_instances = initial
            .clips
            .iter()
            .cloned()
            .map(|clip| (clip.instance_id, clip))
            .collect();
        let applied_clip_ids = initial
            .clips
            .iter()
            .map(|clip| (clip.clip_id.clone(), clip.instance_id))
            .collect();
        Self {
            score_base,
            next_instance_id,
            active_instances,
            applied_clip_ids,
            refusals: BTreeMap::new(),
            failed_batch: None,
            settled_revision: initial.revision,
        }
    }

    pub(super) fn settled_revision(&self) -> u32 {
        self.settled_revision
    }

    /// Find a currently sounding instance of `clip_id`, even if its next-launch
    /// binding moved to a new instance ID after an edit or mode change.
    pub(super) fn sounding_instance_for(
        &self,
        clip_id: &str,
        state: &ClipSessionState,
    ) -> Option<(u32, u64)> {
        state.tracks.iter().find_map(|track| {
            let ClipSource::Clip(id) = track.source else {
                return None;
            };
            let clip = self.active_instances.get(&id)?;
            (clip.clip_id == clip_id).then_some((track.track_key, id))
        })
    }

    pub(super) fn clip_notice(&self) -> Option<String> {
        let messages: Vec<&str> = self
            .refusals
            .values()
            .map(String::as_str)
            .chain(
                self.failed_batch
                    .iter()
                    .map(|(message, _)| message.as_str()),
            )
            .collect();
        (!messages.is_empty()).then(|| messages.join(" "))
    }

    pub(super) fn launch_refusal(&self, id: &str) -> Option<&str> {
        self.refusals.get(id).map(String::as_str).or_else(|| {
            let (message, unchanged) = self.failed_batch.as_ref()?;
            (!unchanged.contains(id)).then_some(message.as_str())
        })
    }

    pub(super) fn waiting(&self) -> bool {
        !self.refusals.is_empty() || self.failed_batch.is_some()
    }

    pub(super) fn set_refusals(&mut self, refusals: BTreeMap<String, String>, revision: u32) {
        self.refusals = refusals;
        self.failed_batch = None;
        self.settled_revision = revision;
    }

    /// Unchanged clips still match the accepted graph after a failed publish.
    pub(super) fn record_publish_failure(
        &mut self,
        message: String,
        batch: ClipUpdateBatch,
        revision: u32,
    ) {
        self.failed_batch = Some((message, batch.unchanged_clip_ids));
        self.settled_revision = revision;
    }

    pub(super) fn commit(
        &mut self,
        candidate: CandidateRevision,
        refusals: BTreeMap<String, String>,
        revision: u32,
    ) -> Vec<LauncherBinding> {
        self.next_instance_id = candidate.next_instance_id;
        self.active_instances = candidate.active_instances;
        self.applied_clip_ids = candidate.applied_clip_ids;
        self.set_refusals(refusals, revision);
        candidate.bindings
    }

    /// Compute the next candidate clip graph without mutating `self`.
    /// Only returns `candidate: Some(...)` if the wire clip set actually changed
    /// and fits within negotiated engine limits.
    pub(super) fn plan_batch(
        &self,
        batch: &ClipUpdateBatch,
        engine_state: &ClipSessionState,
    ) -> BatchPlan {
        let mut active_instances = self.active_instances.clone();
        let mut applied_clip_ids = self.applied_clip_ids.clone();
        let mut next_instance_id = self.next_instance_id;
        let mut changed = false;

        let mut sounding_ids: HashSet<u64> = engine_state.retained_clips.iter().copied().collect();
        let mut active_loop_ids = HashSet::new();
        for track in &engine_state.tracks {
            if let ClipSource::Clip(id) = track.source {
                sounding_ids.insert(id);
                if self.active_instances.get(&id).is_some_and(|c| c.looping) {
                    active_loop_ids.insert(id);
                }
            }
            if let Some(pending) = track.pending
                && let ClipSource::Clip(id) = pending.source
            {
                sounding_ids.insert(id);
                if self.active_instances.get(&id).is_some_and(|c| c.looping) {
                    active_loop_ids.insert(id);
                }
            }
        }

        let mut edited_labels: Vec<String> = Vec::new();
        for update in &batch.updates {
            let mut touched_this_clip = false;
            // If a sounding or queued loop belongs to this clip (even if the
            // clip's next-launch binding moved to a new instance after a mode
            // change), refresh that loop's notes and length in place while
            // keeping its launch mode (`looping: true`).
            let existing_loop_ids: Vec<u64> = active_loop_ids
                .iter()
                .copied()
                .filter(|id| {
                    active_instances
                        .get(id)
                        .is_some_and(|c| c.clip_id == update.clip_id)
                })
                .collect();
            for loop_id in &existing_loop_ids {
                if let Some(existing) = active_instances.get_mut(loop_id)
                    && existing.track_key == update.track_key
                    && !same_cycle(existing, update)
                {
                    existing.length_beats = update.length_beats;
                    existing.events = update.events.clone();
                    // Keep the sounding loop's launch mode.
                    existing.looping = true;
                    changed = true;
                    touched_this_clip = true;
                }
            }

            if let Some(&bound_id) = applied_clip_ids.get(&update.clip_id) {
                let bound = active_instances.get(&bound_id).cloned();
                if let Some(existing) = bound {
                    if same_clip_content(&existing, update) {
                        // Nothing changed for the next launch.
                    } else if active_loop_ids.contains(&bound_id)
                        && update.looping
                        && existing.track_key == update.track_key
                    {
                        // Already updated in place above.
                    } else if active_loop_ids.contains(&bound_id) && !update.looping {
                        // Mode changed from loop to one-shot while playing:
                        // keep the sounding loop as looping (already updated)
                        // and allocate a new one-shot instance for the next launch.
                        let new_id = next_instance_id;
                        next_instance_id = next_instance_id.saturating_add(1);
                        active_instances.insert(new_id, prepared_clip(new_id, update));
                        applied_clip_ids.insert(update.clip_id.clone(), new_id);
                        changed = true;
                        touched_this_clip = true;
                    } else if sounding_ids.contains(&bound_id) {
                        // Sounding/queued one-shot (or ringing voice): leave
                        // the old instance immutable until the engine retires
                        // it, and allocate a new instance for the next launch.
                        let new_id = next_instance_id;
                        next_instance_id = next_instance_id.saturating_add(1);
                        active_instances.insert(new_id, prepared_clip(new_id, update));
                        applied_clip_ids.insert(update.clip_id.clone(), new_id);
                        changed = true;
                        touched_this_clip = true;
                    } else if existing.looping
                        && update.looping
                        && existing.track_key == update.track_key
                    {
                        // Idle loop: safe to update in place.
                        if let Some(slot) = active_instances.get_mut(&bound_id) {
                            slot.length_beats = update.length_beats;
                            slot.events = update.events.clone();
                        }
                        changed = true;
                        touched_this_clip = true;
                    } else {
                        // Idle one-shot, mode change, or track move: C++
                        // rejects mutating a one-shot instance ID, so replace
                        // it with a new instance ID and drop the old idle one.
                        let new_id = next_instance_id;
                        next_instance_id = next_instance_id.saturating_add(1);
                        active_instances.remove(&bound_id);
                        active_instances.insert(new_id, prepared_clip(new_id, update));
                        applied_clip_ids.insert(update.clip_id.clone(), new_id);
                        changed = true;
                        touched_this_clip = true;
                    }
                }
            } else {
                // Newly added clip since playback began.
                let new_id = next_instance_id;
                next_instance_id = next_instance_id.saturating_add(1);
                active_instances.insert(new_id, prepared_clip(new_id, update));
                applied_clip_ids.insert(update.clip_id.clone(), new_id);
                changed = true;
                touched_this_clip = true;
            }
            if touched_this_clip {
                edited_labels.push(update.clip_name.clone());
            }
        }

        // Removed clips cannot be launched again, but keep playing until stopped.
        let removed_ids: Vec<String> = applied_clip_ids
            .keys()
            .filter(|id| !batch.present_clip_ids.contains(*id))
            .cloned()
            .collect();
        for removed in removed_ids {
            applied_clip_ids.remove(&removed);
            changed = true;
        }

        // Drop any retired instance not referenced by a launch binding or the engine.
        let referenced_by_bindings: HashSet<u64> = applied_clip_ids.values().copied().collect();
        let before_len = active_instances.len();
        active_instances
            .retain(|id, _| referenced_by_bindings.contains(id) || sounding_ids.contains(id));
        if active_instances.len() != before_len {
            changed = true;
        }

        let mut refusals = BTreeMap::new();
        for refusal in &batch.refusals {
            refusals.insert(refusal.clip_id.clone(), refusal.reason.clone());
        }

        if !changed {
            return BatchPlan {
                candidate: None,
                refusals,
                over_limit: None,
            };
        }

        let mut clips: Vec<PreparedClip> = active_instances.values().cloned().collect();
        clips.sort_by_key(|clip| clip.instance_id);

        if let Some(limit_reason) = check_limits(&self.score_base, &clips, engine_state.limits) {
            let naming = if edited_labels.is_empty() {
                "Clip update".to_owned()
            } else {
                format!("Clip \"{}\"", edited_labels.join("\", \""))
            };
            let message = format!("{naming}: {limit_reason}");
            return BatchPlan {
                candidate: None,
                refusals,
                over_limit: Some(message),
            };
        }

        let mut bindings: Vec<LauncherBinding> = applied_clip_ids
            .iter()
            .filter_map(|(clip_id, &instance_id)| {
                let clip = active_instances.get(&instance_id)?;
                let mut retained: Vec<u64> = active_instances
                    .values()
                    .filter(|other| other.clip_id == *clip_id && other.instance_id != instance_id)
                    .map(|other| other.instance_id)
                    .collect();
                retained.sort_unstable();
                Some(LauncherBinding {
                    clip_id: clip_id.clone(),
                    track_key: clip.track_key,
                    instance_id,
                    retained_instances: retained.into(),
                })
            })
            .collect();
        bindings.sort_by_key(|a| a.instance_id);

        let mut score = self.score_base.clone();
        score.clips = clips;

        BatchPlan {
            candidate: Some(CandidateRevision {
                score,
                next_instance_id,
                active_instances,
                applied_clip_ids,
                bindings,
            }),
            refusals,
            over_limit: None,
        }
    }
}

fn prepared_clip(instance_id: u64, update: &PreparedClipUpdate) -> PreparedClip {
    PreparedClip {
        clip_id: update.clip_id.clone(),
        instance_id,
        track_key: update.track_key,
        length_beats: update.length_beats,
        looping: update.looping,
        events: update.events.clone(),
    }
}

fn same_events(a: &[PreparedClipEvent], b: &[PreparedClipEvent]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(left, right)| {
            left.start_beat == right.start_beat
                && left.end_beat == right.end_beat
                && left.pfields == right.pfields
        })
}

fn same_cycle(existing: &PreparedClip, update: &PreparedClipUpdate) -> bool {
    existing.length_beats == update.length_beats && same_events(&existing.events, &update.events)
}

fn same_clip_content(existing: &PreparedClip, update: &PreparedClipUpdate) -> bool {
    existing.track_key == update.track_key
        && existing.looping == update.looping
        && same_cycle(existing, update)
}

fn event_wire_bytes(event: &PreparedClipEvent) -> usize {
    8 + 8 + 8 + 1 + event.pfields.len() * 8
}

/// Exact wire-budget check matching `blue_host::engine::shared::wire::publish_clips_revision`.
pub(super) fn estimate_wire_bytes(score: &PreparedClipScore) -> usize {
    let has_grid = !score.grid.is_empty();
    let has_tracks = !score.tracks.is_empty();
    let mut bytes = 4 + 16 + 8 + 8 + 8 + 8 + 4 + 4 + 8 + 8 + 1;
    bytes += score.events.iter().map(event_wire_bytes).sum::<usize>();
    bytes += 2; // automation count
    if has_tracks {
        bytes += 1; // flags
        bytes += 1; // default launch entry
        bytes += 2; // clip count
        for clip in &score.clips {
            bytes += 8 + 8 + 1 + 4 + if has_grid { 8 } else { 0 } + 4;
            bytes += clip.events.iter().map(event_wire_bytes).sum::<usize>();
        }
        if has_grid {
            bytes += 2 + score.grid.len() * 16;
        }
    }
    bytes += 2 + score.tracks.len() * 4;
    bytes += score.events.len() * 8;
    bytes += 2; // prepared audio readers
    bytes
}

fn check_limits(
    score_base: &PreparedClipScore,
    clips: &[PreparedClip],
    limits: ClipLimits,
) -> Option<&'static str> {
    let event_count = score_base
        .events
        .len()
        .saturating_add(clips.iter().map(|clip| clip.events.len()).sum::<usize>());
    if event_count > MAX_ENGINE_EVENTS || event_count > limits.events {
        return Some(
            "exceeds the engine event limit. The last version keeps playing until the next Play.",
        );
    }
    if clips.len() > limits.clips {
        return Some(
            "exceeds the engine clip limit. The last version keeps playing until the next Play.",
        );
    }
    let mut check_score = score_base.clone();
    check_score.clips = clips.to_vec();
    let wire_bytes = estimate_wire_bytes(&check_score);
    if wire_bytes > limits.bytes || wire_bytes > MAX_WIRE_BYTES {
        return Some(
            "exceeds the engine byte limit. The last version keeps playing until the next Play.",
        );
    }
    None
}

#[cfg(test)]
mod tests;
