//! Narrow dynamic binding to the public libzmq 4.3.5 C ABI. The caller supplies
//! the library path and keeps all sockets and their context on the worker.
//! Neither Cargo nor the bundle links or ships this optional library.
use super::{EngineError, protocol};
#[cfg(unix)]
use std::ffi::CString;
#[cfg(windows)]
use std::io;
use std::{
    ffi::{CStr, c_char, c_int, c_void},
    path::Path,
    ptr::NonNull,
};

#[cfg(unix)]
use std::os::unix::ffi::OsStrExt;
#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

#[cfg(unix)]
const RTLD_NOW: c_int = 2;
const SUB: c_int = 2;
const REQ: c_int = 3;
const DONTWAIT: c_int = 1;
const SUBSCRIBE: c_int = 6;
const RCVMORE: c_int = 13;
const LINGER: c_int = 17;
const RECONNECT_IVL: c_int = 18;
const MAXMSGSIZE: c_int = 22;
const SNDHWM: c_int = 23;
const RCVHWM: c_int = 24;
const IMMEDIATE: c_int = 39;
const CURVE_PUBLICKEY: c_int = 48;
const CURVE_SECRETKEY: c_int = 49;
const CURVE_SERVERKEY: c_int = 50;

// zmq_curve_keypair returns two 40-character Z85 strings, each with a trailing NUL.
// Never derive Debug for these launch-local credentials or put them on EngineConfig.
type CurveKey = [u8; 41];

struct CurveClient {
    public: CurveKey,
    secret: CurveKey,
    server: CurveKey,
}

pub(super) struct CurveBootstrap {
    server_secret: CurveKey,
    client_public: CurveKey,
}

impl CurveBootstrap {
    // Consume the pipe and the server credentials before waiting for readiness.
    pub(super) fn send(self, mut pipe: impl std::io::Write) -> std::io::Result<()> {
        pipe.write_all(&self.server_secret[..40])?;
        pipe.write_all(&self.client_public[..40])
    }
}

// libzmq's `zmq_errno()` returns POSIX/CRT errno values rather than Win32
// `GetLastError()` codes, so Windows must not pass them through
// `io::Error::from_raw_os_error`.
#[cfg(target_os = "macos")]
const EAGAIN: c_int = 35;
#[cfg(any(target_os = "linux", windows))]
const EAGAIN: c_int = 11;
#[cfg(target_os = "macos")]
const EWOULDBLOCK: c_int = 35;
#[cfg(target_os = "linux")]
const EWOULDBLOCK: c_int = 11;
#[cfg(windows)]
const EWOULDBLOCK: c_int = 140;
const EINTR: c_int = 4;

fn is_would_block(errno: c_int) -> bool {
    errno == EAGAIN || errno == EWOULDBLOCK
}

fn is_interrupted(errno: c_int) -> bool {
    errno == EINTR
}

#[cfg(unix)]
#[cfg_attr(target_os = "linux", link(name = "dl"))]
unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
    fn dlclose(handle: *mut c_void) -> c_int;
}

#[cfg(windows)]
const LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR: u32 = 0x0000_0100;
#[cfg(windows)]
const LOAD_LIBRARY_SEARCH_DEFAULT_DIRS: u32 = 0x0000_1000;

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, proc_name: *const c_char) -> *mut c_void;
    fn FreeLibrary(module: *mut c_void) -> c_int;
    fn GetLastError() -> u32;
}

struct Library(NonNull<c_void>);

