//! Serialize Blue Share requests across modal lifetimes. Confirmed writes keep
//! their place in the queue when a frame closes.
use super::{super::worker::Source, Uncertain};
use blue_host::libraries::{
    Client, Error, LibraryType, Node, ShareError, ShareRequest, ShareResponse,
};
use gpui_kit::*;
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

pub(super) enum Job {
    Share(ShareRequest),
    SignIn {
        owner: EntityId,
        email: String,
        password: String,
    },
    RetireLogin,
    Root(LibraryType),
    Children(String),
}

pub(super) enum Reply {
    Share(ShareResponse),
    Root(Node),
    Children(Vec<Node>),
}

pub(super) enum Failure {
    Host(Error),
    Remote(ShareError),
    Unexpected,
    Unopened,
}

impl Failure {
    pub(super) fn disconnected(&self) -> bool {
        matches!(
            self,
            Self::Unopened | Self::Host(Error::Io(_) | Error::Closed)
        )
    }

    pub(super) fn message(&self) -> String {
        match self {
            Self::Host(error) => error.to_string(),
            Self::Remote(error) => error.message.clone(),
            Self::Unexpected => "Blue Share returned an unexpected reply.".into(),
            Self::Unopened => "Reconnect to Blue Share before trying again.".into(),
        }
    }
}

pub(super) type Result = std::result::Result<Reply, Failure>;
pub(super) type Complete = Box<dyn FnOnce(Result, &mut App)>;

struct Pending {
    job: Job,
    current: Box<dyn FnOnce(&App) -> bool>,
    complete: Complete,
}

pub(super) struct Worker {
    pub(super) source: Source,
    slot: Arc<Mutex<Option<Client>>>,
    cancelled: Arc<AtomicBool>,
    background: BackgroundExecutor,
    waiting: VecDeque<Pending>,
    running: bool,
    #[cfg(test)]
    pub(super) gate: Option<super::super::ReplyGate>,
    #[cfg(test)]
    pub(super) socket_gate: Option<super::super::ReplyGate>,
    active_sign_in: Option<EntityId>,
    pub(super) uncertain: HashMap<String, Uncertain>,
}

impl Worker {
    pub(super) fn new(source: Source, background: BackgroundExecutor) -> Self {
        Self {
            source,
            slot: Arc::default(),
            cancelled: Arc::default(),
            background,
            waiting: VecDeque::new(),
            running: false,
            #[cfg(test)]
            gate: None,
            #[cfg(test)]
            socket_gate: None,
            active_sign_in: None,
            uncertain: HashMap::new(),
        }
    }

