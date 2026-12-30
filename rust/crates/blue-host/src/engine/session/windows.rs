//! Windows launch identity, bounded diagnostic readers and owned process teardown.
use super::{
    EngineConfig, EngineError, LOG_TAIL, LogTail, Private, TICK, configure_engine_command,
};
use std::{
    io::{self, Read},
    os::windows::{io::AsRawHandle, process::CommandExt},
    process::{Child, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(super) fn random_writer() -> Result<[u8; 16], EngineError> {
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(
            algorithm: *mut std::ffi::c_void,
            buffer: *mut u8,
            count: u32,
            flags: u32,
        ) -> i32;
    }
    let mut writer = [0_u8; 16];
    // SAFETY: writer is a valid writable 16-byte buffer; null algorithm with
    // BCRYPT_USE_SYSTEM_PREFERRED_RNG selects the system CSPRNG.
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            writer.as_mut_ptr(),
            writer.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        return Err(EngineError::Io(
            "Read Blue Engine launch identity",
            io::Error::other(format!(
                "BCryptGenRandom failed with NTSTATUS 0x{status:08x}"
            )),
        ));
    }
    Ok(writer)
}

fn peek_pipe_available(pipe: &impl AsRawHandle) -> io::Result<usize> {
    use std::{ffi::c_void, ptr::null_mut};
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn PeekNamedPipe(
            pipe: *mut c_void,
            buffer: *mut c_void,
            size: u32,
            read: *mut u32,
            available: *mut u32,
            remaining: *mut u32,
        ) -> i32;
    }
    let mut count = 0;
    // SAFETY: The borrowed child pipe is live and count is a writable DWORD.
    // Peek requests only the available byte count without copying data.
    if unsafe {
        PeekNamedPipe(
            pipe.as_raw_handle(),
            null_mut(),
            0,
            null_mut(),
            &mut count,
            null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(count as usize)
}

fn spawn_log_reader<R: Read + AsRawHandle + Send + 'static>(
    mut reader: R,
    output: Arc<Mutex<LogTail>>,
    stop: Arc<AtomicBool>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut buffer = [0_u8; 4096];
        let mut post_stop_bytes: usize = 0;
        loop {
            let stopping = stop.load(Ordering::Acquire);
            if stopping && post_stop_bytes >= LOG_TAIL {
                break;
            }
            match peek_pipe_available(&reader) {
                Ok(0) => {
                    if stopping {
                        break;
                    }
                    thread::sleep(TICK);
                }
                Ok(avail) => {
                    let budget = if stopping {
                        LOG_TAIL - post_stop_bytes
                    } else {
                        buffer.len()
                    };
                    let size = avail.min(buffer.len()).min(budget);
                    match reader.read(&mut buffer[..size]) {
                        Ok(0) => break,
                        Ok(n) => {
                            if let Ok(mut tail) = output.lock() {
                                tail.push(&buffer[..n]);
                            }
                            if stopping {
                                post_stop_bytes = post_stop_bytes.saturating_add(n);
                            }
                        }
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        Err(_) => break,
                    }
                }
                Err(_) => break,
            }
        }
    })
}

pub(super) struct OwnedChild {
    pub(super) child: Child,
    output: Arc<Mutex<LogTail>>,
    stop_readers: Arc<AtomicBool>,
    readers: Vec<JoinHandle<()>>,
    reaped: bool,
    // Set by shared peer checks on fatal errors; Windows always terminates
    // directly after Peer::cleanup() has sent Stop/Destroy.
    #[allow(dead_code)]
    pub(super) hard_abort: bool,
}

impl OwnedChild {
    pub(super) fn spawn(config: &EngineConfig, private: &Private) -> Result<Self, EngineError> {
        let mut command = configure_engine_command(config, private);
        command
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .creation_flags(CREATE_NO_WINDOW);
        let mut child = command
            .spawn()
            .map_err(|e| EngineError::Io("Launch Blue Engine executable", e))?;
        let output = Arc::new(Mutex::new(LogTail::new()));
        let stop_readers = Arc::new(AtomicBool::new(false));
        let mut readers = Vec::with_capacity(2);
        if let Some(stdout) = child.stdout.take() {
            readers.push(spawn_log_reader(
                stdout,
                Arc::clone(&output),
                Arc::clone(&stop_readers),
            ));
        }
        if let Some(stderr) = child.stderr.take() {
            readers.push(spawn_log_reader(
                stderr,
                Arc::clone(&output),
                Arc::clone(&stop_readers),
            ));
        }
        Ok(Self {
            child,
            output,
            stop_readers,
            readers,
            reaped: false,
            hard_abort: false,
        })
    }

    pub(super) fn drain(&mut self) {}

    fn join_readers(&mut self) {
        self.stop_readers.store(true, Ordering::Release);
        for handle in self.readers.drain(..) {
            let _ = handle.join();
        }
    }

    pub(super) fn take_output(&mut self) -> Vec<u8> {
        self.output
            .lock()
            .map(|mut tail| tail.take_pending())
            .unwrap_or_default()
    }

    pub(super) fn output_snapshot(&self) -> String {
        self.output
            .lock()
            .map(|tail| tail.snapshot())
            .unwrap_or_default()
    }

    pub(super) fn check(&mut self) -> Result<(), EngineError> {
        match self.child.try_wait() {
            Ok(None) => Ok(()),
            Ok(Some(status)) => {
                self.reaped = true;
                self.join_readers();
                Err(EngineError::Exited {
                    status,
                    output: self.output_snapshot(),
                })
            }
            Err(e) => Err(EngineError::Io("Observe owned Blue Engine child", e)),
        }
    }

    pub(super) fn reap(&mut self) -> Result<(), EngineError> {
        if self.reaped {
            self.join_readers();
            return Ok(());
        }
        let status = self
            .child
            .try_wait()
            .map_err(|e| EngineError::Io("Poll Blue Engine exit", e))?;
        // Peer::cleanup() has already sent LaunchName, Stop, and Destroy;
        // blue-engine.exe stays in its IPC loop until terminated.
        if status.is_none() {
            let _ = self.child.kill();
        }
        self.child
            .wait()
            .map_err(|e| EngineError::Io("Reap Blue Engine child", e))?;
        self.reaped = true;
        self.join_readers();
        Ok(())
    }
}
