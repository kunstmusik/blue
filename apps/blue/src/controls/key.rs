//! The MCP access key lives only in the operating system's credential store.
//! GPUI reaches it away from the interface thread.
use super::Service;
use crate::settings::{self, SavedKey};
use blue_host::mcp;
use gpui_kit::{App, AsyncApp, Global, Task};

const URL: &str = "org.kunstmusik.blue.mcp";
const USER: &str = "access-key";

/// Failures carry no text, so that nothing about the key reaches a log.
pub(crate) trait Store {
    fn read(&self, cx: &App) -> Task<Result<Option<Vec<u8>>, ()>>;
    fn write(&self, key: &str, cx: &App) -> Task<Result<(), ()>>;
    fn delete(&self, cx: &App) -> Task<Result<(), ()>>;
    /// A new random key. It is here so that tests can make this fail.
    fn new_key(&self) -> Result<String, String> {
        mcp::new_credential()
    }
}

struct System;

impl Store for System {
    fn read(&self, cx: &App) -> Task<Result<Option<Vec<u8>>, ()>> {
        let read = cx.read_credentials(URL);
        cx.background_executor().spawn(async move {
            let found = read.await.map_err(|_| ())?;
            Ok(found.map(|(_, key)| key))
        })
    }

    fn write(&self, key: &str, cx: &App) -> Task<Result<(), ()>> {
        let write = cx.write_credentials(URL, USER, key.as_bytes());
        cx.background_executor()
            .spawn(async move { write.await.map_err(|_| ()) })
    }

    fn delete(&self, cx: &App) -> Task<Result<(), ()>> {
        let delete = cx.delete_credentials(URL);
        cx.background_executor()
            .spawn(async move { delete.await.map_err(|_| ()) })
    }
}

/// Tests put a fake store here.
pub(crate) struct Keys(pub std::rc::Rc<dyn Store>);
impl Global for Keys {}

fn store(cx: &mut App) -> std::rc::Rc<dyn Store> {
    if !cx.has_global::<Keys>() {
        cx.set_global(Keys(std::rc::Rc::new(System)));
    }
    cx.global::<Keys>().0.clone()
}

pub(super) enum Provision {
    Ready {
        key: String,
        /// False means that the key is lost when Blue quits.
        saved: bool,
    },
    /// A saved key exists and cannot be read. It is left alone.
    Locked,
    Unavailable(String),
}

/// Read the saved key, or save one when there is none: `session`, the key that
/// could not be saved before, or else a new one.
pub(super) async fn provision(session: Option<String>, cx: &mut AsyncApp) -> Provision {
    let (store, state) = cx.update(|cx| (store(cx), settings::current(cx).mcp.key));
    if state != SavedKey::Revoked {
        match cx.update(|cx| store.read(cx)).await {
            Ok(Some(bytes)) => {
                return match String::from_utf8(bytes) {
                    Ok(key) if mcp::valid_credential(&key) => {
                        remember(SavedKey::Saved, cx);
                        Provision::Ready { key, saved: true }
                    }
                    _ => Provision::Locked,
                };
            }
            Ok(None) => {}
            // With no earlier save, a failure means that there is no store.
            Err(()) if state == SavedKey::None => {
                return create(store, false, session, cx).await;
            }
            Err(()) => return Provision::Locked,
        }
    }
    create(store, true, session, cx).await
}

/// Forget the old key for good, then make a new one.
pub(super) async fn replace(cx: &mut AsyncApp) -> (Provision, bool) {
    // Saved before the store is touched: a restart must not revive the old key.
    let marked = cx.update(|cx| {
        let store = store(cx);
        let marked = settings::save_control(|all| all.mcp.key = SavedKey::Revoked, cx).is_ok();
        (store, marked)
    });
    let (store, marked) = marked;
    let deleted = cx.update(|cx| store.delete(cx)).await.is_ok();
    let next = create(store, true, None, cx).await;
    let saved = matches!(next, Provision::Ready { saved: true, .. });
    // Whether the old key can come back after a restart.
    (next, !(marked || deleted || saved))
}

async fn create(
    store: std::rc::Rc<dyn Store>,
    write: bool,
    session: Option<String>,
    cx: &mut AsyncApp,
) -> Provision {
    let key = match session.map_or_else(|| store.new_key(), Ok) {
        Ok(key) => key,
        Err(error) => return Provision::Unavailable(error),
    };
    let saved = write && cx.update(|cx| store.write(&key, cx)).await.is_ok();
    if saved {
        remember(SavedKey::Saved, cx);
    }
    Provision::Ready { key, saved }
}

fn remember(state: SavedKey, cx: &mut AsyncApp) {
    // The key stays usable when this note cannot be saved.
    cx.update(|cx| {
        if let Err(error) = settings::save_control(|all| all.mcp.key = state, cx) {
            super::report(Service::Mcp, error, cx);
        }
    });
}

/// A credential store held in memory, so that no test reaches the real one.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct FakeStore {
    pub value: std::cell::RefCell<Option<Vec<u8>>>,
    /// Reading fails, as for a locked store.
    pub locked: std::cell::Cell<bool>,
    /// Writing and deleting fail.
    pub read_only: std::cell::Cell<bool>,
    pub reads: std::cell::Cell<usize>,
    pub no_keys: std::cell::Cell<bool>,
}

#[cfg(test)]
impl Store for FakeStore {
    fn new_key(&self) -> Result<String, String> {
        if self.no_keys.get() {
            return Err("No random source.".into());
        }
        mcp::new_credential()
    }

    fn read(&self, _: &App) -> Task<Result<Option<Vec<u8>>, ()>> {
        self.reads.set(self.reads.get() + 1);
        Task::ready(if self.locked.get() {
            Err(())
        } else {
            Ok(self.value.borrow().clone())
        })
    }

    fn write(&self, key: &str, _: &App) -> Task<Result<(), ()>> {
        if self.read_only.get() || self.locked.get() {
            return Task::ready(Err(()));
        }
        *self.value.borrow_mut() = Some(key.as_bytes().to_vec());
        Task::ready(Ok(()))
    }

    fn delete(&self, _: &App) -> Task<Result<(), ()>> {
        if self.read_only.get() || self.locked.get() {
            return Task::ready(Err(()));
        }
        *self.value.borrow_mut() = None;
        Task::ready(Ok(()))
    }
}
