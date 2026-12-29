//! CoreMIDI retains each midir client until process exit. A connection owns
//! one short-lived instance of this executable. The parent keeps the original
//! scan and loss observer, and only the worker opens a port. A private socket
//! preserves message boundaries. No MIDI identifiers go on the command line.
use super::{Device, SOURCE_CHANGED, inbox, new_input, ports};
use midir::Ignore;
use std::{
    io::{self, ErrorKind},
    os::{
        fd::{AsFd, OwnedFd},
        unix::net::UnixDatagram,
    },
    process::{Child, Command, Stdio},
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

// Four bytes of ID, then an optional UTF-8 startup label (256 characters).
const MAX_REQUEST: usize = 4 + 4 * 256;

pub(super) fn unchanged(expected: &[u8], actual: &str) -> bool {
    let actual = actual.trim();
    !actual.is_empty()
        && !actual.eq_ignore_ascii_case("MIDI Input")
        && expected == actual.as_bytes()
}

const FLAG: &str = "--blue-midi-input-worker";
const STOPPED: &str = "MIDI input stopped or lost messages. Scan again to reconnect.";
const HEARTBEAT: [u8; 3] = [0; 3];
const TIMEOUT: Duration = Duration::from_secs(1);

/// Before launching GPUI, handle only the private input-worker invocation.
pub fn run_input_worker() -> io::Result<bool> {
    if !std::env::args_os()
        .skip(1)
        .eq([std::ffi::OsString::from(FLAG)])
    {
        return Ok(false);
    }
    serve()?;
    Ok(true)
}

fn serve() -> io::Result<()> {
    let socket = UnixDatagram::from(io::stdin().as_fd().try_clone_to_owned()?);
    socket.set_read_timeout(Some(TIMEOUT))?;
    socket.set_write_timeout(Some(TIMEOUT))?;
    let mut bytes = [0; MAX_REQUEST + 1];
    let len = socket.recv(&mut bytes)?;
    if !(4..=MAX_REQUEST).contains(&len) {
        return Err(io::Error::other(SOURCE_CHANGED));
    }
    let id = u32::from_be_bytes(bytes[..4].try_into().unwrap()).to_string();
    let mut input = new_input("Blue MIDI Input").map_err(io::Error::other)?;
    input.ignore(Ignore::All);
    let mut matches = ports(&input)
        .map_err(io::Error::other)?
        .into_iter()
        .filter(|p| p.id() == id);
    let port = matches
        .next()
        .filter(|_| matches.next().is_none())
        .ok_or_else(|| io::Error::other(SOURCE_CHANGED))?;
    if len > 4 {
        let name = input
            .port_name(&port)
            .map_err(|_| io::Error::other(SOURCE_CHANGED))?;
        if !unchanged(&bytes[4..len], &name) {
            return Err(io::Error::other(SOURCE_CHANGED));
        }
    }
    let (inbox, producer) = inbox::channel();
    let _port = input
        .connect(
            &port,
            "Blue Physical Input",
            |_, bytes, producer| producer.receive(bytes),
            producer,
        )
        .map_err(|_| io::Error::other(STOPPED))?;
    // This child owns one port for its entire process lifetime. A blocking
    // reader on the reverse direction keeps route changes independent of MIDI
    // traffic and of blocked packet sends. Only callback entry stamps notes.
    socket.set_read_timeout(None)?;
    let changes = socket.try_clone()?;
    let generation = inbox.generation().clone();
    std::thread::Builder::new()
        .name("blue-midi-routes".into())
        .spawn(move || {
            let mut request = [0; 9];
            while let Ok(8) = changes.recv(&mut request) {
                generation.store(
                    u64::from_be_bytes(request[..8].try_into().unwrap()),
                    Ordering::Release,
                );
            }
            // End the worker on a broken control channel, even when idle.
            let _ = changes.shutdown(std::net::Shutdown::Both);
        })?;
    socket.send(&HEARTBEAT)?;
    loop {
        match inbox.next(Duration::from_millis(100)) {
            Ok(message) => {
                let (stamp, bytes) = message
                    .unwrap_or_else(|| (inbox.generation().load(Ordering::Acquire), HEARTBEAT));
                socket.send(&frame(stamp, bytes))?;
            }
            Err(_) => {
                // Announce loss before closing the native port, which can block.
                let _ = socket.send(&[0]);
                return Err(io::Error::other(STOPPED));
            }
        }
    }
}

fn frame(generation: u64, message: [u8; 3]) -> [u8; 11] {
    let mut frame = [0; 11];
    frame[..8].copy_from_slice(&generation.to_be_bytes());
    frame[8..].copy_from_slice(&message);
    frame
}

pub(super) struct Worker {
    child: Child,
    input: UnixDatagram,
    last: Instant,
    generation: u64,
}

impl Drop for Worker {
    fn drop(&mut self) {
        // On the session worker only, after the UI can release all guards.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Worker {
    #[cfg(all(test, target_arch = "aarch64"))]
    pub(super) fn stop_for_test(&mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
    }
    pub(super) fn start(device: &Device, expected: Option<&str>) -> Result<Self, String> {
        let id = device.id.parse::<u32>().map_err(|_| SOURCE_CHANGED)?;
        Self::spawn(id, expected).map_err(|_| STOPPED.into())
    }

    fn spawn(id: u32, expected: Option<&str>) -> io::Result<Self> {
        let (input, endpoint) = UnixDatagram::pair()?;
        input.set_read_timeout(Some(Duration::from_secs(3)))?;
        let mut command = Command::new(std::env::current_exe()?);
        #[cfg(not(test))]
        command.arg(FLAG);
        #[cfg(test)]
        command
            .args([
                "--ignored",
                "--exact",
                "midi::macos::worker::tests::worker_entry",
            ])
            .env("BLUE_TEST_MIDI_CHILD", "1");
        let child = command
            .stdin(Stdio::from(OwnedFd::from(endpoint)))
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        drop(command);
        let mut worker = Self {
            child,
            input,
            last: Instant::now(),
            generation: 0,
        };
        let mut request = id.to_be_bytes().to_vec();
        if let Some(name) = expected {
            request.extend_from_slice(name.as_bytes());
        }
        worker.input.send(&request)?;
        let mut message = [0; 4];
        if worker.input.recv(&mut message)? != 3 || message[..3] != HEARTBEAT {
            return Err(io::Error::other(STOPPED));
        }
        worker.input.set_nonblocking(true)?;
        worker.last = Instant::now();
        Ok(worker)
    }

    pub(super) fn set_generation(&mut self, generation: u64) -> Result<(), String> {
        if generation != self.generation {
            if generation < self.generation
                || !matches!(self.input.send(&generation.to_be_bytes()), Ok(8))
            {
                return Err(STOPPED.into());
            }
            self.generation = generation;
        }
        Ok(())
    }

    pub(super) fn drain(&mut self, out: &mut Vec<[u8; 3]>) -> Result<(), String> {
        out.clear();
        if self.last.elapsed() > TIMEOUT || !matches!(self.child.try_wait(), Ok(None)) {
            return Err(STOPPED.into());
        }
        let result = read_pending(&self.input, self.generation, &mut self.last, out);
        if result.is_err() || !matches!(self.child.try_wait(), Ok(None)) {
            out.clear();
            return Err(STOPPED.into());
        }
        Ok(())
    }
}

fn read_pending(
    input: &UnixDatagram,
    generation: u64,
    last: &mut Instant,
    out: &mut Vec<[u8; 3]>,
) -> Result<(), String> {
    let mut message = [0; 12];
    for _ in 0..=inbox::MAX_PENDING {
        match input.recv(&mut message) {
            Ok(11) => {
                if message[..8] == generation.to_be_bytes() {
                    *last = Instant::now();
                    if message[8..11] != HEARTBEAT {
                        out.push([message[8], message[9], message[10]]);
                    }
                }
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(()),
            _ => return Err(STOPPED.into()),
        }
    }
    Err(STOPPED.into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn remembered_name_must_still_match_at_open() {
        assert!(super::unchanged(b"Piano", " Piano "));
        assert!(!super::unchanged(b"Piano", "Replacement"));
        assert!(!super::unchanged(b"", " "));
        assert!(!super::unchanged(b"MIDI Input", "MIDI Input"));
    }

    #[test]
    fn terminal_frame_invalidates_queued_notes_before_worker_exit() {
        let (reader, writer) = super::UnixDatagram::pair().unwrap();
        reader.set_nonblocking(true).unwrap();
        writer.send(&super::frame(0, [0x90, 60, 80])).unwrap();
        writer.send(&[0]).unwrap();
        let mut batch = Vec::new();
        assert!(super::read_pending(&reader, 0, &mut super::Instant::now(), &mut batch).is_err());
    }
    #[test]
    fn old_route_frames_in_the_socket_never_reach_the_new_route() {
        let (reader, writer) = super::UnixDatagram::pair().unwrap();
        reader.set_nonblocking(true).unwrap();
        writer.send(&super::frame(0, [0x90, 60, 80])).unwrap();
        writer.send(&super::frame(1, [0x90, 61, 80])).unwrap();
        writer.send(&super::frame(0, [0x80, 60, 0])).unwrap();
        writer.send(&super::frame(1, super::HEARTBEAT)).unwrap();
        let mut batch = Vec::new();
        super::read_pending(&reader, 1, &mut super::Instant::now(), &mut batch).unwrap();
        assert_eq!(batch, [[0x90, 61, 80]]);
    }

    #[test]
    #[ignore = "private entry point for the virtual loopback test"]
    fn worker_entry() {
        if std::env::var_os("BLUE_TEST_MIDI_CHILD").is_some() {
            super::serve().unwrap();
        }
    }
}
