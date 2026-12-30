//! The worker runs admission, one performance, then cleanup. A failed or
//! ambiguous request fences the REQ socket for the remainder of the launch.
//! A separately authenticated socket may resolve one ordered live write
//! by identity without retransmitting its payload.
mod automation;
mod clips;
mod delivery;
mod managed_input;
mod meters;
mod mixer;
mod mixer_sample;
pub(super) use mixer::{
    Startup as LiveMixerPreparation, routing::Startup as LiveRoutingPreparation,
};
mod orchestra;
mod parameters;
mod scheduled;
#[cfg(windows)]
mod staged_file;
#[cfg(windows)]
pub(crate) use staged_file::Identity as WindowsFileIdentity;
#[cfg(windows)]
pub use staged_file::{WindowsExportDirectory, WindowsPathIdentity};
mod stock;
mod track_media;
use super::{
    Action, Command, EngineConfig, EngineError, EngineProgram, EngineState, EngineTransport,
    GateCatalog, Lifecycle, Preparation, StartupFailure, StopReason, checked_deadline,
    protocol::{self, Request},
    zmq::{Api, Context, Socket},
};
use std::{
    collections::HashSet,
    ffi::{CString, OsString},
    fs::{self, DirBuilder, File},
    io::{self, Read},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::PathBuf,
    process::{Child, Command as Process, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};
#[cfg(unix)]
use std::{
    ffi::c_int,
    fs::Metadata,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, FileTypeExt, MetadataExt},
        net::UnixStream,
    },
};
#[cfg(windows)]
use std::{
    os::windows::{io::AsRawHandle, process::CommandExt},
    sync::Mutex,
    thread::JoinHandle,
};

const TICK: Duration = Duration::from_millis(5);
const POLL: Duration = Duration::from_millis(20);
const CLEANUP: Duration = Duration::from_millis(500);
const LOG_TAIL: usize = 8192;
#[cfg(unix)]
const SIGTERM: c_int = 15; // macOS and Linux signal.h
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(unix)]
unsafe extern "C" {
    fn kill(pid: c_int, signal: c_int) -> c_int;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResolvedTransport {
    #[cfg(unix)]
    UnixIpc,
    LoopbackTcp,
}

fn resolve_transport(transport: EngineTransport) -> ResolvedTransport {
    match transport {
        EngineTransport::PlatformDefault => {
            #[cfg(unix)]
            {
                ResolvedTransport::UnixIpc
            }
            #[cfg(not(unix))]
            {
                ResolvedTransport::LoopbackTcp
            }
        }
        #[cfg(unix)]
        EngineTransport::UnixIpc => ResolvedTransport::UnixIpc,
        EngineTransport::LoopbackTcp => ResolvedTransport::LoopbackTcp,
    }
}

fn allocate_tcp_pair() -> Result<(u16, u16), EngineError> {
    let control = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .map_err(|e| EngineError::Io("Allocate Blue Engine control TCP port", e))?;
    let events = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .map_err(|e| EngineError::Io("Allocate Blue Engine event TCP port", e))?;
    let control_port = control
        .local_addr()
        .map_err(|e| EngineError::Io("Inspect Blue Engine control TCP port", e))?
        .port();
    let pub_port = events
        .local_addr()
        .map_err(|e| EngineError::Io("Inspect Blue Engine event TCP port", e))?
        .port();
    drop((control, events));
    if control_port == 0 || pub_port == 0 || control_port == pub_port {
        return Err(EngineError::InvalidInput(
            "failed to allocate distinct non-zero loopback TCP ports".into(),
        ));
    }
    Ok((control_port, pub_port))
}

#[cfg(unix)]
fn random_writer() -> Result<[u8; 16], EngineError> {
    let mut writer = [0_u8; 16];
    File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut writer))
        .map_err(|e| EngineError::Io("Read Blue Engine launch identity", e))?;
    Ok(writer)
}

