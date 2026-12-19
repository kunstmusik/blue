mod output;
use gpui_kit::{Context, SharedString, Task};
use output::{Log, capture};
use std::{
    env,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use tempfile::{Builder, TempPath};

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

// Zero means no clock yet. One is the first report at audio time zero.
// Limit both the retained data and line size, even for unrelated Csound stdout.
#[derive(Clone, Default)]
struct Progress(Arc<AtomicU64>);

impl Progress {
    fn read(&self, mut pipe: impl Read) {
        let mut block = [0; 4096];
        let mut line = [0; 64];
        let mut len = 0;
        while let Ok(n) = pipe.read(&mut block) {
            if n == 0 {
                break;
            }
            for &byte in &block[..n] {
                if byte == b'\n' {
                    if len < line.len()
                        && let Some(bytes) = line[..len].strip_prefix(b"BLUE_PROGRESS ")
                        && let Ok(text) = std::str::from_utf8(bytes)
                        && let Ok(micros) = text.trim_end_matches('\r').parse::<u64>()
                        && let Some(value) = micros.checked_add(1)
                    {
                        self.0.fetch_max(value, Ordering::Relaxed);
                    }
                    len = 0;
                } else if len < line.len() {
                    line[len] = byte;
                    len += 1;
                }
            }
        }
    }

    fn seconds(&self) -> Option<f64> {
        self.0
            .load(Ordering::Relaxed)
            .checked_sub(1)
            .map(|t| t as f64 / 1_000_000.)
    }
}

struct Performance {
    // Drop the child before removing its snapshot, including on Windows.
    process: Process,
    command: Command,
    _snapshot: TempPath,
    looping: bool,
}

impl Performance {
    fn launch(
        engine: &Path,
        text: &str,
        cwd: Option<&Path>,
        looping: bool,
        output: &str,
        log: Log,
    ) -> io::Result<Self> {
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
        command
            .env("BLUE_ENGINE_REPORT_PROGRESS", "1")
            .args(["--run-csound", "--", "-d", "-+msg_color=0", output])
            .arg(&snapshot)
            .stdin(Stdio::null());
        Ok(Self {
            process: Process::spawn(&mut command, log)?,
            command,
            _snapshot: snapshot,
            looping,
        })
    }
}

struct Process {
    child: Child,
    progress: Progress,
    cancel: Arc<AtomicBool>,
    readers: Vec<thread::JoinHandle<()>>,
    exited: Option<Instant>,
}

impl Process {
    fn spawn(command: &mut Command, log: Log) -> io::Result<Self> {
        let (child, stdout, stderr) = output::spawn(command)?;
        let mut run = Self {
            child,
            cancel: Arc::default(),
            progress: Progress::default(),
            readers: vec![],
            exited: None,
        };
        let pipe = output::Output::new(stderr, &run.cancel);
        run.readers.push(
            thread::Builder::new()
                .name("csound-messages".into())
                .spawn(move || capture(pipe, log))?,
        );
        let pipe = output::Output::new(stdout, &run.cancel);
        let progress = run.progress.clone();
        run.readers.push(
            thread::Builder::new()
                .name("csound-position".into())
                .spawn(move || progress.read(pipe))?,
        );
        Ok(run)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        for reader in self.readers.drain(..) {
            reader.thread().unpark();
            let _ = reader.join();
        }
        if !matches!(self.child.try_wait(), Ok(Some(_))) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[derive(Default)]
pub struct Player {
    run: Option<Performance>,
    position: Option<f64>,
    pending: Option<Arc<AtomicBool>>,
    // Only background workers lock this. A replay waits for the preceding
    // helper's teardown, including cancellation and reaping the child.
    pub(crate) generation: Arc<Mutex<()>>,
    monitor: Option<Task<()>>,
    log: Log,
    messages: SharedString,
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
        self.reset_messages();
        self.outcome = Some("Generating CSD…".into());
        self.pending.insert(Arc::default()).clone()
    }

    pub fn finish_preparation(
        &mut self,
        token: &Arc<AtomicBool>,
        result: &Result<String, String>,
    ) -> bool {
        if !self.is_preparing(token) {
            return false;
        }
        self.pending = None;
        if let Err(message) = result {
            self.fail(message.clone());
        }
        true
    }

    fn is_preparing(&self, token: &Arc<AtomicBool>) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, token))
    }

    pub(crate) fn cancel_preparation(&mut self, token: &Arc<AtomicBool>) -> bool {
        if !self.is_preparing(token) {
            return false;
        }
        self.stop();
        true
    }

    pub fn active(&self) -> bool {
        self.pending.is_some() || self.run.is_some()
    }

    pub fn elapsed(&self) -> Option<f64> {
        self.position
    }

    #[cfg(test)]
    pub(crate) fn set_test_elapsed(&mut self, seconds: Option<f64>) {
        self.position = seconds;
    }

    pub fn status(&self) -> String {
        match &self.run {
            Some(_) => self
                .elapsed()
                .map_or_else(|| "Playing".into(), |s| format!("CSD  {s:.1} s")),
            None => self.outcome.clone().unwrap_or_else(|| "Ready".into()),
        }
    }

    pub fn messages(&self) -> SharedString {
        self.messages.clone()
    }

    fn reset_messages(&mut self) {
        self.log = Log::default();
        self.messages = SharedString::default();
    }

    fn refresh_messages(&mut self) {
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(snapshot) = log.snapshot() {
            self.messages = snapshot;
        }
    }

    pub fn stop(&mut self) {
        self.position = None;
        if let Some(pending) = self.pending.take() {
            pending.store(true, Ordering::Release);
            self.outcome = Some("Stopped".into());
        }
        self.monitor = None;
        if self.run.take().is_some() {
            self.outcome = Some("Stopped".into());
        }
        self.refresh_messages();
    }

    pub fn start(&mut self, source: &str, cwd: Option<&Path>, cx: &mut Context<Self>) {
        self.start_project(source, cwd, false, cx);
    }

    pub fn start_project(
        &mut self,
        source: &str,
        cwd: Option<&Path>,
        looping: bool,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        if self.active() {
            return;
        }
        self.failed = false;
        self.reset_messages();
        let launch = executable().and_then(|path| {
            Performance::launch(&path, source, cwd, looping, "-odac", self.log.clone())
        });
        match launch {
            Err(error) => self.fail(error.to_string()),
            Ok(run) => {
                self.run = Some(run);
                // The player owns exactly one poll task. Stop cancels it before
                // releasing the child, so a replay cannot inherit an old event.
                self.monitor = Some(cx.spawn(async |player, cx| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(40))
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
        self.position = None;
        self.failed = true;
        self.outcome = Some("Failed".into());
        capture(format!("\n{error}").as_bytes(), self.log.clone());
        self.refresh_messages();
    }

    fn poll(&mut self) {
        self.poll_process();
        self.refresh_messages();
    }

    fn poll_process(&mut self) {
        let Some(run) = self.run.as_mut() else {
            return;
        };
        let pass = &mut run.process;
        match pass.child.try_wait() {
            Ok(None) => {
                // Freeze one clock sample for all projections until the next poll.
                self.position = pass.progress.seconds();
                return;
            }
            Ok(Some(exit)) => {
                // The process can exit before its final diagnostics reach the reader.
                // A grandchild could keep the pipe open. Never wait indefinitely for EOF.
                if pass.readers.iter().any(|r| !r.is_finished())
                    && pass.exited.get_or_insert_with(Instant::now).elapsed()
                        < Duration::from_millis(250)
                {
                    return;
                }
                if !exit.success() {
                    self.fail(format!("blue-engine exited with {exit}"));
                } else if !run.looping {
                    self.outcome = Some("Finished".into());
                } else if !pass.progress.seconds().is_some_and(|s| s > 0.)
                    || pass.readers.iter().any(|r| !r.is_finished())
                {
                    self.fail("Loop stopped. No complete playback clock. Check the render range and update Blue Engine.".into());
                } else {
                    match Process::spawn(&mut run.command, self.log.clone()) {
                        Ok(next) => {
                            self.position = None;
                            run.process = next;
                            return;
                        }
                        Err(error) => self.fail(error.to_string()),
                    }
                }
            }
            Err(error) => self.fail(error.to_string()),
        }
        self.position = None;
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
        assert!(!player.cancel_preparation(&old));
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
    fn progress_is_monotone_bounded_and_scoped_to_one_pass() {
        let progress = Progress::default();
        progress.read(&b"unrelated\nBLUE_PROGRESS bad\nBLUE_PROGRESS 18446744073709551615\n"[..]);
        assert_eq!(progress.seconds(), None);
        progress.read(&b"BLUE_PROGRESS 0\n"[..]);
        assert_eq!(progress.seconds(), Some(0.));
        let mut bytes = vec![b'X'; 4093];
        bytes.extend_from_slice(
            b"\nBLUE_PROGRESS 123456\r\nBLUE_PROGRESS 1000\nBLUE_PROGRESS 999999",
        );
        progress.read(&bytes[..]);
        assert_eq!(progress.seconds(), Some(0.123456));
        assert_eq!(Progress::default().seconds(), None);
    }

    impl Player {
        /// Use the same snapshot, child and progress reader as Play, directing
        /// output into a fresh directory so tests never open an audio device.
        pub(crate) fn render_test_wave(csd: &str) -> Vec<u8> {
            let dir = tempfile::tempdir().unwrap();
            let mut player = Self::default();
            let run = Performance::launch(
                &executable().unwrap(),
                csd,
                Some(dir.path()),
                false,
                // Csound defaults to AIFF on macOS even with a .wav extension.
                "-Wsorender.wav",
                player.log.clone(),
            )
            .unwrap();
            let progress = run.process.progress.clone();
            player.run = Some(run);
            let deadline = Instant::now() + Duration::from_secs(10);
            while player.active() {
                player.poll();
                assert!(Instant::now() < deadline, "{}", player.messages());
                thread::sleep(Duration::from_millis(10));
            }
            assert_eq!(player.status(), "Finished", "{}", player.messages());
            assert!(
                progress.seconds().is_some_and(|s| s > 0.),
                "{}",
                player.messages()
            );
            std::fs::read(dir.path().join("render.wav")).unwrap()
        }
    }

    #[test]
    #[ignore = "requires the current Blue Engine with Csound 7, renders silently with -n"]
    fn offline_project_repeats_one_snapshot_and_stops() {
        let mut doc = blue_data::project::ProjectDocument::default();
        assert!(
            doc.load_xml(crate::test_support::UNTITLED, "test", "test")
                .ok
        );
        let mut patch = doc.transport().unwrap().patch;
        patch.range.start = 1.;
        patch.range.end = 1.5;
        patch.range.looping = true;
        doc.apply_transport(patch).unwrap();
        let csd = doc.to_csd().unwrap();
        let mut player = Player::default();
        let run = Performance::launch(
            &executable().unwrap(),
            &csd,
            None,
            true,
            "-n",
            player.log.clone(),
        )
        .unwrap();
        let snapshot = run._snapshot.to_path_buf();
        let first = run.process.progress.clone();
        player.run = Some(run);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            player.poll();
            assert!(player.active(), "{}", player.messages());
            assert!(Instant::now() < deadline, "loop did not restart");
            if !Arc::ptr_eq(&first.0, &player.run.as_ref().unwrap().process.progress.0) {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(player.elapsed(), None);
        let elapsed = first.seconds().unwrap();
        assert!(
            (elapsed - 0.5).abs() < 0.005,
            "{elapsed} {}",
            player.messages()
        );
        assert_eq!(std::fs::read_to_string(&snapshot).unwrap(), csd);
        player.stop();
        player.poll();
        assert!(!player.active());
        assert!(!snapshot.exists());
        assert_eq!(player.elapsed(), None);
    }

    #[cfg(unix)]
    fn fake_loop(script: &str) -> Player {
        let mut player = Player::default();
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        player.run = Some(Performance {
            process: Process::spawn(&mut command, player.log.clone()).unwrap(),
            command,
            _snapshot: Builder::new().tempfile().unwrap().into_temp_path(),
            looping: true,
        });
        player
    }

    #[cfg(unix)]
    #[test]
    fn a_pass_needs_both_success_and_positive_progress_to_repeat() {
        for script in [
            "exit 0",
            "echo BLUE_PROGRESS 0",
            "echo BLUE_PROGRESS 1; exit 1",
        ] {
            let mut player = fake_loop(script);
            let pass = &mut player.run.as_mut().unwrap().process;
            pass.child.wait().unwrap();
            for reader in pass.readers.drain(..) {
                reader.join().unwrap();
            }
            player.poll();
            assert!(!player.active() && player.failed, "{script}");
            assert_eq!(player.elapsed(), None);
        }
    }

    #[cfg(unix)]
    #[test]
    fn stop_and_drain_timeout_release_both_readers_despite_inherited_output() {
        for stop in [true, false] {
            // A short-lived descendant retains both writers after the shell exits.
            let mut player = fake_loop("sleep 2 & exit 0");
            let pass = &mut player.run.as_mut().unwrap().process;
            pass.child.wait().unwrap();
            let progress = pass.progress.clone();
            progress.0.store(2, Ordering::Relaxed);
            assert_eq!(Arc::strong_count(&progress.0), 3);
            assert_eq!(Arc::strong_count(&player.log), 2);
            if stop {
                player.stop();
            } else {
                pass.exited = Some(Instant::now() - Duration::from_secs(1));
                player.poll();
                assert!(player.failed);
            }
            assert!(!player.active());
            assert_eq!(Arc::strong_count(&progress.0), 1);
            assert_eq!(Arc::strong_count(&player.log), 1);
        }
    }

    #[cfg(unix)]
    #[test]
    fn playback_position_changes_only_on_poll() {
        let mut player = fake_loop("exec sleep 10");
        let progress = player.run.as_ref().unwrap().process.progress.clone();
        progress.read(&b"BLUE_PROGRESS 0\n"[..]);
        assert_eq!(player.elapsed(), None);
        player.poll();
        progress.read(&b"BLUE_PROGRESS 1000000\n"[..]);
        assert_eq!(player.elapsed(), Some(0.));
        assert_eq!(player.status(), "CSD  0.0 s");
        player.poll();
        assert_eq!(player.elapsed(), Some(1.));
        player.stop();
        assert_eq!(player.elapsed(), None);
    }

    #[test]
    fn output_retains_the_tail_and_reuses_unchanged_snapshots() {
        let mut player = Player::default();
        let mut bytes = vec![b'a'; output::LOG_LIMIT + 5000];
        bytes.extend_from_slice(b"done");
        capture(&bytes[..], player.log.clone());
        assert!(player.messages().is_empty());
        player.poll();
        let snapshot = player.messages();
        assert_eq!(snapshot.len(), output::LOG_LIMIT);
        assert!(snapshot.ends_with("done"));
        player.poll();
        assert_eq!(snapshot.as_ptr(), player.messages().as_ptr());
        capture(&b" after poll"[..], player.log.clone());
        player.stop();
        assert!(player.messages().ends_with("done after poll"));
        player.prepare();
        assert!(player.messages().is_empty());
    }

    #[test]
    fn diagnostic_log_recovers_after_poisoning() {
        let mut player = Player::default();
        let log = player.log.clone();
        let poisoned = thread::spawn(move || {
            let _lock = log.lock().unwrap();
            panic!("poison the diagnostic log");
        });
        assert!(poisoned.join().is_err());
        capture(&b"still available"[..], player.log.clone());
        player.poll();
        assert_eq!(player.messages(), "still available");
    }
}
