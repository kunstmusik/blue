//! Bounded snapshots for panel and window layouts. Each store owns its
//! own writer and supplies its fixed destinations in snapshot order.
use crate::{
    atomic_file,
    preference_warnings::{Preference, Reporter},
};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, LockResult, Mutex, MutexGuard},
    thread::{self, JoinHandle},
};

pub(crate) const MAX_FILE_BYTES: usize = 256 * 1024;

/// A rejected file remains untouched by automatic saves until Reset Windows.
/// Reopening a workspace in this session must not repeat the same notice.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Restore {
    #[default]
    Ready,
    Rejected,
    Reported,
}

impl Restore {
    pub(crate) fn reject(&mut self) {
        if *self == Self::Ready {
            *self = Self::Rejected;
        }
    }

    pub(crate) fn take_warning(&mut self) -> bool {
        if *self != Self::Rejected {
            return false;
        }
        *self = Self::Reported;
        true
    }
}

pub(crate) fn read(path: &Path, limit_message: &'static str) -> io::Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular layout file",
        ));
    }
    if metadata.len() > MAX_FILE_BYTES as u64 {
        return Err(too_large(limit_message));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(too_large(limit_message));
    }
    Ok(bytes)
}

fn too_large(limit_message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, limit_message)
}

fn replace(directory: &Path, filename: &str, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    let path = directory.join(filename);
    atomic_file::stage(&path, |file| file.write_all(bytes))?.persist(path)?;
    Ok(())
}

#[derive(Default)]
struct Queue<const N: usize> {
    state: Mutex<Pending<N>>,
    ready: Condvar,
}

struct Pending<const N: usize> {
    layouts: [Option<Arc<[u8]>>; N],
    closed: bool,
    #[cfg(test)]
    writing: bool,
}

impl<const N: usize> Default for Pending<N> {
    fn default() -> Self {
        Self {
            layouts: [const { None }; N],
            closed: false,
            #[cfg(test)]
            writing: false,
        }
    }
}

impl<const N: usize> Pending<N> {
    fn is_empty(&self) -> bool {
        self.layouts.iter().all(Option::is_none)
    }
}

impl<const N: usize> Queue<N> {
    fn wait_while(
        &self,
        predicate: impl FnMut(&mut Pending<N>) -> bool,
    ) -> LockResult<MutexGuard<'_, Pending<N>>> {
        self.ready.wait_while(self.state.lock()?, predicate)
    }

    fn save(&self, slot: usize, bytes: Arc<[u8]>) -> bool {
        let accepted = if let Ok(mut pending) = self.state.lock()
            && !pending.closed
            && let Some(snapshot) = pending.layouts.get_mut(slot)
        {
            *snapshot = Some(bytes);
            true
        } else {
            false
        };
        self.ready.notify_all();
        accepted
    }

    fn close(&self) {
        if let Ok(mut pending) = self.state.lock() {
            pending.closed = true;
        }
        // A worker asleep when the mutex was poisoned still needs to wake.
        self.ready.notify_all();
    }

    #[cfg(test)]
    fn flush(&self) {
        drop(self.wait_while(|pending| pending.writing || !pending.is_empty()));
    }
}

pub(crate) struct Writer<const N: usize> {
    queue: Arc<Queue<N>>,
    thread: Option<JoinHandle<()>>,
}

impl<const N: usize> Writer<N> {
    pub(crate) fn start(
        name: &'static str,
        directory: PathBuf,
        reporter: Reporter,
        destinations: [(&'static str, Preference); N],
    ) -> io::Result<Self> {
        let queue = Arc::new(Queue::default());
        let pending = queue.clone();
        let thread = thread::Builder::new().name(name.into()).spawn(move || {
            run(&pending, name, |slot, bytes| {
                let (filename, preference) = destinations[slot];
                reporter.published(preference, replace(&directory, filename, bytes).is_ok());
            });
        })?;
        Ok(Self {
            queue,
            thread: Some(thread),
        })
    }

    pub(crate) fn save(&self, slot: usize, bytes: Arc<[u8]>) -> bool {
        self.queue.save(slot, bytes)
    }

    #[cfg(test)]
    pub(crate) fn flush(&self) {
        self.queue.flush();
    }

    pub(crate) fn stop(&mut self) -> Option<JoinHandle<()>> {
        let thread = self.thread.take()?;
        self.queue.close();
        Some(thread)
    }
}

impl<const N: usize> Drop for Writer<N> {
    fn drop(&mut self) {
        // Normal application quit joins the worker. If the application is
        // discarded without that hook, still wake the worker to drain and exit.
        drop(self.stop());
    }
}

fn run<const N: usize>(queue: &Queue<N>, name: &str, mut write: impl FnMut(usize, &[u8])) {
    loop {
        let Ok(mut pending) = queue.wait_while(|pending| !pending.closed && pending.is_empty())
        else {
            // Stop disk publication rather than trust partially updated layouts.
            eprintln!("{name} writer stopped: layout queue poisoned");
            return;
        };
        if pending.is_empty() {
            return;
        }
        // One writer per store publishes each batch before reading the next.
        // New saves replace at most one pending snapshot per profile.
        let layouts = std::mem::replace(&mut pending.layouts, [const { None }; N]);
        #[cfg(test)]
        {
            pending.writing = true;
        }
        drop(pending);
        for (slot, bytes) in layouts.into_iter().enumerate() {
            if let Some(bytes) = bytes {
                write(slot, &bytes);
            }
        }
        #[cfg(test)]
        {
            if let Ok(mut pending) = queue.state.lock() {
                pending.writing = false;
            }
            queue.ready.notify_all();
        }
    }
}

#[cfg(test)]
mod tests;