impl Library {
    fn open(path: &Path) -> Result<Self, EngineError> {
        if !path.is_absolute() {
            return Err(EngineError::InvalidInput(
                "libzmq path must be absolute".into(),
            ));
        }
        #[cfg(unix)]
        {
            let path = CString::new(path.as_os_str().as_bytes())
                .map_err(|_| EngineError::InvalidInput("NUL in libzmq path".into()))?;
            // SAFETY: path is terminated and lives through this call. The owning
            // Library closes the returned handle after its users have been dropped.
            unsafe {
                if let Some(handle) = NonNull::new(dlopen(path.as_ptr(), RTLD_NOW)) {
                    return Ok(Self(handle));
                }
                let error = dlerror();
                let message = if error.is_null() {
                    "could not open library".into()
                } else {
                    CStr::from_ptr(error).to_string_lossy().into_owned()
                };
                Err(EngineError::Transport(message))
            }
        }
        #[cfg(windows)]
        {
            let normalized = super::normalize_windows_path(path);
            let mut wide: Vec<u16> = normalized.as_os_str().encode_wide().collect();
            if wide.contains(&0) {
                return Err(EngineError::InvalidInput("NUL in libzmq path".into()));
            }
            // LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR rejects '/' with ERROR_INVALID_PARAMETER.
            for unit in &mut wide {
                if *unit == u16::from(b'/') {
                    *unit = u16::from(b'\\');
                }
            }
            wide.push(0);
            let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS;
            // SAFETY: wide is an absolute, NUL-terminated UTF-16 path living
            // through this call. Search flags allow sibling DLLs beside
            // libzmq to resolve. FreeLibrary runs after all users are dropped.
            unsafe {
                if let Some(handle) =
                    NonNull::new(LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), flags))
                {
                    return Ok(Self(handle));
                }
                let code = GetLastError();
                let message = io::Error::from_raw_os_error(code as i32).to_string();
                Err(EngineError::Transport(format!(
                    "LoadLibraryExW failed ({code}): {message}"
                )))
            }
        }
    }

    fn symbol(&self, name: &CStr) -> *mut c_void {
        // SAFETY: the library is open and `name` is NUL-terminated.
        #[cfg(unix)]
        unsafe {
            dlsym(self.0.as_ptr(), name.as_ptr())
        }
        #[cfg(windows)]
        unsafe {
            GetProcAddress(self.0.as_ptr(), name.as_ptr())
        }
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: this is the single owning handle and nothing borrows it now.
        #[cfg(unix)]
        unsafe {
            dlclose(self.0.as_ptr());
        }
        #[cfg(windows)]
        unsafe {
            FreeLibrary(self.0.as_ptr());
        }
    }
}

macro_rules! binding {
    ($library:expr, $symbol:literal, $signature:ty) => {{
        // SAFETY: the library is open, the name is nul-terminated, and each
        // signature below matches the named symbol in libzmq 4.3.5's zmq.h.
        // Both dlsym and GetProcAddress return pointer-sized addresses. All uses
        // stay within the lifetime of the Library stored in Api.
        unsafe {
            let address = $library.symbol($symbol);
            if address.is_null() {
                return Err(EngineError::Transport(format!(
                    "missing {}",
                    $symbol.to_string_lossy()
                )));
            }
            std::mem::transmute::<*mut c_void, $signature>(address)
        }
    }};
}

pub(super) struct Api {
    _library: Library,
    new_context: unsafe extern "C" fn() -> *mut c_void,
    end_context: unsafe extern "C" fn(*mut c_void) -> c_int,
    socket: unsafe extern "C" fn(*mut c_void, c_int) -> *mut c_void,
    close: unsafe extern "C" fn(*mut c_void) -> c_int,
    connect: unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int,
    set: unsafe extern "C" fn(*mut c_void, c_int, *const c_void, usize) -> c_int,
    get: unsafe extern "C" fn(*mut c_void, c_int, *mut c_void, *mut usize) -> c_int,
    send: unsafe extern "C" fn(*mut c_void, *const c_void, usize, c_int) -> c_int,
    recv: unsafe extern "C" fn(*mut c_void, *mut c_void, usize, c_int) -> c_int,
    errno: unsafe extern "C" fn() -> c_int,
    strerror: unsafe extern "C" fn(c_int) -> *const c_char,
}

