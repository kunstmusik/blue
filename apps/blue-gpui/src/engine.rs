use gpui_kit::{Context, Task};
use std::{
    collections::VecDeque,
    env,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tempfile::{Builder, TempPath};

const LOG_LIMIT: usize = 32 * 1024;

fn executable() -> io::Result<PathBuf> {
    if let Some(path) = env::var_os("BLUE_ENGINE_PATH") {
        return PathBuf::from(path).canonicalize();
    }
    let name = format!("blue-engine{}", env::consts::EXE_SUFFIX);
    let sibling = env::current_exe()?.with_file_name(&name);
    if sibling.is_file() {
        return Ok(sibling);
    }
    let os = match env::consts::OS {
        "macos" => "darwin",
        "windows" => "win32",
        os => os,
    };
    let arch = match env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        arch => arch,
    };
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../native/blue-engine/dist")
        .join(format!("{os}-{arch}"))
        .join(name)
        .canonicalize()
        .map_err(|_| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "Build blue-engine or set BLUE_ENGINE_PATH to its executable.",
            )
        })
}

type Log = Arc<Mutex<VecDeque<u8>>>;

// Drain stderr off the UI thread even if the Output dock is hidden.
fn capture(mut pipe: impl Read, log: Log) {
    let mut block = [0; 4096];
    while let Ok(count) = pipe.read(&mut block) {
        if count == 0 {
            break;
        }
        let mut tail = log.lock().unwrap();
        let discard = (tail.len() + count).saturating_sub(LOG_LIMIT);
        tail.drain(..discard);
        tail.extend(&block[..count]);
    }
}

struct Performance {
    child: Child,
    _snapshot: TempPath,
    started: Instant,
    reader: Option<thread::JoinHandle<()>>,
    exited: Option<Instant>,
}

impl Performance {
    fn launch(engine: &Path, text: &str, cwd: Option<&Path>, log: Log) -> io::Result<Self> {
        let mut file = Builder::new()
            .prefix("blue-gpui-")
            .suffix(".csd")
            .tempfile()?;
        file.write_all(text.as_bytes())?;
        let snapshot = file.into_temp_path();
        let mut command = Command::new(engine);
        if let Some(dir) = cwd {
            command.current_dir(dir);
        }
        let child = command
            .args(["--run-csound", "--", "-d", "-+msg_color=0", "-odac"])
            .arg(&snapshot)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut run = Self {
            child,
            _snapshot: snapshot,
            started: Instant::now(),
            reader: None,
            exited: None,
        };
        let pipe = run.child.stderr.take().unwrap();
        run.reader = Some(
            thread::Builder::new()
                .name("csound-messages".into())
                .spawn(move || capture(pipe, log))?,
        );
        Ok(run)
    }
}

impl Drop for Performance {
    fn drop(&mut self) {
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[derive(Default)]
pub struct Player {
    run: Option<Performance>,
    pending: Option<Arc<AtomicBool>>,
    // Only background workers lock this. A replay waits for the preceding
    // helper's teardown, including cancellation and reaping the child.
    pub(crate) generation: Arc<Mutex<()>>,
    monitor: Option<Task<()>>,
    log: Log,
    outcome: Option<String>,
    pub failed: bool,
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}

impl Player {
    // The cancellation token is also the identity of one playback request.
    // A stopped worker can never satisfy a newer request, even on rapid replay.
    pub fn prepare(&mut self) -> Arc<AtomicBool> {
        self.stop();
        self.failed = false;
        self.log = Log::default();
        self.outcome = Some("Generating CSD…".into());
        self.pending.insert(Arc::default()).clone()
    }

    pub fn finish_preparation(
        &mut self,
        token: &Arc<AtomicBool>,
        result: &Result<String, String>,
    ) -> bool {
        if !self
            .pending
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, token))
        {
            return false;
        }
        self.pending = None;
        if let Err(message) = result {
            self.fail(message.clone());
        }
        true
    }

    pub fn active(&self) -> bool {
        self.pending.is_some() || self.run.is_some()
    }

    pub fn status(&self) -> String {
        match &self.run {
            Some(run) => format!("CSD  {:.1} s", run.started.elapsed().as_secs_f32()),
            None => self.outcome.clone().unwrap_or_else(|| "Ready".into()),
        }
    }

    pub fn messages(&self) -> String {
        let mut log = self.log.lock().unwrap();
        String::from_utf8_lossy(log.make_contiguous()).into_owned()
    }

    pub fn stop(&mut self) {
        if let Some(pending) = self.pending.take() {
            pending.store(true, Ordering::Release);
            self.outcome = Some("Stopped".into());
        }
        self.monitor = None;
        if self.run.take().is_some() {
            self.outcome = Some("Stopped".into());
        }
    }

    pub fn start(&mut self, source: &str, cwd: Option<&Path>, cx: &mut Context<Self>) {
        cx.notify();
        if self.active() {
            return;
        }
        self.failed = false;
        self.log = Log::default();
        let launch =
            executable().and_then(|path| Performance::launch(&path, source, cwd, self.log.clone()));
        match launch {
            Err(error) => self.fail(error.to_string()),
            Ok(run) => {
                self.run = Some(run);
                // The player owns exactly one poll task. Stop cancels it before
                // releasing the child, so a replay cannot inherit an old event.
                self.monitor = Some(cx.spawn(async |player, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(75))
                            .await;
                        let running = player.update(cx, |player, cx| {
                            player.poll();
                            cx.notify();
                            player.active()
                        });
                        if !matches!(running, Ok(true)) {
                            break;
                        }
                    }
                }));
            }
        }
    }

    fn fail(&mut self, error: String) {
        self.failed = true;
        self.outcome = Some("Failed".into());
        capture(format!("\n{error}").as_bytes(), self.log.clone());
    }

    fn poll(&mut self) {
        let Some(run) = self.run.as_mut() else {
            return;
        };
        match run.child.try_wait() {
            Ok(None) => return,
            Ok(Some(exit)) => {
                // The process can exit before its final diagnostics reach the reader.
                // A grandchild could keep the pipe open. Never wait indefinitely for EOF.
                if run.reader.as_ref().is_some_and(|r| !r.is_finished())
                    && run.exited.get_or_insert_with(Instant::now).elapsed()
                        < Duration::from_millis(250)
                {
                    return;
                }
                if exit.success() {
                    self.outcome = Some("Finished".into());
                } else {
                    self.fail(format!("blue-engine exited with {exit}"));
                }
            }
            Err(error) => self.fail(error.to_string()),
        }
        self.run = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_disarms_late_results_and_leaves_the_new_request_active() {
        let mut player = Player::default();
        let old = player.prepare();
        player.stop();
        assert!(old.load(Ordering::Acquire));
        let new = player.prepare();
        assert!(!player.finish_preparation(&old, &Ok("stale".into())));
        assert!(player.active());
        assert!(player.finish_preparation(&new, &Err("unavailable".into())));
        assert!(!player.active() && player.failed);
        assert!(player.messages().contains("unavailable"));
        let last = player.prepare();
        drop(player);
        assert!(last.load(Ordering::Acquire));
    }

    #[test]
    fn output_retains_the_tail() {
        let log = Log::default();
        let mut bytes = vec![b'a'; LOG_LIMIT + 5000];
        bytes.extend_from_slice(b"done");
        capture(&bytes[..], log.clone());
        let mut log = log.lock().unwrap();
        assert_eq!(log.len(), LOG_LIMIT);
        assert!(log.make_contiguous().ends_with(b"done"));
    }
}
