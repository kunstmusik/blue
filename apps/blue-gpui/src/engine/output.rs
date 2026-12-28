// Each reader is the sole consumer of its stream. Check cancellation even when
// output never stops, and avoid a blocking read when a descendant holds it open.
use gpui_kit::SharedString;
use std::{
    collections::VecDeque,
    io::{self, Read},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

pub(super) const LOG_LIMIT: usize = 32 * 1024;
pub(crate) type Log = Arc<Mutex<LogTail>>;

/// Published together with the rendered tail. A view can hide what it has
/// already seen without consuming pending diagnostics or altering playback.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct LogPosition {
    bytes: u64,
    notices: u64,
    lines: u64,
}

impl LogPosition {
    pub(crate) fn notice_changed(self, previous: Self) -> bool {
        self.notices != previous.notices
    }

    pub(crate) fn appended_lines(self, previous: Self) -> u64 {
        self.lines - previous.lines
    }
}

impl super::Player {
    // The visible notice is replaced at the next confirmation. A test
    // observing one active run must see even adjacent block adoptions.
    #[cfg(test)]
    pub(crate) fn watch_mixer_adoptions(&self) -> std::sync::mpsc::Receiver<(u32, u64, u64)> {
        let (tx, rx) = std::sync::mpsc::channel();
        self.log.lock().unwrap().mixer_adoptions = Some(tx);
        rx
    }

    pub(crate) fn has_output_notice(&self) -> bool {
        self.messages.header != 0
    }

    /// Select All captures the notice and stream end at command time.
    /// Intersect that snapshot with what is still visible. A repeated
    /// notice or repeated lines must never select newly delivered text.
    pub(crate) fn retained_output(
        &self,
        cleared: LogPosition,
        selected: LogPosition,
        displayed: &str,
    ) -> Option<std::ops::Range<usize>> {
        let log = &self.messages;
        let current = log.position;
        let header = if current.notices == cleared.notices {
            0
        } else {
            log.header
        };
        let start = if current.notices == selected.notices {
            0
        } else {
            header
        };
        let bytes = log.visible_bytes(cleared);
        let appended = current
            .bytes
            .saturating_sub(selected.bytes)
            .min(LOG_LIMIT as u64) as usize;
        // Recompute the displayed prefix from its actual bytes. Clear or
        // truncation can land inside a multi-byte character.
        let retained = &bytes[..bytes.len().saturating_sub(appended)];
        let prefix = String::from_utf8_lossy(retained);
        // A split scalar may now be complete. Its temporary replacement
        // glyph is gone, but all preceding text (including invalid bytes)
        // still belongs to the selection.
        let prefix = if displayed[header..].starts_with(prefix.as_ref()) {
            prefix.as_ref()
        } else {
            prefix.strip_suffix(char::REPLACEMENT_CHARACTER)?
        };
        let end = header + prefix.len();
        (start < end).then_some(start..end)
    }
}

#[derive(Default)]
pub(super) struct PublishedLog {
    pub(super) text: SharedString,
    pub(super) position: LogPosition,
    header: usize,
    // Only an invalid UTF-8 stream needs its original byte offsets retained.
    raw: Option<Vec<u8>>,
}

impl PublishedLog {
    fn visible_bytes(&self, cleared: LogPosition) -> &[u8] {
        let count = self
            .position
            .bytes
            .saturating_sub(cleared.bytes)
            .min(LOG_LIMIT as u64) as usize;
        let bytes = self
            .raw
            .as_deref()
            .unwrap_or(&self.text.as_bytes()[self.header..]);
        &bytes[bytes.len().saturating_sub(count)..]
    }

    pub(super) fn since(&self, cleared: LogPosition) -> SharedString {
        if cleared == LogPosition::default() {
            return self.text.clone();
        }
        let prefix = if self.position.notices == cleared.notices {
            ""
        } else {
            &self.text[..self.header]
        };
        let tail = String::from_utf8_lossy(self.visible_bytes(cleared));
        format!("{prefix}{tail}").into()
    }
}