impl Api {
    pub(super) fn load(path: &Path) -> Result<Self, EngineError> {
        let library = Library::open(path)?;
        let version = binding!(
            library,
            c"zmq_version",
            unsafe extern "C" fn(*mut c_int, *mut c_int, *mut c_int)
        );
        let (mut major, mut minor, mut patch) = (0, 0, 0);
        // SAFETY: each output is a distinct writable C int.
        unsafe { version(&mut major, &mut minor, &mut patch) };
        if (major, minor, patch) != (4, 3, 5) {
            return Err(EngineError::Transport(format!(
                "expected libzmq 4.3.5, loaded {major}.{minor}.{patch}"
            )));
        }
        Ok(Self {
            new_context: binding!(
                library,
                c"zmq_ctx_new",
                unsafe extern "C" fn() -> *mut c_void
            ),
            end_context: binding!(
                library,
                c"zmq_ctx_term",
                unsafe extern "C" fn(*mut c_void) -> c_int
            ),
            socket: binding!(
                library,
                c"zmq_socket",
                unsafe extern "C" fn(*mut c_void, c_int) -> *mut c_void
            ),
            close: binding!(
                library,
                c"zmq_close",
                unsafe extern "C" fn(*mut c_void) -> c_int
            ),
            connect: binding!(
                library,
                c"zmq_connect",
                unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int
            ),
            set: binding!(
                library,
                c"zmq_setsockopt",
                unsafe extern "C" fn(*mut c_void, c_int, *const c_void, usize) -> c_int
            ),
            get: binding!(
                library,
                c"zmq_getsockopt",
                unsafe extern "C" fn(*mut c_void, c_int, *mut c_void, *mut usize) -> c_int
            ),
            send: binding!(
                library,
                c"zmq_send",
                unsafe extern "C" fn(*mut c_void, *const c_void, usize, c_int) -> c_int
            ),
            recv: binding!(
                library,
                c"zmq_recv",
                unsafe extern "C" fn(*mut c_void, *mut c_void, usize, c_int) -> c_int
            ),
            errno: binding!(library, c"zmq_errno", unsafe extern "C" fn() -> c_int),
            strerror: binding!(
                library,
                c"zmq_strerror",
                unsafe extern "C" fn(c_int) -> *const c_char
            ),
            _library: library,
        })
    }

    fn curve_keypair(&self) -> Result<(CurveKey, CurveKey), EngineError> {
        // Resolve only for TCP. IPC does not require a CURVE-enabled library.
        let generate = binding!(
            self._library,
            c"zmq_curve_keypair",
            unsafe extern "C" fn(*mut c_char, *mut c_char) -> c_int
        );
        let mut public = [0_u8; 41];
        let mut secret = [0_u8; 41];
        // SAFETY: the loaded library outlives the call on the worker. Each
        // distinct writable output has the 41 bytes required by zmq.h.
        if unsafe { generate(public.as_mut_ptr().cast(), secret.as_mut_ptr().cast()) } != 0 {
            return Err(self.error("loopback TCP requires libzmq CURVE key generation"));
        }
        Ok((public, secret))
    }

    pub(super) fn context(&self) -> Result<Context<'_>, EngineError> {
        // SAFETY: the loaded API is alive. The context stays on this thread.
        let raw = unsafe { (self.new_context)() };
        NonNull::new(raw)
            .map(|raw| Context {
                api: self,
                raw,
                curve: None,
            })
            .ok_or_else(|| self.error("create context"))
    }

    fn errno(&self) -> c_int {
        // SAFETY: caller is the worker that made the preceding ABI call.
        unsafe { (self.errno)() }
    }

    fn error(&self, operation: &str) -> EngineError {
        // SAFETY: libzmq returns a static, terminated error description.
        let message = unsafe { CStr::from_ptr((self.strerror)(self.errno())) }.to_string_lossy();
        EngineError::Transport(format!("{operation}: {message}"))
    }
}

pub(super) struct Context<'a> {
    api: &'a Api,
    curve: Option<CurveClient>,
    raw: NonNull<c_void>,
}

