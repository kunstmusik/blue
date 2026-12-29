//! App-owned layout preferences. The caller owns the versioned envelope and
//! validates its meaning. Storage bounds the bytes and publishes whole files.
use crate::{
    atomic_file,
    preference_warnings::{Preference, Reporter},
};
use gpui_kit::{App, Global};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, LockResult, Mutex, MutexGuard},
    thread::{self, JoinHandle},
};

const MAX_FILE_BYTES: usize = 256 * 1024;
type Snapshots = [Option<Arc<[u8]>>; 3];

#[derive(Clone, Copy)]
enum Profile {
    Project,
    Preview,
    Source,
}

impl Profile {
    const ALL: [Self; 3] = [Self::Project, Self::Preview, Self::Source];

    fn parse(profile: &str) -> Option<Self> {
        match profile {
            "project" => Some(Self::Project),
            "preview" => Some(Self::Preview),
            "source" => Some(Self::Source),
            _ => None,
        }
    }

    fn preference(self) -> Preference {
        match self {
            Self::Project => Preference::Project,
            Self::Preview => Preference::Preview,
            Self::Source => Preference::Source,
        }
    }

    fn filename(self) -> &'static str {
        match self {
            Self::Project => "workbench-project.json",
            Self::Preview => "workbench-preview.json",
            Self::Source => "workbench-source.json",
        }
    }
}

#[derive(Default)]
struct Preferences {
    layouts: Snapshots,
    revisions: [u64; 3],
    writer: Option<Writer>,
}

impl Global for Preferences {}

pub(in crate::workbench) fn install(cx: &mut App, directory: Option<PathBuf>) {
    if cx.has_global::<Preferences>() {
        // Reinstallation is a startup/test operation. Finish the old writer
        // before reading or opening another writer for the same profile.
        if let Some(worker) = stop(cx) {
            join(worker);
        }
    } else {
        cx.on_app_quit(|cx| {
            let worker = stop(cx);
            let executor = cx.background_executor().clone();
            async move {
                if let Some(worker) = worker {
                    executor.spawn(async move { join(worker) }).await;
                }
            }
        })
        .detach();
    }

    let preferences = if let Some(directory) = directory {
        // Read each small local file once before opening the first workbench.
        let layouts = Profile::ALL.map(|profile| {
            let path = directory.join(profile.filename());
            read(&path)
                .inspect_err(|error| {
                    if error.kind() != io::ErrorKind::NotFound {
                        eprintln!(
                            "Cannot read workbench layout from {}: {error}",
                            path.display()
                        );
                    }
                })
                .ok()
                .map(Arc::from)
        });
        let writer = Writer::start(directory, Reporter::get(cx))
            .inspect_err(|error| eprintln!("Cannot start workbench layout writer: {error}"))
            .ok();
        Preferences {
            layouts,
            writer,
            revisions: [0; 3],
        }
    } else {
        Preferences::default()
    };
    cx.set_global(preferences);
}

pub(in crate::workbench) fn enabled(cx: &App) -> bool {
    cx.has_global::<Preferences>()
}

pub(super) fn revision(cx: &App, profile: &str) -> u64 {
    Profile::parse(profile)
        .and_then(|p| {
            cx.try_global::<Preferences>()
                .map(|s| s.revisions[p as usize])
        })
        .unwrap_or(0)
}

pub(in crate::workbench) fn load(cx: &App, profile: &str) -> Option<Vec<u8>> {
    let profile = Profile::parse(profile)?;
    let preferences = cx.try_global::<Preferences>()?;
    preferences.layouts[profile as usize]
        .as_deref()
        .map(<[u8]>::to_vec)
}

pub(in crate::workbench) fn save(cx: &mut App, profile: &str, data: Vec<u8>) {
    let Some(profile) = Profile::parse(profile) else {
        return;
    };
    if !enabled(cx) {
        return;
    }
    let reporter = Reporter::get(cx);
    if data.len() > MAX_FILE_BYTES {
        reporter.published(profile.preference(), false);
        return;
    }
    let preferences = cx.global_mut::<Preferences>();
    let data: Arc<[u8]> = Arc::from(data);
    if preferences
        .writer
        .as_ref()
        .is_none_or(|writer| !writer.queue.save(profile, data.clone()))
    {
        reporter.published(profile.preference(), false);
    }
    preferences.layouts[profile as usize] = Some(data);
    preferences.revisions[profile as usize] += 1;
}

#[cfg(test)]
pub(in crate::workbench) fn flush(cx: &App) {
    if let Some(writer) = cx
        .try_global::<Preferences>()
        .and_then(|p| p.writer.as_ref())
    {
        writer.queue.flush();
    }
}

