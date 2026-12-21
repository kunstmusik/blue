//! The worker is the only producer of native input. Releasing a press
//! never waits for a free request slot and never needs the current target.
use super::{Log, next_run};
use blue_host::engine::{
    DeliveryError, EngineSession, ManagedInputDisposition, ManagedInputField as Field,
    ManagedInputNote,
};
use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

const PENDING: usize = 64;

#[derive(Clone, Debug, Default)]
pub(crate) struct Port(Arc<Mutex<Queue>>, Option<u64>);

#[derive(Debug, Default)]
struct Queue {
    document: Option<(String, u32)>,
    epoch: u64,
    accepting: bool,
    panic: bool,
    jobs: Vec<Job>,
}

#[derive(Debug)]
struct Job {
    epoch: u64,
    owner: u64,
    held: Option<Arc<AtomicBool>>,
    notes: Vec<ManagedInputNote>,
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
        port.bind(document);
        port
    }

    pub(crate) fn bind(&self, document: &blue_data::project::ProjectDocument) {
        if let Ok(mut q) = self.0.lock() {
            q.document = Some((document.document_id().to_owned(), document.revision()));
            q.epoch = q.epoch.wrapping_add(1);
            q.jobs.clear();
        }
    }

    pub(crate) fn trigger(&self, batch: blue_data::project::BlueLiveBatch) -> Result<(), String> {
        let notes = batch
            .notes
            .into_iter()
            .map(|note| ManagedInputNote {
                instrument: Field::Number(note.instrument),
                onset_seconds: note.onset_seconds,
                duration_seconds: note.duration_seconds,
                pfields: note.pfields.into_iter().map(Field::Number).collect(),
            })
            .collect();
        self.enqueue(notes, None, Some((batch.document, batch.revision)))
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

    pub(crate) fn ready(&self) -> bool {
        self.0.lock().is_ok_and(|queue| self.accepts(&queue))
    }

    pub(crate) fn press(&self, target: u32, pitch: f64, velocity: f64) -> Result<Press, String> {
        let note = ManagedInputNote {
            instrument: Field::Number(f64::from(target)),
            onset_seconds: 0.,
            duration_seconds: -1.,
            pfields: vec![Field::Number(pitch), Field::Number(velocity)],
        };
        self.press_notes(vec![note])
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
        if queue.jobs.len() >= PENDING {
            return Err("Too many pending notes.".into());
        }
        let epoch = queue.epoch;
        queue.jobs.push(Job {
            epoch,
            owner: next_run(),
            held,
            notes,
        });
        Ok(())
    }

    fn current_job(&self, job: &Job) -> bool {
        self.0
            .lock()
            .is_ok_and(|q| self.accepts(&q) && q.epoch == job.epoch)
    }

    pub(crate) fn all_notes_off(&self) {
        if let Ok(mut queue) = self.0.lock() {
            queue.jobs.clear();
            queue.epoch = queue.epoch.wrapping_add(1);
            queue.panic = true;
        }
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
        if let Ok(mut queue) = port.0.lock() {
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
                if !queue.accepting || queue.panic || !queue.jobs.is_empty() {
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
        Ok(())
    }
}

impl Drop for Performer {
    fn drop(&mut self) {
        if let Ok(mut q) = self.port.0.lock() {
            q.accepting = false;
            q.jobs.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
}