impl Context<'_> {
    pub(super) fn enable_curve(&mut self) -> Result<CurveBootstrap, EngineError> {
        let (server, server_secret) = self.api.curve_keypair()?;
        let (public, secret) = self.api.curve_keypair()?;
        self.curve = Some(CurveClient {
            public,
            secret,
            server,
        });
        Ok(CurveBootstrap {
            server_secret,
            client_public: public,
        })
    }

    pub(super) fn socket(
        &self,
        subscriber: bool,
        endpoint: &CStr,
    ) -> Result<Socket<'_>, EngineError> {
        // SAFETY: this context is valid and the selected socket type is defined
        // by the public C ABI. The socket borrows this context.
        let raw =
            unsafe { (self.api.socket)(self.raw.as_ptr(), if subscriber { SUB } else { REQ }) };
        let raw = NonNull::new(raw).ok_or_else(|| self.api.error("open socket"))?;
        let socket = Socket { ctx: self, raw };
        socket.option(LINGER, &0_i32.to_ne_bytes())?;
        // Includes the standby control pipe used for recovery and teardown.
        // A TCP endpoint can never fall back to a plaintext connection.
        if let Some(keys) = &self.curve {
            socket.option(CURVE_SECRETKEY, &keys.secret)?;
            socket.option(CURVE_PUBLICKEY, &keys.public)?;
            socket.option(CURVE_SERVERKEY, &keys.server)?;
        } else if !endpoint.to_bytes().starts_with(b"ipc://") {
            return Err(EngineError::Transport(
                "missing loopback CURVE credentials".into(),
            ));
        }
        socket.option(RECONNECT_IVL, &(-1_i32).to_ne_bytes())?;
        socket.option(SNDHWM, &1_i32.to_ne_bytes())?;
        socket.option(
            RCVHWM,
            &(if subscriber { 8_i32 } else { 1_i32 }).to_ne_bytes(),
        )?;
        // Only the advisory subscriber accepts meter frames. A reply stays
        // bounded by MAX_REPLY.
        let max_message = if subscriber {
            protocol::MAX_METER_FRAME
        } else {
            protocol::MAX_REPLY
        };
        // libzmq 4.3.5 v2_decoder checks the wire size before CURVE
        // unwrapping. MESSAGE has an 8-byte command, 8-byte nonce suffix,
        // 16-byte authenticator and one flags byte. Keep recv limits unchanged.
        const CURVE_OVERHEAD: usize = 8 + 8 + 16 + 1;
        let wire_limit = max_message
            + if self.curve.is_some() {
                CURVE_OVERHEAD
            } else {
                0
            };
        socket.option(MAXMSGSIZE, &(wire_limit as i64).to_ne_bytes())?;
        if subscriber {
            // Subscribe for the life of the peer. PUB is advisory and the
            // endpoint is private to one engine.
            socket.option(SUBSCRIBE, protocol::TOPIC)?;
            socket.option(SUBSCRIBE, protocol::METERS_TOPIC)?;
        } else {
            socket.option(IMMEDIATE, &1_i32.to_ne_bytes())?;
        }
        // SAFETY: the live socket belongs to this thread and endpoint is a
        // terminated C string. libzmq copies the address on connect.
        let result = unsafe { (self.api.connect)(raw.as_ptr(), endpoint.as_ptr()) };
        if result != 0 {
            return Err(self.api.error("connect to private endpoint"));
        }
        Ok(socket)
    }
}

impl Drop for Context<'_> {
    fn drop(&mut self) {
        // SAFETY: all borrowing sockets have closed with zero linger. Repeat
        // only EINTR, which leaves termination incomplete.
        while unsafe { (self.api.end_context)(self.raw.as_ptr()) } == -1
            && is_interrupted(self.api.errno())
        {}
    }
}

pub(super) struct Socket<'a> {
    ctx: &'a Context<'a>,
    raw: NonNull<c_void>,
}