#[cfg(windows)]
fn random_writer() -> Result<[u8; 16], EngineError> {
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

fn endpoint_arg(endpoint: &CString) -> OsString {
    #[cfg(unix)]
    {
        OsString::from(std::ffi::OsStr::from_bytes(endpoint.to_bytes()))
    }
    #[cfg(not(unix))]
    {
        OsString::from(endpoint.to_str().expect("TCP endpoint is valid UTF-8"))
    }
}

struct BoundPath {
    path: PathBuf,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    #[cfg(windows)]
    identity: staged_file::Identity,
}

impl BoundPath {
    #[cfg(unix)]
    fn matches(&self) -> bool {
        fs::symlink_metadata(&self.path)
            .is_ok_and(|m| m.file_type().is_socket() && m.dev() == self.dev && m.ino() == self.ino)
    }

    fn remove_staged(&self) {
        #[cfg(unix)]
        if fs::symlink_metadata(&self.path)
            .is_ok_and(|m| m.is_file() && m.dev() == self.dev && m.ino() == self.ino)
        {
            let _ = fs::remove_file(&self.path);
        }
        #[cfg(windows)]
        let _ = self.identity.remove_if_same(&self.path);
    }
}

enum EndpointKind {
    #[cfg(unix)]
    Ipc {
        binding: Vec<BoundPath>,
    },
    LoopbackTcp {
        control_port: u16,
        pub_port: u16,
    },
}

struct Private {
    dir: PathBuf,
    name: String,
    writer: [u8; 16],
    endpoints: EndpointKind,
    // Pin each file through removal so its ID cannot be reused after unlink.
    track_copies: Vec<(BoundPath, File)>,
    mixer_samples: mixer_sample::Budget,
    child_reaped: bool,
    verified: bool,
}

impl Private {
    fn remember_recording(&mut self, path: PathBuf, file: &File) -> Result<(), EngineError> {
        let inspect = |e| EngineError::Io("Inspect private Track file", e);
        #[cfg(unix)]
        let staged = (
            bound_path(path, file.metadata().map_err(inspect)?),
            file.try_clone().map_err(inspect)?,
        );
        #[cfg(windows)]
        let staged = {
            let identity = staged_file::Identity::read(file).map_err(inspect)?;
            let retained = identity.retain(&path).map_err(inspect)?;
            (BoundPath { path, identity }, retained)
        };
        self.track_copies.push(staged);
        Ok(())
    }

    #[cfg(test)]
    fn new() -> Result<Self, EngineError> {
        Self::with_transport(EngineTransport::PlatformDefault)
    }

    fn with_transport(transport: EngineTransport) -> Result<Self, EngineError> {
        let writer = random_writer()?;
        // Keep the launch name and any IPC paths beneath the POSIX name limits.
        let name = format!("blue-{:032x}", u128::from_ne_bytes(writer));
        let dir = std::env::temp_dir()
            .canonicalize()
            .map_err(|e| EngineError::Io("Resolve Blue Engine private directory", e))?;
        // Avoid wasting 4 bytes of publish_track's wire path limit and keep
        // staged .orc/.probe and m*.wav paths conventional for Csound/libsndfile.
        #[cfg(windows)]
        let dir = super::normalize_windows_path(&dir);
        let dir = dir.join(&name[..25]);
        let endpoints = match resolve_transport(transport) {
            #[cfg(unix)]
            ResolvedTransport::UnixIpc => {
                if dir.join("c").as_os_str().as_bytes().len() > 100 {
                    return Err(EngineError::InvalidInput(
                        "temporary directory is too long for Unix IPC".into(),
                    ));
                }
                EndpointKind::Ipc {
                    binding: Vec::new(),
                }
            }
            ResolvedTransport::LoopbackTcp => {
                let (control_port, pub_port) = allocate_tcp_pair()?;
                EndpointKind::LoopbackTcp {
                    control_port,
                    pub_port,
                }
            }
        };
        let builder = &mut DirBuilder::new();
        #[cfg(unix)]
        builder.mode(0o700);
        builder
            .create(&dir)
            .map_err(|e| EngineError::Io("Create private Blue Engine directory", e))?;
        Ok(Self {
            dir,
            name,
            writer,
            endpoints,
            track_copies: Vec::new(),
            mixer_samples: Default::default(),
            child_reaped: true,
            verified: false,
        })
    }

    fn endpoint(&self, entry: &str) -> CString {
        match &self.endpoints {
            #[cfg(unix)]
            EndpointKind::Ipc { .. } => {
                let mut bytes = b"ipc://".to_vec();
                bytes.extend_from_slice(self.dir.join(entry).as_os_str().as_bytes());
                // Native paths cannot contain NUL.
                CString::new(bytes).expect("native IPC path has no NUL")
            }
            EndpointKind::LoopbackTcp {
                control_port,
                pub_port,
            } => {
                let port = match entry {
                    "c" => *control_port,
                    "p" => *pub_port,
                    other => panic!("unexpected endpoint entry: {other}"),
                };
                CString::new(format!("tcp://127.0.0.1:{port}"))
                    .expect("numeric TCP endpoint has no NUL")
            }
        }
    }

    fn bound(&mut self) -> Result<bool, EngineError> {
        match &mut self.endpoints {
            #[cfg(unix)]
            EndpointKind::Ipc { binding } => {
                let mut bindings = Vec::with_capacity(2);
                for entry in ["c", "p"] {
                    let path = self.dir.join(entry);
                    match fs::symlink_metadata(&path) {
                        Ok(m) if m.file_type().is_socket() => bindings.push(bound_path(path, m)),
                        Ok(_) => return Err(EngineError::WrongPeer),
                        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
                        Err(e) => {
                            return Err(EngineError::Io("Inspect Blue Engine IPC endpoint", e));
                        }
                    }
                }
                *binding = bindings;
                Ok(true)
            }
            EndpointKind::LoopbackTcp {
                control_port,
                pub_port,
            } => {
                for port in [*control_port, *pub_port] {
                    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
                    match TcpStream::connect_timeout(&addr, TICK) {
                        Ok(stream) => drop(stream),
                        Err(e)
                            if matches!(
                                e.kind(),
                                io::ErrorKind::ConnectionRefused
                                    | io::ErrorKind::TimedOut
                                    | io::ErrorKind::WouldBlock
                                    | io::ErrorKind::Interrupted
                            ) =>
                        {
                            return Ok(false);
                        }
                        Err(e) => {
                            return Err(EngineError::Io("Probe Blue Engine TCP endpoint", e));
                        }
                    }
                }
                Ok(true)
            }
        }
    }

    fn unchanged(&self) -> Result<(), EngineError> {
        match &self.endpoints {
            #[cfg(unix)]
            EndpointKind::Ipc { binding } => {
                if binding.iter().all(BoundPath::matches) {
                    Ok(())
                } else {
                    Err(EngineError::WrongPeer)
                }
            }
            // Loopback TCP peer identity is enforced by Request::LaunchName + child.check().
            EndpointKind::LoopbackTcp { .. } => Ok(()),
        }
    }
}

#[cfg(unix)]
fn bound_path(path: PathBuf, metadata: Metadata) -> BoundPath {
    BoundPath {
        path,
        dev: metadata.dev(),
        ino: metadata.ino(),
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        // libzmq normally removes its own names on orderly exit. For a
        // forced exit remove only the previously verified socket files.
        #[cfg(unix)]
        if self.verified
            && let EndpointKind::Ipc { binding } = &self.endpoints
        {
            for entry in binding {
                if entry.matches() {
                    let _ = fs::remove_file(&entry.path);
                }
            }
        }
        // Reader paths belong to the process lifetime, including admission
        // failure and releasing voices. Leave them in place on a reap error.
        if self.child_reaped {
            for (file, _original) in self.track_copies.drain(..) {
                file.remove_staged();
            }
        }
        // In particular, never recursively remove a changed/foreign endpoint.
        let _ = fs::remove_dir(&self.dir);
    }
}

fn performance_options(
    config: &EngineConfig,
    fast_capture: bool,
) -> Result<Vec<String>, EngineError> {
    let capture = config.capture_path.is_some();
    if config.project.is_some() && !capture {
        let mut options = vec!["-d".into(), "-+msg_color=0".into()];
        options.extend(config.realtime_output.options()?);
        return Ok(options);
    }
    let output = if capture && !config.paced_capture && fast_capture {
        "-n"
    } else {
        "-odac"
    };
    Ok(["-+rtaudio=null", "-+rtmidi=null", "-d", output]
        .map(str::to_owned)
        .to_vec())
}

#[test]
fn managed_playback_options_do_not_leak_device_preferences_into_proof_runs() {
    let mut config = EngineConfig::new("engine".into(), "zmq".into());
    config.realtime_output = super::audio_io::RealtimeOutput {
        module: Some("auhal".into()),
        device: "dac1".into(),
        identity: Some(super::audio_io::OutputIdentity {
            display_name: "Interface".into(),
            interface_name: None,
            max_channels: None,
        }),
    };
    let proof = ["-+rtaudio=null", "-+rtmidi=null", "-d", "-odac"];
    assert_eq!(performance_options(&config, true).unwrap(), proof);
    config.project = Some(Default::default());
    assert_eq!(
        performance_options(&config, true).unwrap(),
        ["-d", "-+msg_color=0", "-+rtaudio=auhal", "-odac1"]
    );
    config.realtime_output.device = "unexpected.wav".into();
    assert!(performance_options(&config, true).is_err());
    config.capture_path = Some("capture.pcm".into());
    assert_eq!(performance_options(&config, true).unwrap()[3], "-n");
    config.paced_capture = true;
    assert_eq!(performance_options(&config, true).unwrap(), proof);
}

struct LogTail {
    tail: Vec<u8>,
    pending: usize,
}

impl LogTail {
    fn new() -> Self {
        Self {
            tail: Vec::new(),
            pending: 0,
        }
    }

    fn push(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let trim = (self.tail.len() + bytes.len()).saturating_sub(LOG_TAIL);
        if trim >= self.tail.len() {
            self.tail.clear();
            let skip = bytes.len().saturating_sub(LOG_TAIL);
            self.tail.extend_from_slice(&bytes[skip..]);
        } else {
            self.tail.drain(..trim);
            self.tail.extend_from_slice(bytes);
        }
        self.pending = (self.pending + bytes.len()).min(self.tail.len());
    }

    fn take_pending(&mut self) -> Vec<u8> {
        let start = self.tail.len() - self.pending;
        let out = self.tail[start..].to_vec();
        self.pending = 0;
        out
    }

    fn snapshot(&self) -> String {
        String::from_utf8_lossy(&self.tail).into_owned()
    }
}

fn configure_engine_command(config: &EngineConfig, private: &Private) -> Process {
    let control = private.endpoint("c");
    let publish = private.endpoint("p");
    let mut command = Process::new(&config.executable);
    command
        .arg("--control-endpoint")
        .arg(endpoint_arg(&control))
        .arg("--pub-endpoint")
        .arg(endpoint_arg(&publish))
        .arg("--shm")
        .arg(&private.name)
        .arg("--disable-shared-memory")
        .arg("--disable-thread-priority-elevation")
        .arg("--owner-pid")
        .arg(std::process::id().to_string())
        .env("CSOUND7RC", "");
    if matches!(private.endpoints, EndpointKind::LoopbackTcp { .. }) {
        command.arg("--curve-stdin-v1").stdin(Stdio::piped());
    } else {
        command.stdin(Stdio::null());
    }
    super::clear_engine_profiles(&mut command);
    if let Some(directory) = &config.working_directory {
        command.current_dir(directory);
    }
    if let Some(library) = &config.csound_library {
        command.env("LIBCSOUND_PATH", library);
    }
    if let Some(path) = &config.capture_path {
        if config.paced_capture {
            command.env("BLUE_EXAMPLE_MASTER_CAPTURE_PACED", "1");
        }
        command
            .env("BLUE_EXAMPLE_MASTER_CAPTURE_PATH", path)
            .env("BLUE_SHARED_PLAYBACK_TEST_PROFILE", "1");
    }
    command
}

#[cfg(unix)]
struct OwnedChild {
    child: Child,
    log: UnixStream,
    output: LogTail,
    reaped: bool,
    hard_abort: bool,
}

#[cfg(unix)]
impl OwnedChild {
    fn spawn(config: &EngineConfig, private: &Private) -> Result<Self, EngineError> {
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

    fn drain(&mut self) {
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

    fn take_output(&mut self) -> Vec<u8> {
        self.output.take_pending()
    }

    fn output_snapshot(&self) -> String {
        self.output.snapshot()
    }

    fn check(&mut self) -> Result<(), EngineError> {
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

    fn reap(&mut self) -> Result<(), EngineError> {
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

#[cfg(windows)]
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

#[cfg(windows)]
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

#[cfg(windows)]
struct OwnedChild {
    child: Child,
    output: Arc<Mutex<LogTail>>,
    stop_readers: Arc<AtomicBool>,
    readers: Vec<JoinHandle<()>>,
    reaped: bool,
    // Set by shared peer checks on fatal errors; Windows always terminates
    // directly after Peer::cleanup() has sent Stop/Destroy.
    #[allow(dead_code)]
    hard_abort: bool,
}

#[cfg(windows)]
impl OwnedChild {
    fn spawn(config: &EngineConfig, private: &Private) -> Result<Self, EngineError> {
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

    fn drain(&mut self) {}

    fn join_readers(&mut self) {
        self.stop_readers.store(true, Ordering::Release);
        for handle in self.readers.drain(..) {
            let _ = handle.join();
        }
    }

    fn take_output(&mut self) -> Vec<u8> {
        self.output
            .lock()
            .map(|mut tail| tail.take_pending())
            .unwrap_or_default()
    }

    fn output_snapshot(&self) -> String {
        self.output
            .lock()
            .map(|tail| tail.snapshot())
            .unwrap_or_default()
    }

    fn check(&mut self) -> Result<(), EngineError> {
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

    fn reap(&mut self) -> Result<(), EngineError> {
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

impl Drop for OwnedChild {
    fn drop(&mut self) {
        let _ = self.reap();
    }
}

struct Cancellation {
    superseded: Arc<AtomicBool>,
    dropped: Arc<AtomicBool>,
}

impl Cancellation {
    fn check(&self) -> Result<(), EngineError> {
        if self.superseded.load(Ordering::Acquire) || self.dropped.load(Ordering::Acquire) {
            Err(EngineError::Cancelled)
        } else {
            Ok(())
        }
    }
}

struct Peer<'a> {
    child: &'a mut OwnedChild,
    private: &'a mut Private,
    control: Socket<'a>,
    parameters: parameters::Reader<'a>,
    standby: Option<Socket<'a>>,
    writes: delivery::Writes,
    automations: automation::InstalledAutomations,
    gates: Option<GateCatalog>,
    scheduled: Option<scheduled::Session>,
    stock: Option<stock::Session>,
    mixer: Option<mixer::Session>,
    routing: Option<mixer::routing::Session>,
    clips: Option<clips::Session>,
    track_media: Option<track_media::Session>,
    input_capable: bool,
    evaluation_capable: bool,
    structural_orchestra: bool,
    pending_fence: bool,
    ordered_mixer_preview: bool,
    inserted_gain_automation: bool,
    audition_capable: bool,
    managed_input: Option<managed_input::Session>,
    events: Socket<'a>,
    response: Vec<u8>,
    deadline: Duration,
    cancellation: &'a Cancellation,
    clean: bool,
    created: bool,
    sequence: u64,
    event_sequence: u64,
    observations: super::observation::Observations,
    meters: meters::Meters,
    // The shared subscriber already owns a compiled manifest. Its return
    // slots change independently but consume exactly the same PUB frames.
    shared_returns: Option<meters::Meters>,
    meter_buffer: Vec<u8>,
}

impl<'a> Peer<'a> {
    fn connect(
        context: &'a Context<'a>,
        child: &mut OwnedChild,
        private: &mut Private,
        cancellation: &Cancellation,
        deadline: Instant,
    ) -> Result<(Socket<'a>, Socket<'a>), EngineError> {
        loop {
            cancellation.check()?;
            child.check()?;
            if private.bound()? {
                break;
            }
            if Instant::now() >= deadline {
                return Err(EngineError::Timeout("private endpoint startup"));
            }
            thread::sleep(TICK);
        }
        let control = context.socket(false, &private.endpoint("c"))?;
        let events = context.socket(true, &private.endpoint("p"))?;
        Ok((control, events))
    }

    fn new(
        (control, events): (Socket<'a>, Socket<'a>),
        child: &'a mut OwnedChild,
        private: &'a mut Private,
        cancellation: &'a Cancellation,
        request_timeout: Duration,
    ) -> Self {
        Self {
            child,
            private,
            control,
            parameters: Default::default(),
            standby: None,
            writes: Default::default(),
            automations: Default::default(),
            gates: None,
            scheduled: None,
            stock: None,
            mixer: None,
            routing: None,
            clips: None,
            track_media: None,
            input_capable: false,
            evaluation_capable: false,
            structural_orchestra: false,
            pending_fence: false,
            ordered_mixer_preview: false,
            inserted_gain_automation: false,
            audition_capable: false,
            managed_input: None,
            events,
            response: vec![0; protocol::MAX_REPLY],
            deadline: request_timeout,
            cancellation,
            clean: true,
            created: false,
            sequence: 0,
            event_sequence: 0,
            observations: Default::default(),
            meters: Default::default(),
            shared_returns: None,
            meter_buffer: vec![0; meters::INITIAL_BUFFER],
        }
    }

    fn check(
        &mut self,
        cleanup: bool,
        deadline: Instant,
        operation: &'static str,
    ) -> Result<(), EngineError> {
        if !cleanup {
            self.cancellation.check()?;
        }
        self.child.check()?;
        if let Err(error) = self.private.unchanged() {
            // A graceful libzmq shutdown may unlink its original bind path.
            // Preserve a replacement socket by killing just the owned child.
            self.child.hard_abort = true;
            return Err(error);
        }
        if Instant::now() >= deadline {
            return Err(EngineError::Timeout(operation));
        }
        Ok(())
    }

    fn request(
        &mut self,
        kind: Request,
        payload: &[u8],
        deadline: Instant,
        cleanup: bool,
    ) -> Result<&[u8], EngineError> {
        self.request_while(kind, payload, deadline, cleanup, &|| true, TICK)?
            .ok_or(EngineError::Protocol(
                "unconditional engine request withdrawn",
            ))
    }

    fn request_while(
        &mut self,
        kind: Request,
        payload: &[u8],
        deadline: Instant,
        cleanup: bool,
        can_send: &dyn Fn() -> bool,
        tick: Duration,
    ) -> Result<Option<&[u8]>, EngineError> {
        let message = protocol::request(kind, payload)?;
        let was_clean = self.clean;
        // Any unresolved request poisons the old socket. A new request is
        // never used to recover or retry a mutation.
        self.clean = false;
        loop {
            self.check(cleanup, deadline, kind.name())?;
            if !can_send() {
                // Nonblocking send has not accepted any bytes. Restore the
                // previous socket state even after any would-block attempts.
                self.clean = was_clean;
                return Ok(None);
            }
            if self.control.send(&message)? {
                break;
            }
            thread::sleep(tick);
        }
        loop {
            self.check(cleanup, deadline, kind.name())?;
            if let Some(n) = self.control.recv(&mut self.response)? {
                if self.control.more()? {
                    return Err(EngineError::Protocol("multipart REQ reply"));
                }
                self.check(cleanup, deadline, kind.name())?;
                let result = protocol::reply(kind, &self.response[..n]);
                self.clean = result.is_ok() || matches!(result, Err(EngineError::Rejected { .. }));
                return result.map(Some);
            }
            thread::sleep(tick);
        }
    }

    fn send(
        &mut self,
        kind: Request,
        payload: &[u8],
        deadline: Instant,
    ) -> Result<&[u8], EngineError> {
        self.request(
            kind,
            payload,
            deadline.min(Instant::now() + self.deadline),
            false,
        )
    }

    fn retire_meters(&mut self) {
        let now = Instant::now();
        self.meters.retire(now);
        if let Some(returns) = &mut self.shared_returns {
            returns.retire(now);
        }
    }

    fn drain_events(&mut self) -> Result<(), EngineError> {
        let mut topic = [0; 16];
        let mut payload = [0; protocol::MAX_EVENT];
        let started = Instant::now();
        // PUB is advisory. It cannot authenticate a child or establish a
        // terminal outcome. Every published state is checked through REQ.
        for _ in 0..8 {
            let Some(topic_len) = self.events.recv(&mut topic)? else {
                break;
            };
            let meters = match &topic[..topic_len] {
                topic if topic == protocol::TOPIC => false,
                topic if topic == protocol::METERS_TOPIC => true,
                _ => return Err(EngineError::Protocol("unexpected event topic")),
            };
            if !self.events.more()? {
                return Err(EngineError::Protocol("missing event payload"));
            }
            if meters {
                // A frame larger than the buffer is consumed and retired;
                // libzmq reports its original size so the buffer can grow.
                let size = self
                    .events
                    .recv_meter(&mut self.meter_buffer)?
                    .ok_or(EngineError::Protocol("missing event payload"))?;
                if self.events.more()? {
                    return Err(EngineError::Protocol("unexpected event frames"));
                }
                if meters::grow_buffer(&mut self.meter_buffer, size) {
                    // The consumed frame was incomplete, so its readings and
                    // any pending window retire like any other defect.
                    self.meters.unreadable();
                    if let Some(returns) = &mut self.shared_returns {
                        returns.unreadable();
                    }
                } else {
                    // A well-framed but unusable frame can never invalidate
                    // the pass; it only retires the shared readings.
                    self.meters
                        .publish_frame(&self.meter_buffer[..size], self.shared_returns.as_mut());
                }
                continue;
            }
            let len = self
                .events
                .recv(&mut payload)?
                .ok_or(EngineError::Protocol("missing event payload"))?;
            if self.events.more()? {
                return Err(EngineError::Protocol("unexpected event frames"));
            }
            let event = protocol::event(&topic[..topic_len], &payload[..len])?;
            self.event_sequence = self.event_sequence.max(event.sequence);
        }
        self.meters.drained(started);
        if let Some(returns) = &mut self.shared_returns {
            returns.drained(started);
        }
        Ok(())
    }

    fn admit(
        &mut self,
        program: EngineProgram,
        config: &EngineConfig,
        context: &'a Context<'a>,
        preparation: Option<Preparation>,
        deadline: Instant,
    ) -> Result<EngineState, EngineError> {
        // One pass reads meters through one path.
        if let Some(manifest) = &config.shared_meters {
            if config
                .project
                .as_ref()
                .is_some_and(|output| output.meter_manifest.is_some())
            {
                return Err(EngineError::InvalidInput(
                    "A pass cannot read ordinary and shared meters together".into(),
                ));
            }
            self.meters.configure(manifest)?;
        }
        let mut expected = protocol::LAUNCH_QUERY.to_vec();
        expected.push(b':');
        expected.extend_from_slice(self.private.name.as_bytes());
        let capabilities =
            protocol::capabilities(self.send(Request::Capabilities, &[], deadline)?)?;
        if self.send(Request::LaunchName, protocol::LAUNCH_QUERY, deadline)? != expected {
            self.child.hard_abort = true;
            return Err(EngineError::WrongPeer);
        }
        // Local socket cleanup and remote mutation require distinct proofs.
        self.private.verified = true;
        let has = |name: &str| {
            capabilities["features"]
                .as_array()
                .is_some_and(|features| features.iter().any(|capability| capability == name))
        };
        self.structural_orchestra = has("live-orchestra-structural-v1");
        self.input_capable = has("project-input-v1");
        self.evaluation_capable = has("project-evaluate-v1");
        self.pending_fence = has("runtime-score-shared-pending-fence-v1");
        self.ordered_mixer_preview = has("ordered-mixer-preview-v1");
        self.inserted_gain_automation = self.ordered_mixer_preview
            && has("automation-v1")
            && has("live-mixer-route-automation-handoff-v1")
            && has("live-mixer-route-automation-v1");
        self.audition_capable = has("runtime-score-shared-audition-v1");
        let input_only = matches!(preparation, Some(Preparation::ManagedInput(_)));
        if input_only && !self.input_capable {
            return Err(EngineError::UnsupportedCapability(
                "The engine lacks managed project input",
            ));
        }
        let orchestra = matches!(
            preparation,
            Some(
                Preparation::LiveOrchestra(_)
                    | Preparation::Clips {
                        orchestra: Some(_),
                        ..
                    }
            )
        );
        let clips = matches!(preparation, Some(Preparation::Clips { .. }));
        if matches!(&preparation, Some(Preparation::Clips { score, .. }) if score.saved_subchannel_level().is_some())
            && !has("runtime-score-shared-launcher-automation-v1")
        {
            return Err(EngineError::UnsupportedCapability(
                "The engine lacks Clip-driven Subchannel automation",
            ));
        }
        let stock = matches!(preparation, Some(Preparation::Stock(_)));
        let track_media = matches!(preparation, Some(Preparation::TrackMedia(_)));
        let live_mixer = matches!(preparation, Some(Preparation::LiveMixer(_)));
        let live_routing = matches!(preparation, Some(Preparation::LiveRouting(_)));
        let shared = preparation.is_some() && !live_mixer && !live_routing;
        let routed_clips = matches!(
            preparation,
            Some(Preparation::Clips {
                routing: Some(_),
                ..
            })
        );
        if (live_routing || routed_clips)
            && program
                .channels
                .iter()
                .any(|c| mixer::reserved_control(&c.name))
        {
            return Err(EngineError::InvalidInput(
                "Compiled controls cannot claim private Mixer routing names.".into(),
            ));
        }
        if (live_routing || routed_clips)
            && (!has("qualified-live-mixer-start-v1")
                || !has("live-mixer-v2")
                || !has("live-mixer-routing-v1")
                || !has("live-mixer-instr-v1"))
        {
            return Err(EngineError::UnsupportedCapability(
                "The engine lacks qualified live mixer routing",
            ));
        }
        if live_mixer
            && (!has("qualified-live-mixer-start-v1")
                || !has("live-mixer-v2")
                || !has("live-mixer-instr-v1"))
        {
            return Err(EngineError::UnsupportedCapability(
                "The engine lacks qualified live mixer revisions",
            ));
        }
        if shared && !has("runtime-score-shared-v1") {
            return Err(EngineError::UnsupportedCapability(
                "shared Score playback is unavailable",
            ));
        }
        if clips && !has("runtime-score-shared-clip-phase-v1") {
            return Err(EngineError::UnsupportedCapability(
                "The engine lacks shared Clip feedback",
            ));
        }
        if orchestra && !has("live-orchestra-v1") {
            return Err(EngineError::UnsupportedCapability(
                "The engine lacks live Orchestra body replacement",
            ));
        }
        if stock && !has("runtime-score-shared-stock-v1") {
            return Err(EngineError::UnsupportedCapability(
                "The engine lacks shared stock Csound Score playback",
            ));
        }
        if (track_media || matches!(preparation, Some(Preparation::Clips { media: Some(_), .. })))
            && !has("runtime-score-wide-pfields-v1")
        {
            return Err(EngineError::UnsupportedCapability(
                "The engine lacks wide p-fields for prepared Track audio",
            ));
        }
        // A shared Score with a control catalog needs confirmed writes. Refuse
        // before Play so the ordinary writer can take the same edits.
        let catalog = !program.channels.is_empty() || self.gates.is_some();
        let scheduled = matches!(preparation, Some(Preparation::Scheduled(_)));
        if catalog
            && (scheduled || orchestra || track_media || clips)
            && (!has("batch-gate-writes-v1") || self.gates.is_some() && !has("batch-channels-v1"))
        {
            return Err(EngineError::UnsupportedCapability(
                "The engine lacks confirmed live writes for a shared Score",
            ));
        }
        if let Some(project) = &config.project
            && !shared
        {
            self.observations = super::observation::Observations::project(
                &capabilities,
                project.meter_manifest.as_deref(),
            )?;
        }
        if !stock && (!track_media || catalog) {
            self.negotiate_writes(
                &capabilities,
                context,
                &expected,
                shared || live_mixer || live_routing || clips,
                deadline,
            )?;
        }
        let route_automation = automation::RouteAutomation::negotiate(has, routed_clips);
        let writer = self.private.writer;
        let mut create = writer.to_vec();
        create.extend_from_slice(self.private.name.as_bytes());
        protocol::ack(self.send(Request::Create, &create, deadline)?)?;
        self.created = true;
        let mut options = performance_options(config, !stock && !track_media && !clips)?;
        if input_only {
            options.extend(["--omacro:BLUE_LIVE=1".into(), "--smacro:BLUE_LIVE=1".into()]);
        }
        for option in options {
            protocol::ack(self.send(Request::Option, option.as_bytes(), deadline)?)?;
        }
        // A definitive compiler refusal of the optional private voice
        // layout occurs before Play. Only that refusal may fall back to
        // the already qualified scheduled score after reaping this peer.
        match self.send(Request::Compile, program.orchestra.as_bytes(), deadline) {
            Err(EngineError::Rejected { .. }) if orchestra || routed_clips => {
                return Err(EngineError::UnsupportedCapability(if orchestra {
                    "Live Orchestra layout declined by compiler"
                } else {
                    EngineError::SHARED_MIXER_COMPILE_REFUSAL
                }));
            }
            result => protocol::ack(result?)?,
        }
        let layout = match preparation {
            Some(Preparation::Scheduled(score)) => {
                self.admit_scheduled(*score, &program, None, true, deadline)?;
                return self.state(deadline);
            }
            Some(Preparation::ManagedInput(score)) => {
                self.admit_scheduled(*score, &program, None, false, deadline)?;
                let status =
                    self.command_managed_input(super::managed_input::Action::Supported, deadline);
                match status {
                    Ok(super::managed_input::ResultValue::Supported(true)) => {}
                    Err(super::DeliveryError::Unresolved(error)) => return Err(error),
                    _ => {
                        return Err(EngineError::UnsupportedCapability(
                            "The installed orchestra cannot accept managed project input",
                        ));
                    }
                }
                return self.state(deadline);
            }
            Some(Preparation::LiveOrchestra(plan)) => {
                self.admit_scheduled(plan.score().clone(), &program, Some(*plan), true, deadline)?;
                return self.state(deadline);
            }
            Some(Preparation::Stock(score)) => {
                self.admit_stock(score, &program, deadline)?;
                return self.state(deadline);
            }
            Some(Preparation::TrackMedia(media)) => {
                self.admit_track_media(*media, &program, deadline)?;
                return self.state(deadline);
            }
            Some(Preparation::Clips {
                score,
                loop_range,
                media,
                routing,
                orchestra,
            }) => {
                if routing.is_some() {
                    self.meter_buffer.resize(meters::STEREO_BUFFER, 0);
                    self.shared_returns = config
                        .shared_meters
                        .as_ref()
                        .map(|_| meters::Meters::default());
                }
                let prepared = self.prepare_clips(*score, loop_range, media, &program, deadline);
                return clips::publish_prepared(prepared, |session, payload| {
                    self.publish_initial_clips(session, payload, deadline)?;
                    let state = self.state(deadline)?;
                    let state = match routing {
                        Some(startup) => {
                            self.admit_routing(*startup, state, route_automation, deadline)?
                        }
                        None => state,
                    };
                    if let Some(plan) = orchestra {
                        self.admit_shared_orchestra(*plan, deadline)?;
                    }
                    Ok(state)
                });
            }
            ordinary => ordinary,
        };
        let curves: Vec<_> = program
            .channels
            .iter()
            .filter_map(|control| {
                control
                    .automation
                    .as_ref()
                    .map(|curve| (control.name.as_str(), curve))
            })
            .collect();
        let mut installed = HashSet::new();
        for entries in curves.chunks(protocol::BATCH) {
            let ids = protocol::automation_reply(
                self.send(
                    Request::Automations,
                    &protocol::automations(entries),
                    deadline,
                )?,
                entries.len(),
                &mut installed,
            )?;
            self.automations.register(entries, ids);
        }
        protocol::ack(self.send(Request::Score, program.score.as_bytes(), deadline)?)?;
        // Csound publishes chnexport bindings during internal start. The
        // qualified request validates that table, seeds all values and only
        // then launches the performer. No SET_CHANNEL staging masks exports.
        if let Some(manifest) = config
            .project
            .as_ref()
            .and_then(|p| p.meter_manifest.as_deref())
        {
            protocol::ack(self.send(Request::PrepareMeters, manifest.as_bytes(), deadline)?)?;
        }
        let start = protocol::qualified_start(&writer, &program.channels);
        protocol::ack(self.send(Request::Start, &start, deadline)?)?;
        let state = self.state(deadline)?;
        if !matches!(state.lifecycle, Lifecycle::Running | Lifecycle::Stopped) {
            return Err(EngineError::Protocol(
                "START did not reach a performance state",
            ));
        }
        if config.project.is_some() && has("batch-channels-v1") {
            self.parameters.qualify(program.channels);
        }
        match layout {
            Some(Preparation::LiveMixer(startup)) => self.admit_mixer(startup, state, deadline),
            Some(Preparation::LiveRouting(startup)) => {
                self.admit_routing(startup, state, route_automation, deadline)
            }
            _ => Ok(state),
        }
    }

    /// Leave the replacement where the helper instrument reads it. The files
    /// go with this process's private directory.
    fn replacement_event(
        &mut self,
        replacement: &blue_data::project::MachineReplacement,
    ) -> Result<String, EngineError> {
        let mut paths = Vec::with_capacity(2);
        for (kind, text) in [("probe", &replacement.probe), ("orc", &replacement.commit)] {
            let path = self
                .private
                .dir
                .join(format!("apply-{}.{kind}", replacement.request()));
            let spelled = path
                .to_str()
                .filter(|path| !path.contains('\n'))
                .ok_or_else(|| {
                    EngineError::InvalidInput(
                        "The temporary directory can't be named in a Score".into(),
                    )
                })?
                .to_owned();
            let save = |e| EngineError::Io("Save replacement instruments", e);
            let mut file = File::create_new(&path).map_err(save)?;
            self.private.remember_recording(path, &file)?;
            std::io::Write::write_all(&mut file, text.as_bytes()).map_err(save)?;
            paths.push(spelled);
        }
        Ok(replacement.event(&paths[0], &paths[1]))
    }

    fn state(&mut self, deadline: Instant) -> Result<EngineState, EngineError> {
        let report = protocol::state_report(self.send(Request::State, &[], deadline)?)?;
        self.observations.poll(report, &mut self.sequence)
    }

    fn wait(&mut self, timeout: Duration) -> Result<EngineState, EngineError> {
        let deadline = checked_deadline(timeout)?;
        loop {
            self.drain_events()?;
            let state = self.state(deadline)?;
            if state.lifecycle == Lifecycle::Stopped {
                return match state.stop_reason {
                    StopReason::Completed => Ok(state),
                    _ => Err(EngineError::Performance(format!(
                        "engine stopped with {:?}",
                        state.stop_reason
                    ))),
                };
            }
            // Suppress an extra polling delay when PUB observed a transition
            // that the current REQ snapshot has not seen yet.
            if self.event_sequence <= state.sequence {
                thread::sleep(TICK);
            }
        }
    }

    fn actions(
        &mut self,
        input: Receiver<Command>,
        context: &'a Context<'a>,
    ) -> Result<(), EngineError> {
        loop {
            self.cancellation.check()?;
            self.check(
                false,
                Instant::now() + self.deadline,
                "monitor private endpoints",
            )?;
            self.drain_events()?;
            let command = match input.recv_timeout(POLL) {
                Ok(command) => command,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    // The session ends; no reading outlives this worker.
                    self.retire_meters();
                    return Ok(());
                }
            };
            let deadline = Instant::now() + self.deadline;
            let (action, answer) = match command {
                Command::ObserveAutomated(pass, names, until, answer) => {
                    let sample = self.observe_automated(context, pass, &names, until.min(deadline));
                    let _ = answer.send(sample);
                    continue;
                }
                Command::State(action, answer) => (action, answer),
                Command::ScheduledState(answer) => {
                    if self.track_media.is_some() {
                        let result = self.track_media_state(deadline)?;
                        let _ = answer.send(Ok(result));
                        continue;
                    }
                    if self.scheduled.is_none() {
                        let _ = answer.send(Err(EngineError::UnsupportedCapability(
                            "This pass has no shared Score transport",
                        )));
                        continue;
                    }
                    let result = self.scheduled_state(deadline)?;
                    let _ = answer.send(Ok(result));
                    continue;
                }
                Command::PauseScheduled(answer) => {
                    match self.pause_scheduled(deadline) {
                        result @ (Ok(_)
                        | Err(EngineError::InvalidInput(_))
                        | Err(EngineError::UnsupportedCapability(_))
                        | Err(EngineError::Rejected { .. })) => {
                            let _ = answer.send(result);
                        }
                        Err(error) => return Err(error),
                    }
                    continue;
                }
                Command::ResumeScheduled(answer) => {
                    match self.resume_scheduled(deadline) {
                        result @ (Ok(_)
                        | Err(EngineError::InvalidInput(_))
                        | Err(EngineError::UnsupportedCapability(_))
                        | Err(EngineError::Rejected { .. })) => {
                            let _ = answer.send(result);
                        }
                        Err(error) => return Err(error),
                    }
                    continue;
                }
                Command::PauseTrackMedia(answer) => {
                    match self.pause_track_media(deadline) {
                        result @ (Ok(_)
                        | Err(EngineError::InvalidInput(_))
                        | Err(EngineError::UnsupportedCapability(_))
                        | Err(EngineError::Rejected { .. })) => {
                            let _ = answer.send(result);
                        }
                        Err(error) => return Err(error),
                    }
                    continue;
                }
                Command::ResumeTrackMedia(answer) => {
                    match self.resume_track_media(deadline) {
                        result @ (Ok(_)
                        | Err(EngineError::InvalidInput(_))
                        | Err(EngineError::UnsupportedCapability(_))
                        | Err(EngineError::Rejected { .. })) => {
                            let _ = answer.send(result);
                        }
                        Err(error) => return Err(error),
                    }
                    continue;
                }
                Command::SupportsSharedAudition(answer) => {
                    let _ = answer.send(self.audition_capable);
                    continue;
                }
                Command::StartSharedAudition(score, answer) => {
                    match self.start_shared_audition(&score, deadline) {
                        result @ (Ok(_)
                        | Err(EngineError::InvalidInput(_))
                        | Err(EngineError::UnsupportedCapability(_))
                        | Err(EngineError::Rejected { .. })) => {
                            let _ = answer.send(result);
                        }
                        Err(error) => return Err(error),
                    }
                    continue;
                }
                Command::StopSharedAudition(answer) => {
                    match self.stop_shared_audition(deadline) {
                        result @ (Ok(())
                        | Err(EngineError::InvalidInput(_))
                        | Err(EngineError::UnsupportedCapability(_))
                        | Err(EngineError::Rejected { .. })) => {
                            let _ = answer.send(result);
                        }
                        Err(error) => return Err(error),
                    }
                    continue;
                }
                Command::ClipsState(answer) => {
                    if self.clips.is_none() {
                        let _ = answer.send(Err(EngineError::UnsupportedCapability(
                            "This pass has no shared Clip launcher",
                        )));
                    } else {
                        let state = self.clips_state(deadline)?;
                        let returns = self
                            .shared_returns
                            .as_mut()
                            .and_then(meters::Meters::take_dynamic);
                        let _ = answer.send(Ok((state, returns)));
                    }
                    continue;
                }
                Command::Clips(action, observed, answer) => {
                    let result = self.command_clips(action, observed.as_deref(), deadline);
                    if let Err(super::DeliveryError::Unresolved(error)) = result {
                        return Err(error);
                    }
                    let _ = answer.send(result);
                    continue;
                }
                Command::PublishClipsRevision(score, loop_range, answer) => {
                    let result = self.publish_clips_revision(*score, loop_range, deadline);
                    let fatal = matches!(result, Err(super::DeliveryError::Unresolved(_)));
                    let _ = answer.send(result);
                    if fatal {
                        return Ok(());
                    }
                    continue;
                }
                Command::ManagedInput(action, answer) => {
                    let result = self.command_managed_input(action, deadline);
                    let retire = matches!(result, Err(super::DeliveryError::Unresolved(_)));
                    let _ = answer.send(result);
                    if retire {
                        self.retire_meters();
                        return Ok(());
                    }
                    continue;
                }
                Command::Stock(action, answer) => {
                    match self.stock_action(action, deadline) {
                        result @ (Ok(_)
                        | Err(EngineError::InvalidInput(_))
                        | Err(EngineError::UnsupportedCapability(_))) => {
                            let _ = answer.send(result);
                        }
                        Err(error) => return Err(error),
                    }
                    continue;
                }
                Command::PublishMixer(revision, desired, candidate, answer) => {
                    let result = self.publish_mixer(revision, candidate, &desired, deadline);
                    let retire = matches!(result, Err(super::DeliveryError::Unresolved(_)));
                    let _ = answer.send(result);
                    if retire {
                        return Ok(());
                    }
                    continue;
                }
                Command::SharedOrchestraStates(answer) => {
                    match self.shared_orchestra_states(deadline) {
                        result @ (Ok(_) | Err(EngineError::UnsupportedCapability(_))) => {
                            let _ = answer.send(result);
                        }
                        Err(error) => return Err(error),
                    }
                    continue;
                }
                Command::ReplaceSharedOrchestra(candidate, desired, answer) => {
                    let result = self.replace_shared_orchestra(&candidate, &desired, deadline);
                    let retire = matches!(result, Err(super::DeliveryError::Unresolved(_)));
                    let _ = answer.send(result);
                    if retire {
                        return Ok(());
                    }
                    continue;
                }
                Command::ReplaceOrchestra(candidate, desired, answer) => {
                    let result = self.replace_orchestra(candidate, &desired, deadline);
                    let retire = matches!(result, Err(super::DeliveryError::Unresolved(_)));
                    let _ = answer.send(result);
                    if retire {
                        return Ok(());
                    }
                    continue;
                }
                Command::PublishRouting(revision, desired, edit, answer) => {
                    let result = self.publish_routing(revision, edit, &desired, deadline);
                    let retire = matches!(result, Err(super::DeliveryError::Unresolved(_)));
                    let _ = answer.send(result);
                    if retire {
                        return Ok(());
                    }
                    continue;
                }
                Command::WriteMixerRoutingControl(control, value, answer) => {
                    let result = self.write_mixer_routing_control(control, value, deadline);
                    let retire = matches!(result, Err(super::DeliveryError::Unresolved(_)));
                    let _ = answer.send(result);
                    if retire {
                        return Ok(());
                    }
                    continue;
                }
                Command::PublishScheduled(candidate, answer) => {
                    let result = self.publish_scheduled(*candidate, deadline);
                    let retire = matches!(result, Err(super::DeliveryError::Unresolved(_)));
                    let _ = answer.send(result);
                    if retire {
                        return Ok(());
                    }
                    continue;
                }
                Command::Delivery(action, answer) => {
                    let result = self.deliver(action, deadline);
                    let retire = matches!(result, Err(super::DeliveryError::Unresolved(_)));
                    let _ = answer.send(result);
                    if retire {
                        return Ok(());
                    }
                    continue;
                }
            };
            let result = match action {
                Action::State => {
                    let mut state = self.state(deadline)?;
                    state.output = self.child.take_output();
                    if let Some(bytes) = self.observations.meter_request() {
                        // Keep transport and peer errors fatal. A well-framed
                        // but unusable meter reply cannot invalidate the Score.
                        let window = match self.send(Request::ReadMeters, &bytes, deadline) {
                            Ok(reply) => {
                                let payload = reply.to_vec();
                                self.observations.meter_reply(&payload).ok()
                            }
                            Err(EngineError::Rejected { .. }) => None,
                            Err(error) => return Err(error),
                        };
                        if let Some(reading) = window {
                            state.meters = reading;
                            if state.running {
                                state.dynamic_meters = self.meters.take_dynamic();
                            }
                        } else {
                            self.meters = meters::Meters::default();
                            self.observations.disable_meters();
                            state.meters_unavailable = true;
                        }
                    } else {
                        // A shared session has no meter request to send. The
                        // live-input session is observed through this state,
                        // so it reads the shared frames like every other.
                        let (meters, meters_unavailable) = self.meters.take();
                        state.meters = meters;
                        state.meters_unavailable = meters_unavailable;
                    }
                    Ok(state)
                }
                Action::Replace(replacement) => {
                    match self.replacement_event(&replacement).and_then(|event| {
                        self.send(Request::Score, event.as_bytes(), deadline)
                            .and_then(protocol::ack)
                    }) {
                        // Nothing was started. The pass goes on.
                        Err(
                            error @ (EngineError::Rejected { .. }
                            | EngineError::InvalidInput(_)
                            | EngineError::Io(..)),
                        ) => {
                            let _ = answer.send(Err(error));
                            continue;
                        }
                        reply => reply.and_then(|()| self.state(deadline)),
                    }
                }
                Action::Set(name, value) => {
                    if let Err(error) = protocol::validate_channel(&name, value) {
                        let _ = answer.send(Err(error));
                        continue;
                    }
                    match self.send(Request::Set, &protocol::channel_set(&name, value), deadline) {
                        Err(error @ EngineError::Rejected { .. }) => {
                            let _ = answer.send(Err(error));
                            continue;
                        }
                        reply => {
                            protocol::ack(reply?)?;
                            self.parameters.written(&name);
                            self.state(deadline)
                        }
                    }
                }
                Action::Wait(timeout) => self.wait(timeout),
                Action::Stop => {
                    self.stop_clips(deadline)?;
                    self.stop_stock(deadline)?;
                    self.stop_track_media(deadline)?;
                    self.stop_scheduled(deadline)?;
                    self.retire_meters();
                    let state = self.state(deadline)?;
                    let _ = answer.send(Ok(state));
                    return Ok(());
                }
            };
            // A fatal failure closes the reply channel. The caller joins and
            // receives the worker error only once cleanup is complete.
            let _ = answer.send(Ok(result?));
        }
    }

    fn cleanup(&mut self) -> Result<(), EngineError> {
        if !self.created || !self.clean {
            return Ok(());
        }
        // No new socket or reconnection is permitted. The established pipe
        // must still address the same verified endpoint for both mutations.
        let deadline = Instant::now() + CLEANUP;
        // Reconfirm launch identity just before the unscoped STOP/DESTROY.
        let expected = format!("launch-name-v1:{}", self.private.name);
        if self.request(Request::LaunchName, protocol::LAUNCH_QUERY, deadline, true)?
            != expected.as_bytes()
        {
            return Err(EngineError::WrongPeer);
        }
        protocol::ack(self.request(Request::Stop, &[], deadline, true)?)?;
        protocol::ack(self.request(Request::Destroy, &[], deadline, true)?)
    }
}

pub(super) fn run(
    config: EngineConfig,
    program: EngineProgram,
    gates: Option<GateCatalog>,
    preparation: Option<Preparation>,
    input: Receiver<Command>,
    report: SyncSender<String>,
    dropped: Arc<AtomicBool>,
) -> Result<(), EngineError> {
    let cancellation = Cancellation {
        superseded: config.cancelled.clone(),
        dropped,
    };
    cancellation.check()?;
    protocol::validate(&program)?;
    for path in [
        Some(&config.executable),
        Some(&config.zmq_library),
        config.csound_library.as_ref(),
        config.working_directory.as_ref(),
        config.capture_path.as_ref(),
    ]
    .into_iter()
    .flatten()
    {
        if !path.is_absolute() {
            return Err(EngineError::InvalidInput(
                "engine configuration paths must be absolute".into(),
            ));
        }
    }
    if let Some(library) = &config.csound_library {
        let metadata = fs::metadata(library)
            .map_err(|e| EngineError::Io("Inspect supplied Csound library", e))?;
        if !metadata.is_file() {
            return Err(EngineError::InvalidInput(
                "Csound library is not a file".into(),
            ));
        }
    }
    checked_deadline(config.request_timeout)?;
    let retry = |failure| {
        cancellation.check().is_ok()
            && config
                .startup_recovery
                .as_ref()
                .is_some_and(|startup| startup.retry(failure, &config.cancelled))
    };
    loop {
        cancellation.check()?;
        let deadline = checked_deadline(config.startup_timeout)?;
        let api = match Api::load(&config.zmq_library) {
            Ok(api) => api,
            Err(_) if retry(StartupFailure::Transport) => continue,
            Err(error) => return Err(error),
        };
        let mut context = api.context()?;
        let mut private = Private::with_transport(config.transport)?;
        let bootstrap = match private.endpoints {
            #[cfg(unix)]
            EndpointKind::Ipc { .. } => None,
            EndpointKind::LoopbackTcp { .. } => Some(context.enable_curve()?),
        };
        cancellation.check()?;
        let mut child = match OwnedChild::spawn(&config, &private) {
            Ok(child) => child,
            Err(_) if retry(StartupFailure::Launch) => continue,
            Err(error) => return Err(error),
        };
        private.child_reaped = false;
        if let Some(keys) = bootstrap {
            // OwnedChild reaps on any pipe failure, before connecting either socket.
            let pipe = child.child.stdin.take().ok_or(EngineError::Protocol(
                "missing Blue Engine CURVE bootstrap pipe",
            ))?;
            keys.send(pipe)
                .map_err(|e| EngineError::Io("Send Blue Engine CURVE bootstrap", e))?;
        }
        let outcome = {
            let sockets =
                match Peer::connect(&context, &mut child, &mut private, &cancellation, deadline) {
                    Ok(sockets) => sockets,
                    Err(error) => {
                        child.reap()?;
                        private.child_reaped = true;
                        drop(child);
                        drop(private);
                        let failure = match error {
                            EngineError::Timeout(_) => StartupFailure::EndpointTimeout,
                            EngineError::Exited { .. } => StartupFailure::Exited,
                            EngineError::Transport(_) | EngineError::Io(..) => {
                                StartupFailure::Transport
                            }
                            _ => return Err(error),
                        };
                        if retry(failure) {
                            continue;
                        }
                        return Err(error);
                    }
                };
            // Close across all configuration clones before sending even a
            // capability query. No later failure can replay admission.
            if let Some(startup) = &config.startup_recovery
                && !startup.admit()
            {
                return Err(EngineError::Cancelled);
            }
            let mut peer = Peer::new(
                sockets,
                &mut child,
                &mut private,
                &cancellation,
                config.request_timeout,
            );
            peer.gates = gates;
            let outcome = peer
                .admit(program, &config, &context, preparation, deadline)
                .and_then(|_| {
                    if report.send(peer.private.name.clone()).is_ok() {
                        if let Some(startup) = &config.startup_recovery {
                            startup.confirmed();
                        }
                        peer.actions(input, &context)
                    } else {
                        Ok(())
                    }
                });
            let outcome = outcome.map_err(|mut error| {
                if config.project.is_some() {
                    peer.child.drain();
                    if let EngineError::Performance(message)
                    | EngineError::CsoundErrors { message, .. }
                    | EngineError::Rejected { message, .. } = &mut error
                    {
                        message.push('\n');
                        message.push_str(&peer.child.output_snapshot());
                    }
                }
                error
            });
            // Preserve the main diagnostic over a secondary teardown error.
            let cleanup = peer.cleanup();
            if peer.private.unchanged().is_err() {
                peer.child.hard_abort = true;
            }
            outcome.and(cleanup)
        };
        // A fallback is safe only after confirmed child exit.
        child.reap()?;
        private.child_reaped = true;
        break outcome;
    }
}

#[cfg(test)]
mod tests;