fn read(path: &Path) -> io::Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "expected a regular layout file",
        ));
    }
    if metadata.len() > MAX_FILE_BYTES as u64 {
        return Err(too_large());
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX_FILE_BYTES {
        return Err(too_large());
    }
    Ok(bytes)
}

fn too_large() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "workbench layout exceeds the byte limit",
    )
}

fn replace(directory: &Path, profile: Profile, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    let path = directory.join(profile.filename());
    atomic_file::stage(&path, |file| file.write_all(bytes))?.persist(path)?;
    Ok(())
}

fn stop(cx: &mut App) -> Option<JoinHandle<()>> {
    cx.global_mut::<Preferences>().writer.take()?.stop()
}

fn join(worker: JoinHandle<()>) {
    if worker.join().is_err() {
        eprintln!("Workbench layout writer stopped unexpectedly");
    }
}

#[derive(Default)]
struct Queue {
    state: Mutex<Pending>,
    ready: Condvar,
}

#[derive(Default)]
struct Pending {
    layouts: Snapshots,
    closed: bool,
    #[cfg(test)]
    writing: bool,
}

impl Pending {
    fn is_empty(&self) -> bool {
        self.layouts.iter().all(Option::is_none)
    }
}

impl Queue {
    fn wait_while(
        &self,
        predicate: impl FnMut(&mut Pending) -> bool,
    ) -> LockResult<MutexGuard<'_, Pending>> {
        self.ready.wait_while(self.state.lock()?, predicate)
    }

    fn save(&self, profile: Profile, bytes: Arc<[u8]>) -> bool {
        let accepted = if let Ok(mut pending) = self.state.lock()
            && !pending.closed
        {
            pending.layouts[profile as usize] = Some(bytes);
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

struct Writer {
    queue: Arc<Queue>,
    thread: Option<JoinHandle<()>>,
}

impl Writer {
    fn start(directory: PathBuf, reporter: Reporter) -> io::Result<Self> {
        let queue = Arc::new(Queue::default());
        let pending = queue.clone();
        let thread = thread::Builder::new()
            .name("workbench-layout".into())
            .spawn(move || {
                run(&pending, |profile, bytes| {
                    reporter.published(
                        profile.preference(),
                        replace(&directory, profile, bytes).is_ok(),
                    );
                });
            })?;
        Ok(Self {
            queue,
            thread: Some(thread),
        })
    }

    fn stop(&mut self) -> Option<JoinHandle<()>> {
        let thread = self.thread.take()?;
        self.queue.close();
        Some(thread)
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        // Normal application quit joins the worker. If the application is
        // discarded without that hook, still wake the worker to drain and exit.
        drop(self.stop());
    }
}

fn run(queue: &Queue, mut write: impl FnMut(Profile, &[u8])) {
    loop {
        let Ok(mut pending) = queue.wait_while(|pending| !pending.closed && pending.is_empty())
        else {
            // Stop disk publication rather than trust partially updated layouts.
            eprintln!("Workbench layout writer stopped: layout queue poisoned");
            return;
        };
        if pending.is_empty() {
            return;
        }
        // One writer per app publishes each batch before reading the next.
        // New saves replace at most one pending snapshot per profile.
        let layouts = std::mem::take(&mut pending.layouts);
        #[cfg(test)]
        {
            pending.writing = true;
        }
        drop(pending);
        for (profile, bytes) in Profile::ALL.into_iter().zip(layouts) {
            if let Some(bytes) = bytes {
                write(profile, &bytes);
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
mod tests {
    use super::*;
    use gpui_kit::{self as gpui, TestAppContext};

    #[gpui::test]
    fn the_in_memory_store_is_optional_and_accepts_only_known_bounded_profiles(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            assert!(!enabled(cx));
            save(cx, "project", b"before installation".to_vec());
            assert!(load(cx, "project").is_none());

            install(cx, None);
            assert!(enabled(cx));
            save(cx, "project", b"project".to_vec());
            save(cx, "source", b"source".to_vec());
            save(cx, "../project", b"unknown".to_vec());
            save(cx, "project", vec![0; MAX_FILE_BYTES + 1]);
            flush(cx);
            assert_eq!(load(cx, "project").unwrap(), b"project");
            assert_eq!(load(cx, "source").unwrap(), b"source");
            assert!(load(cx, "preview").is_none());
            assert!(load(cx, "../project").is_none());
        });
    }

    #[test]
    fn bounded_reads_handle_missing_oversized_and_nonregular_layouts() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(Profile::Project.filename());
        assert_eq!(read(&path).unwrap_err().kind(), io::ErrorKind::NotFound);
        fs::create_dir(&path).unwrap();
        assert_eq!(read(&path).unwrap_err().kind(), io::ErrorKind::InvalidInput);
        fs::remove_dir(&path).unwrap();

        let file = File::create(&path).unwrap();
        file.set_len(MAX_FILE_BYTES as u64).unwrap();
        assert_eq!(read(&path).unwrap().len(), MAX_FILE_BYTES);
        file.set_len(MAX_FILE_BYTES as u64 + 1).unwrap();
        assert_eq!(read(&path).unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert!(Profile::parse("../project").is_none());
    }

    #[test]
    fn coalesces_each_profile_and_drains_every_pending_profile() {
        let queue = Queue::default();
        queue.save(Profile::Project, Arc::from(&b"old"[..]));
        queue.save(Profile::Source, Arc::from(&b"source"[..]));
        queue.save(Profile::Project, Arc::from(&b"new"[..]));
        queue.close();

        let mut writes = Vec::new();
        run(&queue, |profile, bytes| {
            writes.push((profile.filename(), bytes.to_vec()))
        });
        assert_eq!(
            writes,
            [
                ("workbench-project.json", b"new".to_vec()),
                ("workbench-source.json", b"source".to_vec()),
            ]
        );
    }

    fn poison(queue: &Queue) {
        assert!(
            std::panic::catch_unwind(|| {
                let _pending = queue.state.lock().unwrap();
                panic!("simulate a panic while holding the layout queue");
            })
            .is_err()
        );
    }

    #[test]
    fn poisoned_queue_never_publishes_pending_layouts() {
        let queue = Queue::default();
        queue.save(Profile::Project, Arc::from(&b"pending"[..]));
        poison(&queue);

        queue.save(Profile::Project, Arc::from(&b"new"[..]));
        queue.flush();
        queue.close();
        run(&queue, |_, _| {
            panic!("published a layout from a poisoned queue")
        });
    }

    #[test]
    fn shutdown_wakes_a_waiter_whose_lock_became_poisoned() {
        use std::{sync::mpsc, time::Duration};

        let queue = Arc::new(Queue::default());
        let (waiting, started) = mpsc::sync_channel(1);
        let (finished, stopped) = mpsc::sync_channel(1);
        let thread = thread::spawn({
            let queue = queue.clone();
            move || {
                let mut waiting = Some(waiting);
                let result = queue.wait_while(|pending| {
                    if let Some(waiting) = waiting.take() {
                        waiting.send(()).unwrap();
                    }
                    !pending.closed && pending.is_empty()
                });
                finished.send(result.is_err()).unwrap();
            }
        });

        // The mutex cannot be poisoned by this thread until the waiter has
        // released it inside the condition wait.
        started.recv_timeout(Duration::from_secs(5)).unwrap();
        poison(&queue);
        let mut writer = Writer {
            queue,
            thread: Some(thread),
        };
        let worker = writer.stop().unwrap();
        assert!(stopped.recv_timeout(Duration::from_secs(5)).unwrap());
        worker.join().unwrap();
    }

    #[test]
    fn flush_waits_for_publication_and_shutdown_drains_after_a_failure() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(Profile::Preview.filename());
        fs::create_dir(&path).unwrap();
        let reporter = Reporter::default();
        let mut writer = Writer::start(directory.path().to_owned(), reporter.clone()).unwrap();
        writer
            .queue
            .save(Profile::Preview, Arc::from(&b"blocked"[..]));
        writer.queue.flush();
        assert!(path.is_dir());
        assert!(reporter.failed(Preference::Preview));
        writer
            .queue
            .save(Profile::Project, Arc::from(&b"other"[..]));
        writer.queue.flush();
        assert!(reporter.failed(Preference::Preview));
        assert!(!reporter.failed(Preference::Project));
        assert_eq!(
            read(&directory.path().join(Profile::Project.filename())).unwrap(),
            b"other"
        );

        fs::remove_dir(&path).unwrap();
        writer
            .queue
            .save(Profile::Preview, Arc::from(&b"first"[..]));
        writer.queue.flush();
        assert_eq!(read(&path).unwrap(), b"first");
        assert!(!reporter.failed(Preference::Preview));

        writer
            .queue
            .save(Profile::Preview, Arc::from(&b"second"[..]));
        writer
            .queue
            .save(Profile::Preview, Arc::from(&b"final"[..]));
        writer.stop().unwrap().join().unwrap();
        assert_eq!(read(&path).unwrap(), b"final");
    }
}