impl Socket<'_> {
    fn option(&self, option: c_int, value: &[u8]) -> Result<(), EngineError> {
        // SAFETY: all option values above have the size and representation
        // specified by zmq.h and the buffer lives through the call.
        let result = unsafe {
            (self.ctx.api.set)(
                self.raw.as_ptr(),
                option,
                value.as_ptr().cast(),
                value.len(),
            )
        };
        if result == 0 {
            Ok(())
        } else {
            Err(self.ctx.api.error("set socket option"))
        }
    }

    pub(super) fn more(&self) -> Result<bool, EngineError> {
        let mut more: c_int = 0;
        let mut len = size_of::<c_int>();
        // SAFETY: RCVMORE outputs one C int into this correctly sized buffer.
        let result = unsafe {
            (self.ctx.api.get)(self.raw.as_ptr(), RCVMORE, (&raw mut more).cast(), &mut len)
        };
        if result != 0 {
            return Err(self.ctx.api.error("inspect message parts"));
        }
        decode_rcvmore(more, len)
    }

    pub(super) fn send(&self, bytes: &[u8]) -> Result<bool, EngineError> {
        // SAFETY: this worker owns the socket. libzmq copies the live slice
        // and in DONTWAIT mode does not wait for a peer.
        let count = unsafe {
            (self.ctx.api.send)(
                self.raw.as_ptr(),
                bytes.as_ptr().cast(),
                bytes.len(),
                DONTWAIT,
            )
        };
        match self.count(count, "send")? {
            None => Ok(false),
            Some(n) if n == bytes.len() => Ok(true),
            Some(_) => Err(EngineError::Protocol("partial ZeroMQ send")),
        }
    }

    pub(super) fn recv(&self, bytes: &mut [u8]) -> Result<Option<usize>, EngineError> {
        // SAFETY: the worker owns the socket and the slice is writable for
        // its full length. libzmq reports the original size on truncation.
        let count = unsafe {
            (self.ctx.api.recv)(
                self.raw.as_ptr(),
                bytes.as_mut_ptr().cast(),
                bytes.len(),
                DONTWAIT,
            )
        };
        match self.count(count, "receive")? {
            Some(n) if n > bytes.len() => Err(EngineError::Protocol("oversized ZeroMQ frame")),
            result => Ok(result),
        }
    }

    /// Receive one meter frame into a growable buffer. A frame larger than
    /// the buffer is consumed and reported with the publisher's original
    /// size so the caller can grow the buffer and retire that frame.
    pub(super) fn recv_meter(&self, bytes: &mut [u8]) -> Result<Option<usize>, EngineError> {
        // SAFETY: the worker owns the socket and the slice is writable for
        // its full length. libzmq reports the original size on truncation.
        let count = unsafe {
            (self.ctx.api.recv)(
                self.raw.as_ptr(),
                bytes.as_mut_ptr().cast(),
                bytes.len(),
                DONTWAIT,
            )
        };
        self.count(count, "receive")
    }

    fn count(&self, count: c_int, operation: &str) -> Result<Option<usize>, EngineError> {
        if let Ok(n) = usize::try_from(count) {
            return Ok(Some(n));
        }
        let errno = self.ctx.api.errno();
        if is_would_block(errno) || is_interrupted(errno) {
            Ok(None)
        } else {
            Err(self.ctx.api.error(operation))
        }
    }
}

fn decode_rcvmore(more: c_int, len: usize) -> Result<bool, EngineError> {
    let expected = size_of::<c_int>();
    if len != expected {
        return Err(EngineError::Transport(format!(
            "inspect message parts: expected {expected} bytes for ZMQ_RCVMORE, got {len}"
        )));
    }
    Ok(more != 0)
}

impl Drop for Socket<'_> {
    fn drop(&mut self) {
        // SAFETY: this worker owns the socket, which still borrows its context.
        unsafe { (self.ctx.api.close)(self.raw.as_ptr()) };
    }
}

