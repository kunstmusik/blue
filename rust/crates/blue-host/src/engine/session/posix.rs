//! POSIX launch identity, nonblocking diagnostic socket and graceful termination.
use super::{CLEANUP, EngineConfig, EngineError, LogTail, Private, TICK, configure_engine_command};
use std::{
    ffi::c_int,
    fs::File,
    io::{self, Read},
    os::unix::net::UnixStream,
    process::Child,
    thread,
    time::Instant,
};

const SIGTERM: c_int = 15; // macOS and Linux signal.h

unsafe extern "C" {
    fn kill(pid: c_int, signal: c_int) -> c_int;
}

pub(super) fn random_writer() -> Result<[u8; 16], EngineError> {
    let mut writer = [0_u8; 16];
    File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut writer))
        .map_err(|e| EngineError::Io("Read Blue Engine launch identity", e))?;
    Ok(writer)
}

pub(super) struct OwnedChild {
    pub(super) child: Child,
    log: UnixStream,
    output: LogTail,
    reaped: bool,
    pub(super) hard_abort: bool,
}

impl OwnedChild {
    pub(super) fn spawn(config: &EngineConfig, private: &Private) -> Result<Self, EngineError> {
        let (log, writer) =
            UnixStream::pair().map_err(|e| EngineError::Io("Create engine diagnostic pipe", e))?;
        log.set_nonblocking(true)
            .map_err(|e| EngineError::Io("Set engine diagnostics nonblocking", e))?;
        let stdout: std::os::fd::OwnedFd = writer
            .try_clone()
            .map_err(|e| EngineError::Io("Duplicate engine diagnostic pipe", e))?
            .into();
        let stderr: std::os::fd::OwnedFd = writer.into();
        let mut command = configure_engine_command(config, private);
        command.stdout(stdout).stderr(stderr);
        let child = command
            .spawn()
            .map_err(|e| EngineError::Io("Launch Blue Engine executable", e))?;
        Ok(Self {
            child,
            log,
            output: LogTail::new(),
            reaped: false,
            hard_abort: false,
        })
    }

    pub(super) fn drain(&mut self) {
        let mut buffer = [0_u8; 4096];
        for _ in 0..8 {
            match self.log.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => self.output.push(&buffer[..n]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            }
        }
    }

    pub(super) fn take_output(&mut self) -> Vec<u8> {
        self.output.take_pending()
    }

    pub(super) fn output_snapshot(&self) -> String {
        self.output.snapshot()
    }

    pub(super) fn check(&mut self) -> Result<(), EngineError> {
        self.drain();
        match self.child.try_wait() {
            Ok(None) => Ok(()),
            Ok(Some(status)) => {
                self.reaped = true;
                self.drain();
                Err(EngineError::Exited {
                    status,
                    output: self.output.snapshot(),
                })
            }
            Err(e) => Err(EngineError::Io("Observe owned Blue Engine child", e)),
        }
    }

    pub(super) fn reap(&mut self) -> Result<(), EngineError> {
        self.drain();
        if self.reaped {
            return Ok(());
        }
        let status = self
            .child
            .try_wait()
            .map_err(|e| EngineError::Io("Poll Blue Engine exit", e))?;
        if status.is_none() && !self.hard_abort {
            // The engine handles SIGTERM and closes its own ZeroMQ binders.
            if let Ok(pid) = c_int::try_from(self.child.id()) {
                // SAFETY: Only this worker waits on the child. While unreaped the
                // PID cannot be reused even if the child exits before this call.
                unsafe { kill(pid, SIGTERM) };
            }
            let deadline = Instant::now() + CLEANUP;
            while Instant::now() < deadline {
                self.drain();
                if self
                    .child
                    .try_wait()
                    .map_err(|e| EngineError::Io("Poll Blue Engine exit", e))?
                    .is_some()
                {
                    self.reaped = true;
                    return Ok(());
                }
                thread::sleep(TICK);
            }
        }
        if status.is_none() {
            let _ = self.child.kill();
        }
        self.child
            .wait()
            .map_err(|e| EngineError::Io("Reap Blue Engine child", e))?;
        self.reaped = true;
        Ok(())
    }
}
