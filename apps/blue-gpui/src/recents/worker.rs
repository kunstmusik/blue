use super::{Operation, storage};
use std::{
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    thread,
};

const MAX_BATCH: usize = 64;

pub(super) struct Batch {
    pub(super) count: usize,
    pub(super) result: Result<Vec<PathBuf>, storage::MergeError>,
}

enum Command {
    Apply(Operation),
    #[cfg(test)]
    Barrier(mpsc::Sender<()>),
}

pub(super) struct Writer {
    sender: mpsc::Sender<Command>,
    worker: thread::JoinHandle<()>,
    pub(super) results: Arc<Mutex<mpsc::Receiver<Batch>>>,
}

impl Writer {
    pub(super) fn start(path: PathBuf) -> io::Result<Self> {
        Self::start_with(path, storage::merge)
    }

    pub(super) fn start_with(
        path: PathBuf,
        merge: impl Fn(&Path, &[Operation]) -> Result<Vec<PathBuf>, storage::MergeError>
        + Send
        + 'static,
    ) -> io::Result<Self> {
        let (sender, commands) = mpsc::channel();
        let (publish, results) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("recent-projects".into())
            .spawn(move || run(path, commands, publish, merge))?;
        Ok(Self {
            sender,
            worker,
            results: Arc::new(Mutex::new(results)),
        })
    }

    pub(super) fn send(&self, operation: Operation) -> bool {
        self.sender.send(Command::Apply(operation)).is_ok()
    }

    pub(super) fn close(self) -> thread::JoinHandle<()> {
        drop(self.sender);
        self.worker
    }

    #[cfg(test)]
    pub(super) fn flush(&self) {
        let (acknowledge, ready) = mpsc::channel();
        self.sender.send(Command::Barrier(acknowledge)).unwrap();
        ready.recv().unwrap();
    }
}

pub(super) fn join(worker: thread::JoinHandle<()>) {
    if worker.join().is_err() {
        eprintln!("Recent projects writer stopped unexpectedly");
    }
}

fn run(
    path: PathBuf,
    commands: mpsc::Receiver<Command>,
    publish: mpsc::Sender<Batch>,
    merge: impl Fn(&Path, &[Operation]) -> Result<Vec<PathBuf>, storage::MergeError>,
) {
    let mut failed = false;
    while let Ok(command) = commands.recv() {
        let mut batch = Vec::new();
        #[cfg(test)]
        let mut barrier = None;
        for command in std::iter::once(command)
            .chain(commands.try_iter())
            .take(MAX_BATCH)
        {
            match command {
                Command::Apply(operation) => batch.push(operation),
                #[cfg(test)]
                Command::Barrier(acknowledge) => {
                    barrier = Some(acknowledge);
                    break;
                }
            }
        }
        if !batch.is_empty() {
            let result = merge(&path, &batch);
            if !failed && let Err(failure) = &result {
                eprintln!("Cannot save recent projects: {:?}", failure.error.kind());
            }
            failed = result.is_err();
            let _ = publish.send(Batch {
                count: batch.len(),
                result,
            });
        }
        #[cfg(test)]
        if let Some(acknowledge) = barrier {
            let _ = acknowledge.send(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combines_ready_operations_into_one_ordered_merge() {
        let dir = tempfile::tempdir().unwrap();
        let storage = dir.path().join("recent-projects");
        let a = dir.path().join("a.blue");
        let b = dir.path().join("b.blue");
        let c = dir.path().join("c.blue");
        super::storage::replace(&storage, &[a.clone(), c.clone()]).unwrap();
        let (sender, commands) = mpsc::channel();
        let (publish, results) = mpsc::channel();
        for operation in [
            Operation::Forget(a.clone()),
            Operation::Record(b.clone()),
            Operation::Record(a.clone()),
            Operation::Forget(b),
        ] {
            sender.send(Command::Apply(operation)).unwrap();
        }
        drop(sender);
        run(storage.clone(), commands, publish, storage::merge);
        let batches: Vec<_> = results.into_iter().collect();
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].count, 4);
        let expected = [a, c];
        assert_eq!(batches[0].result.as_deref().unwrap(), expected);
        assert_eq!(super::storage::load(&storage).unwrap(), expected);
    }
}