#[cfg(all(test, unix))]
impl Context<'_> {
    pub(super) fn test_binder(
        &self,
        kind: c_int,
        endpoint: &CStr,
        server_secret: Option<&CurveKey>,
    ) -> Socket<'_> {
        let bind = binding_for_test(self.api);
        // SAFETY: test sockets are governed by the same thread and lifetime
        // rules as the client sockets.
        let raw = unsafe { (self.api.socket)(self.raw.as_ptr(), kind) };
        let socket = Socket {
            ctx: self,
            raw: NonNull::new(raw).unwrap(),
        };
        socket.option(LINGER, &0_i32.to_ne_bytes()).unwrap();
        if let Some(secret) = server_secret {
            const CURVE_SERVER: c_int = 47;
            socket.option(CURVE_SECRETKEY, secret).unwrap();
            socket.option(CURVE_SERVER, &1_i32.to_ne_bytes()).unwrap();
        }
        // SAFETY: The socket is still owned here and the NUL-terminated
        // endpoint stays valid throughout this synchronous call.
        assert_eq!(unsafe { bind(raw, endpoint.as_ptr()) }, 0);
        socket
    }
}

#[cfg(all(test, unix))]
fn binding_for_test(api: &Api) -> unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int {
    // SAFETY: zmq_bind is declared in zmq.h with this signature and the test
    // uses the resulting function only while sockets borrow this Api.
    unsafe {
        let address = api._library.symbol(c"zmq_bind");
        assert!(!address.is_null());
        std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, *const c_char) -> c_int>(
            address,
        )
    }
}