#[derive(Default)]
pub(crate) struct LogTail {
    #[cfg(test)]
    mixer_adoptions: Option<std::sync::mpsc::Sender<(u32, u64, u64)>>,
    position: LogPosition,
    bytes: VecDeque<u8>,
    notice: Option<String>,
    reveal: bool,
    changed: bool,
}

impl LogTail {
    #[cfg(test)]
    pub(super) fn record_mixer_adoption(&self, revision: u32, audible: u64, frame: u64) {
        if let Some(observer) = &self.mixer_adoptions {
            // The observing test may already have dropped its receiver.
            let _ = observer.send((revision, audible, frame));
        }
    }

    // Keep the last delivery result above noisy startup and compiler output.
    pub(super) fn notice(&mut self, notice: String) {
        self.position.notices += 1;
        self.notice = Some(notice);
        self.changed = true;
    }

    /// Withdraw the notice in view if it begins with `notice`.
    pub(super) fn retract(&mut self, notice: &str) -> bool {
        let shown = (self.notice.as_deref()).is_some_and(|shown| shown.starts_with(notice));
        if shown {
            self.position.notices += 1;
            self.notice = None;
            self.changed = true;
        }
        shown
    }

    pub(super) fn shown(&self) -> Option<&str> {
        self.notice.as_deref()
    }

    pub(super) fn evaluation(&mut self, notice: String, failed: bool) {
        self.notice(notice);
        self.reveal |= failed;
    }

    pub(super) fn take_reveal(&mut self) -> bool {
        std::mem::take(&mut self.reveal)
    }

    pub(crate) fn snapshot(&mut self) -> Option<SharedString> {
        self.publish().map(|log| log.text)
    }

    pub(super) fn publish(&mut self) -> Option<PublishedLog> {
        if !std::mem::take(&mut self.changed) {
            return None;
        }
        let bytes = self.bytes.make_contiguous();
        let text = String::from_utf8_lossy(bytes);
        let raw = matches!(text, std::borrow::Cow::Owned(_)).then(|| bytes.to_vec());
        let header = self.notice.as_ref().map_or(0, |notice| notice.len() + 2);
        let text = match &self.notice {
            Some(notice) => format!("{notice}\n\n{text}").into(),
            None => text.into(),
        };
        Some(PublishedLog {
            text,
            raw,
            header,
            position: self.position,
        })
    }
}

// Drain stderr off the UI thread even if the Output dock is hidden.
pub(super) fn capture(mut pipe: impl Read, log: Log) {
    let mut block = [0; 4096];
    while let Ok(count) = pipe.read(&mut block) {
        if count == 0 {
            break;
        }
        let mut tail = log.lock().unwrap_or_else(PoisonError::into_inner);
        let discard = (tail.bytes.len() + count).saturating_sub(LOG_LIMIT);
        tail.bytes.drain(..discard);
        tail.bytes.extend(&block[..count]);
        tail.position.bytes += count as u64;
        tail.position.lines += block[..count].iter().filter(|&&byte| byte == b'\n').count() as u64;
        tail.changed = true;
    }
}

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

#[cfg(unix)]
pub(super) fn meter_pipe() -> io::Result<(Stream, Stdio)> {
    use std::{net::Shutdown, os::fd::OwnedFd};
    let (reader, writer) = Stream::pair()?;
    reader.set_nonblocking(true)?;
    writer.shutdown(Shutdown::Read)?;
    Ok((reader, OwnedFd::from(writer).into()))
}

#[cfg(windows)]
pub(super) fn meter_pipe() -> io::Result<(io::PipeReader, Stdio)> {
    let (reader, writer) = io::pipe()?;
    Ok((reader, writer.into()))
}

#[cfg(test)]
impl super::Player {
    pub(crate) fn append_test_output(&mut self, bytes: &[u8]) {
        capture(bytes, self.log.clone());
        self.refresh_messages();
    }
}

#[cfg(test)]
mod notice_tests {
    use super::LogTail;

    #[test]
    fn a_notice_that_goes_on_to_give_its_reason_is_withdrawn() {
        let mut log = LogTail::default();
        log.notice("Heard on the next Play. A send was added.".into());
        assert!(!log.retract("Something else."));
        assert!(log.retract("Heard on the next Play."));
    }
}
