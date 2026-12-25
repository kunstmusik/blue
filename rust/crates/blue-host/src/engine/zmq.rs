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

    pub(super) fn context(&self) -> Result<Context<'_>, EngineError> {
        // SAFETY: the loaded API is alive. The context stays on this thread.
        let raw = unsafe { (self.new_context)() };
        NonNull::new(raw)
            .map(|raw| Context { api: self, raw })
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
    raw: NonNull<c_void>,
}

impl Context<'_> {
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
        socket.option(MAXMSGSIZE, &(max_message as i64).to_ne_bytes())?;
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
    pub(super) fn test_binder(&self, kind: c_int, endpoint: &CStr) -> Socket<'_> {
        let bind = binding_for_test(self.api);
        // SAFETY: test sockets are governed by the same thread and lifetime
        // rules as the client sockets. The endpoint buffer lives through bind.
        let raw = unsafe { (self.api.socket)(self.raw.as_ptr(), kind) };
        let socket = Socket {
            ctx: self,
            raw: NonNull::new(raw).unwrap(),
        };
        socket.option(LINGER, &0_i32.to_ne_bytes()).unwrap();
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