#[cfg(all(test, unix))]
impl Socket<'_> {
    // ZMQ_SNDMORE from zmq.h. Any other value publishes every part as a
    // separate single-frame message, which the subscriber then filters.
    const SNDMORE: c_int = 2;

    /// Send one multipart message for the scripted peer harness. Blocking
    /// sends keep every part of a PUB message together; the subscriber
    /// drains continuously so the pipe cannot deadlock the harness.
    pub(super) fn send_parts(&self, parts: &[&[u8]]) {
        for (index, part) in parts.iter().enumerate() {
            let more = if index + 1 == parts.len() {
                0
            } else {
                Self::SNDMORE
            };
            // SAFETY: this worker owns the socket and libzmq copies the
            // live slice. A harness send blocks only on a full pipe that
            // the driven subscriber empties.
            let count = unsafe {
                (self.ctx.api.send)(self.raw.as_ptr(), part.as_ptr().cast(), part.len(), more)
            };
            assert_eq!(count as usize, part.len(), "harness multipart send");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_bootstrap_sends_only_the_two_unterminated_keys() {
        let mut keys = CurveBootstrap {
            server_secret: [b'a'; 41],
            client_public: [b'b'; 41],
        };
        keys.server_secret[40] = 0;
        keys.client_public[40] = 0;
        let mut pipe = Vec::new();
        keys.send(&mut pipe).unwrap();
        assert_eq!(pipe, [[b'a'; 40], [b'b'; 40]].concat());
    }

    #[test]
    #[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5 with CURVE"]
    fn loopback_tcp_requires_credentials_and_rotates_both_keys_per_launch() {
        let library = std::env::var_os("BLUE_ZMQ_LIBRARY").unwrap();
        let api = Api::load(Path::new(&library)).unwrap();
        let mut first = api.context().unwrap();
        for subscriber in [false, true] {
            assert!(matches!(
                first.socket(subscriber, c"tcp://127.0.0.1:1"),
                Err(EngineError::Transport(reason)) if reason.contains("CURVE")
            ));
        }
        let bootstrap = first.enable_curve().unwrap();
        let mut second = api.context().unwrap();
        let next = second.enable_curve().unwrap();
        assert!(bootstrap.server_secret != next.server_secret);
        assert!(bootstrap.client_public != next.client_public);
        let keys = first.curve.as_ref().unwrap();
        assert!(keys.public == bootstrap.client_public);
        assert!(keys.secret != bootstrap.server_secret);
        assert!(keys.server != keys.public);
    }

    #[cfg(unix)]
    #[test]
    #[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5 with CURVE"]
    fn loopback_tcp_accepts_full_size_authenticated_replies_and_meters() {
        use std::{
            ffi::CString,
            net::TcpListener,
            time::{Duration, Instant},
        };
        let library = std::env::var_os("BLUE_ZMQ_LIBRARY").unwrap();
        let api = Api::load(Path::new(&library)).unwrap();
        let mut ctx = api.context().unwrap();
        let bootstrap = ctx.enable_curve().unwrap();
        for subscriber in [false, true] {
            let address = TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap();
            let endpoint = CString::new(format!("tcp://{address}")).unwrap();
            // XPUB exposes subscription arrival so this needs no slow-joiner sleep.
            let peer = ctx.test_binder(
                if subscriber { 9 } else { 4 },
                &endpoint,
                Some(&bootstrap.server_secret),
            );
            let client = ctx.socket(subscriber, &endpoint).unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            let wait = || {
                assert!(Instant::now() < deadline, "CURVE exchange timed out");
                std::thread::sleep(Duration::from_millis(1));
            };
            let mut small = [0u8; 64];
            if subscriber {
                loop {
                    if let Some(n) = peer.recv(&mut small).unwrap()
                        && n > 0
                        && &small[1..n] == protocol::METERS_TOPIC
                    {
                        break;
                    }
                    wait();
                }
            } else {
                while !client.send(b"request").unwrap() {
                    wait();
                }
                while peer.recv(&mut small).unwrap().is_none() {
                    wait();
                }
            }
            let limit = if subscriber {
                protocol::MAX_METER_FRAME
            } else {
                protocol::MAX_REPLY
            };
            let message = vec![42; limit];
            if subscriber {
                peer.send_parts(&[protocol::METERS_TOPIC, &message]);
                while client.recv(&mut small).unwrap().is_none() {
                    wait();
                }
                assert!(client.more().unwrap());
            } else {
                peer.send_parts(&[&message]);
            }
            let mut buffer = vec![0; limit];
            while client.recv(&mut buffer).unwrap().is_none() {
                wait();
            }
            assert_eq!(buffer, message);
            // The application still rejects a frame one byte beyond its buffer.
            if !subscriber {
                while !client.send(b"second").unwrap() {
                    wait();
                }
                while peer.recv(&mut small).unwrap().is_none() {
                    wait();
                }
                peer.send_parts(&[&message]);
                loop {
                    match client.recv(&mut buffer[..limit - 1]) {
                        Ok(None) => wait(),
                        Err(EngineError::Protocol("oversized ZeroMQ frame")) => break,
                        _ => panic!("unexpected oversized reply result"),
                    }
                }
            }
        }
    }

    #[test]
    fn errno_classification_matches_platform_constants() {
        assert!(is_would_block(EAGAIN));
        assert!(is_would_block(EWOULDBLOCK));
        assert!(is_interrupted(EINTR));
        assert!(!is_would_block(EINTR));
        assert!(!is_interrupted(EAGAIN));
        #[cfg(target_os = "macos")]
        assert_eq!(EAGAIN, 35);
        #[cfg(any(target_os = "linux", windows))]
        assert_eq!(EAGAIN, 11);
        assert_eq!(EINTR, 4);
    }

    #[test]
    fn rcvmore_requires_an_exact_c_int_length() {
        let len = size_of::<c_int>();
        assert!(!decode_rcvmore(0, len).unwrap());
        assert!(decode_rcvmore(1, len).unwrap());
        for invalid in [0, len - 1, len + 1] {
            assert!(matches!(
                decode_rcvmore(1, invalid),
                Err(EngineError::Transport(message)) if message.contains("ZMQ_RCVMORE")
            ));
        }
    }
}