    pub(super) fn submit(
        &mut self,
        job: Job,
        current: impl FnOnce(&App) -> bool + 'static,
        complete: impl FnOnce(Result, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.waiting.push_back(Pending {
            job,
            current: Box::new(current),
            complete: Box::new(complete),
        });
        let worker = cx.weak_entity();
        cx.defer(move |cx| {
            _ = worker.update(cx, Worker::advance);
        });
    }

    pub(super) fn close_dialog(&mut self, owner: EntityId, cx: &mut Context<Self>) {
        self.waiting.retain(|pending| {
            !matches!(pending.job, Job::SignIn { owner: current, .. } if current == owner)
        });
        self.retire_sign_in(owner);
        self.submit(Job::Share(ShareRequest::Close), |_| true, |_, _| {}, cx);
    }

    pub(super) fn retire_sign_in(&mut self, owner: EntityId) {
        if self.active_sign_in != Some(owner) {
            return;
        }
        self.active_sign_in = None;
        // The running login may complete before teardown. Dispose of its
        // client before the next queued Open, without a remote sign-out or
        // loss of the worker's record of uncertain mutations.
        self.waiting.push_front(Pending {
            job: Job::RetireLogin,
            current: Box::new(|_| true),
            complete: Box::new(|_, _| {}),
        });
    }

    fn advance(&mut self, cx: &mut Context<Self>) {
        if self.running {
            return;
        }
        while let Some(Pending {
            job,
            current,
            complete,
        }) = self.waiting.pop_front()
        {
            if !current(cx) {
                continue;
            }
            self.running = true;
            self.active_sign_in = match &job {
                Job::SignIn { owner, .. } => Some(*owner),
                _ => None,
            };
            let slot = self.slot.clone();
            let source = self.source.clone();
            let cancelled = self.cancelled.clone();
            let execute = move || {
                let mut slot = slot.lock().map_err(|_| Failure::Host(Error::Closed))?;
                if cancelled.load(Ordering::Acquire) {
                    return Err(Failure::Host(Error::Cancelled));
                }
                if matches!(job, Job::RetireLogin) {
                    slot.take();
                    return Ok(Reply::Share(ShareResponse::Closed));
                }
                if slot.is_none() && matches!(job, Job::Share(ShareRequest::Close)) {
                    return Ok(Reply::Share(ShareResponse::Closed));
                }
                if slot.is_none() {
                    if !matches!(job, Job::Share(ShareRequest::Open)) {
                        return Err(Failure::Unopened);
                    }
                    *slot = Some(source.open(cancelled).map_err(Failure::Host)?);
                }
                let signing_out = matches!(job, Job::Share(ShareRequest::SignOut));
                let result = run(slot.as_mut().ok_or(Failure::Host(Error::Closed))?, job);
                if result.as_ref().is_err_and(Failure::disconnected)
                    || signing_out
                        && !matches!(result, Ok(Reply::Share(ShareResponse::SignedOut { .. })))
                {
                    slot.take();
                }
                result
            };
            #[cfg(not(test))]
            let task = self.background.spawn(async move { execute() });
            #[cfg(test)]
            let task = if let Some(gate) = self.socket_gate.take() {
                // GPUI's deterministic test dispatcher also runs background
                // tasks. Only this blocked request needs its own OS thread.
                let request = std::thread::spawn(execute);
                cx.spawn(async move |_, _| {
                    gate.wait().await;
                    request.join().unwrap()
                })
            } else {
                self.background.spawn(async move { execute() })
            };
            #[cfg(test)]
            let gate = self.gate.take();
            cx.spawn(async move |worker, cx| {
                let result = task.await;
                #[cfg(test)]
                if let Some(gate) = gate {
                    gate.wait().await;
                }
                cx.update(|cx| {
                    complete(result, cx);
                    _ = worker.update(cx, |worker, cx| {
                        worker.running = false;
                        worker.active_sign_in = None;
                        worker.advance(cx);
                    });
                });
            })
            .detach();
            return;
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        let slot = self.slot.clone();
        self.background
            .spawn(async move {
                if let Ok(mut slot) = slot.lock() {
                    slot.take();
                }
            })
            .detach();
    }
}

#[cfg(test)]
impl Worker {
    pub(super) fn lease_slot(&self) -> std::sync::Weak<Mutex<Option<Client>>> {
        Arc::downgrade(&self.slot)
    }

    pub(super) fn outstanding(&self) -> usize {
        self.waiting.len() + usize::from(self.running)
    }

    pub(super) fn hold_for_test(&mut self) {
        self.running = true;
    }

    pub(super) fn hold_sign_in_for_test(&mut self, owner: EntityId) {
        self.hold_for_test();
        self.active_sign_in = Some(owner);
    }

    pub(super) fn take_dispatched_for_test(&mut self, cx: &App) -> Option<(Job, Complete)> {
        while let Some(pending) = self.waiting.pop_front() {
            if (pending.current)(cx) {
                return Some((pending.job, pending.complete));
            }
        }
        None
    }

    pub(super) fn take_ready_for_test(&mut self, cx: &App) -> Vec<Job> {
        self.waiting
            .drain(..)
            .filter_map(|pending| (pending.current)(cx).then_some(pending.job))
            .collect()
    }
}

fn run(client: &mut Client, job: Job) -> Result {
    let request = match job {
        Job::Share(request) => request,
        Job::SignIn {
            email, password, ..
        } => ShareRequest::SignIn { email, password },
        Job::Root(kind) => {
            return client
                .get_root(kind)
                .map(Reply::Root)
                .map_err(Failure::Host);
        }
        Job::Children(parent) => {
            return client
                .list_children(&parent)
                .map(Reply::Children)
                .map_err(Failure::Host);
        }
        Job::RetireLogin => unreachable!("client retirement is handled before dispatch"),
    };
    client
        .share(request)
        .map_err(Failure::Host)?
        .map(Reply::Share)
        .map_err(Failure::Remote)
}

pub(super) fn same_profile(first: &Source, second: &Source) -> bool {
    match (first, second) {
        #[cfg(not(test))]
        (Source::User, Source::User) => true,
        #[cfg(test)]
        (
            Source::Disposable {
                profile: a,
                share_origin: oa,
            },
            Source::Disposable {
                profile: b,
                share_origin: ob,
            },
        ) => a.database == b.database && a.state == b.state && a.legacy == b.legacy && oa == ob,
    }
}
