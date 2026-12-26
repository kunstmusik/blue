//! One sequential session per open Libraries pane. Only a background task
//! creates, calls, or drops the storage client.
use blue_host::libraries::{
    BrowsePage, Client, Error, ItemPayload, LibraryType, Node, NodeKind, Profile, SearchPage,
    Snapshot,
};
use gpui_kit::{BackgroundExecutor, Task};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

use super::Preview;

pub(super) const PAGE_SIZE: u32 = 50;
pub(super) const TYPES: [LibraryType; 4] = [
    LibraryType::Instrument,
    LibraryType::Udo,
    LibraryType::SoundObject,
    LibraryType::Effect,
];

#[derive(Clone)]
pub(in crate::workbench) enum Source {
    #[cfg(not(test))]
    User,
    #[cfg(test)]
    Disposable {
        profile: Profile,
        share_origin: Option<String>,
    },
}

impl Source {
    pub(in crate::workbench) fn open(&self, cancelled: Arc<AtomicBool>) -> Result<Client, Error> {
        match self {
            #[cfg(not(test))]
            Source::User => {
                Client::open(&Profile::electron()?, cancelled).map(|(client, _)| client)
            }
            #[cfg(test)]
            Source::Disposable {
                profile,
                share_origin,
            } => {
                let (mut client, _) = Client::open(profile, cancelled)?;
                if let Some(origin) = share_origin {
                    client.set_loopback_share_origin(origin)?;
                }
                Ok(client)
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum Job {
    Roots,
    Children {
        parent: String,
        offset: u32,
    },
    Search {
        query: String,
        filter: Option<LibraryType>,
        offset: u32,
    },
    Preview {
        node_id: String,
        node_revision: u64,
        target: u64,
        breadcrumb: Vec<String>,
    },
}

pub(super) enum Data {
    Roots(Vec<Node>),
    Children(BrowsePage),
    Search(SearchPage),
    Preview(Box<Preview>),
}

pub(super) enum Outcome {
    Read { snapshot: Snapshot, data: Data },
    Changed,
    Failed(String),
}

pub(super) struct Worker {
    executor: BackgroundExecutor,
    source: Source,
    cancelled: Arc<AtomicBool>,
    #[cfg(test)]
    pub(super) gate: Option<super::ReplyGate>,
    client: Arc<Mutex<Option<Client>>>,
}

impl Worker {
    pub(super) fn new(executor: BackgroundExecutor, source: Source) -> Self {
        Self {
            executor,
            source,
            cancelled: Arc::default(),
            #[cfg(test)]
            gate: None,
            client: Arc::default(),
        }
    }

    #[cfg(test)]
    pub(super) fn observe(&self) -> (std::sync::Weak<Mutex<Option<Client>>>, Arc<AtomicBool>) {
        (Arc::downgrade(&self.client), self.cancelled.clone())
    }

    pub(super) fn run(&self, job: Job, expected: Option<u64>) -> Task<Outcome> {
        let client = Arc::clone(&self.client);
        let source = self.source.clone();
        let cancelled = Arc::clone(&self.cancelled);
        self.executor.spawn(async move {
            let Ok(mut slot) = client.lock() else {
                return Outcome::Failed("Library worker is unavailable.".into());
            };
            if cancelled.load(Ordering::Acquire) {
                return Outcome::Failed("Library request was cancelled.".into());
            }
            let result = (|| {
                if slot.is_none() {
                    *slot = Some(source.open(cancelled)?);
                }
                read(slot.as_mut().ok_or(Error::Closed)?, job, expected)
            })();
            match result {
                Ok(outcome) => outcome,
                Err(error) => {
                    slot.take();
                    Outcome::Failed(error.to_string())
                }
            }
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Release);
        let client = Arc::clone(&self.client);
        self.executor
            .spawn(async move {
                if let Ok(mut slot) = client.lock() {
                    slot.take();
                }
            })
            .detach();
    }
}

fn read(client: &mut Client, job: Job, expected: Option<u64>) -> Result<Outcome, Error> {
    let before = client.get_snapshot()?;
    if expected.is_some_and(|revision| before.content_revision != revision) {
        return Ok(Outcome::Changed);
    }
    let data = match job {
        Job::Roots => {
            let nodes = TYPES
                .into_iter()
                .map(|kind| client.get_root(kind))
                .collect::<Result<Vec<_>, _>>()?;
            Data::Roots(nodes)
        }
        Job::Children { parent, offset } => {
            Data::Children(client.list_children_page(&parent, offset, PAGE_SIZE)?)
        }
        Job::Search {
            query,
            filter,
            offset,
        } => Data::Search(client.search_items(&query, filter, offset, PAGE_SIZE)?),
        Job::Preview {
            node_id,
            node_revision,
            breadcrumb,
            ..
        } => {
            let node = client.get_node(&node_id)?;
            if node.id != node_id
                || node.node_kind != NodeKind::Item
                || node.revision != node_revision
            {
                return Ok(Outcome::Changed);
            }
            let payload: ItemPayload = client.get_item_payload(&node_id)?;
            if payload.node_id != node_id {
                return Err(Error::Rejected(
                    "reply does not match the selected library item".into(),
                ));
            }
            Data::Preview(Box::new(Preview {
                node,
                payload,
                breadcrumb,
            }))
        }
    };
    let snapshot = client.get_snapshot()?;
    if before.content_revision != snapshot.content_revision {
        return Ok(Outcome::Changed);
    }
    Ok(Outcome::Read { snapshot, data })
}
