//! Serialize helper requests across modal lifetimes. Confirmed writes keep
//! their place in the queue when a frame closes.
use super::{super::worker::Source, Uncertain};
use blue_host::libraries::{
    Client, Error, LibraryType, Node, Profile, Runtime, ShareError, ShareRequest, ShareResponse,
};
use gpui_kit::*;
use std::{
    collections::{HashMap, VecDeque},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const TIMEOUT: Duration = Duration::from_secs(35);

pub(super) enum Job {
    Share(ShareRequest),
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
            Self::Unopened
                | Self::Host(
                    Error::Io(_)
                        | Error::Closed
                        | Error::Protocol(_)
                        | Error::Timeout
                        | Error::UnconfirmedMutation { .. }
                )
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
type Complete = Box<dyn FnOnce(Result, &mut App)>;

struct Pending {
    job: Job,
    current: Box<dyn FnOnce(&App) -> bool>,
    complete: Complete,
}

pub(super) struct Worker {
    source: Source,
    slot: Arc<Mutex<Option<Client>>>,
    cancelled: Arc<AtomicBool>,
    background: BackgroundExecutor,
    waiting: VecDeque<Pending>,
    running: bool,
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
            let slot = self.slot.clone();
            let source = self.source.clone();
            let cancelled = self.cancelled.clone();
            let task = self.background.spawn(async move {
                let mut slot = slot.lock().map_err(|_| Failure::Host(Error::Closed))?;
                if cancelled.load(Ordering::Acquire) {
                    return Err(Failure::Host(Error::Cancelled));
                }
                if slot.is_none() && matches!(job, Job::Share(ShareRequest::Close)) {
                    return Ok(Reply::Share(ShareResponse::Closed));
                }
                if slot.is_none() {
                    if !matches!(job, Job::Share(ShareRequest::Open)) {
                        return Err(Failure::Unopened);
                    }
                    let (runtime, profile) = profile(source).map_err(Failure::Host)?;
                    *slot = Some(
                        Client::open(&runtime, &profile, TIMEOUT, cancelled)
                            .map_err(Failure::Host)?
                            .0,
                    );
                }
                let result = run(slot.as_mut().ok_or(Failure::Host(Error::Closed))?, job);
                if result.as_ref().is_err_and(Failure::disconnected) {
                    slot.take();
                }
                result
            });
            cx.spawn(async move |worker, cx| {
                let result = task.await;
                cx.update(|cx| {
                    complete(result, cx);
                    _ = worker.update(cx, |worker, cx| {
                        worker.running = false;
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
    pub(super) fn hold_for_test(&mut self) {
        self.running = true;
    }

    pub(super) fn take_ready_for_test(&mut self, cx: &App) -> Vec<Job> {
        self.waiting
            .drain(..)
            .filter_map(|pending| (pending.current)(cx).then_some(pending.job))
            .collect()
    }
}

fn profile(source: Source) -> std::result::Result<(Runtime, Profile), Error> {
    match source {
        #[cfg(not(test))]
        Source::User => Ok((Runtime::discover()?, Profile::electron()?)),
        #[cfg(test)]
        Source::Disposable { runtime, profile } => Ok((runtime, profile)),
    }
}

fn run(client: &mut Client, job: Job) -> Result {
    match job {
        Job::Share(request) => client
            .share(request)
            .map_err(Failure::Host)?
            .map(Reply::Share)
            .map_err(Failure::Remote),
        Job::Root(kind) => client
            .get_root(kind)
            .map(Reply::Root)
            .map_err(Failure::Host),
        Job::Children(parent) => client
            .list_children(&parent)
            .map(Reply::Children)
            .map_err(Failure::Host),
    }
}

pub(super) fn same_profile(first: &Source, second: &Source) -> bool {
    match (first, second) {
        #[cfg(not(test))]
        (Source::User, Source::User) => true,
        #[cfg(test)]
        (
            Source::Disposable {
                runtime: a,
                profile: b,
            },
            Source::Disposable {
                runtime: c,
                profile: d,
            },
        ) => {
            a.node == c.node
                && a.helper == c.helper
                && b.database == d.database
                && b.state == d.state
                && b.legacy == d.legacy
        }
    }
}
