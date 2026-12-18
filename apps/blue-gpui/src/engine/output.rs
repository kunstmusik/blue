// Each reader is the sole consumer of its stream. Check cancellation even when
// output never stops, and avoid a blocking read when a descendant holds it open.
use std::{
    io::{self, Read},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

pub(super) struct Output<T>(T, Arc<AtomicBool>);

#[cfg(unix)]
pub(super) fn spawn(command: &mut Command) -> io::Result<(Child, Stream, Stream)> {
    use std::os::fd::OwnedFd;
    let (out, stdout) = Stream::pair()?;
    let (err, stderr) = Stream::pair()?;
    out.set_nonblocking(true)?;
    err.set_nonblocking(true)?;
    let child = command
        .stdout(OwnedFd::from(stdout))
        .stderr(OwnedFd::from(stderr))
        .spawn();
    // The command is retained for replay. Release its copies of the writers.
    command.stdout(Stdio::null()).stderr(Stdio::null());
    Ok((child?, out, err))
}

#[cfg(unix)]
use std::os::unix::net::UnixStream as Stream;

#[cfg(windows)]
pub(super) fn spawn(
    command: &mut Command,
) -> io::Result<(Child, std::process::ChildStdout, std::process::ChildStderr)> {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let out = child.stdout.take().unwrap();
    let err = child.stderr.take().unwrap();
    Ok((child, out, err))
}

#[cfg(windows)]
fn available(pipe: &impl std::os::windows::io::AsRawHandle) -> io::Result<usize> {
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
    // Peek requests only the available byte count, without a data buffer.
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

impl<T> Output<T> {
    pub(super) fn new(pipe: T, cancel: &Arc<AtomicBool>) -> Self {
        Self(pipe, cancel.clone())
    }
}

#[cfg(unix)]
use std::os::fd::AsRawFd as PipeHandle;
#[cfg(windows)]
use std::os::windows::io::AsRawHandle as PipeHandle;

impl<T: Read + PipeHandle> Read for Output<T> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while !self.1.load(Ordering::Acquire) {
            #[cfg(windows)]
            let size = available(&self.0)?.min(buf.len());
            #[cfg(unix)]
            let size = buf.len();
            if size != 0 {
                match self.0.read(&mut buf[..size]) {
                    Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => (),
                    result => return result,
                }
            }
            thread::park_timeout(Duration::from_millis(5));
        }
        Ok(0)
    }
}
