//! Opt-in IPv4 OSC input from any interface, without a password. The caller
//! owns project routing and polling. Commands carry no project data.
mod packet;
#[cfg(test)]
mod tests;

use std::{
    cell::RefCell,
    collections::VecDeque,
    io::{self, ErrorKind},
    net::{Ipv4Addr, UdpSocket},
    time::{Duration, Instant},
};

const READ_BUDGET: usize = 8;
const BIND_ATTEMPTS: u16 = 32;
// Enough for the queue of an ordinary sender. A flood can fill a large receive
// buffer beyond this.
const DRAIN_LIMIT: usize = 4096;
const DIAGNOSTIC_INTERVAL: Duration = Duration::from_secs(1);
// Receive an entire IPv4 UDP datagram on each platform before applying our packet limit.
const UDP_BUFFER_SIZE: usize = 65_536;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    ScorePlay,
    ScoreStop,
    ScoreRewind,
    ScoreMarkerNext,
    ScoreMarkerPrevious,
    BlueLiveOnOff,
    BlueLiveAllNotesOff,
}

impl Command {
    fn from_address(address: &str) -> Option<Self> {
        // Keep Electron's first-prefix matching and case-sensitive registration order.
        [
            ("/score/play", Self::ScorePlay),
            ("/score/stop", Self::ScoreStop),
            ("/score/rewind", Self::ScoreRewind),
            ("/score/markerNext", Self::ScoreMarkerNext),
            ("/score/markerPrevious", Self::ScoreMarkerPrevious),
            ("/blueLive/onOff", Self::BlueLiveOnOff),
            ("/blueLive/allNotesOff", Self::BlueLiveAllNotesOff),
        ]
        .into_iter()
        .find_map(|(prefix, command)| address.starts_with(prefix).then_some(command))
    }
}

struct Inbox {
    buffer: Box<[u8]>,
    commands: VecDeque<Command>,
    diagnostic: Option<String>,
    reported: Option<Instant>,
}

/// Owns the socket and commands from at most one decoded packet. Dropping the
/// server closes the socket and discards queued commands.
pub struct Server {
    socket: UdpSocket,
    port: u16,
    inbox: RefCell<Inbox>,
}

impl Server {
    pub fn start(preferred: u16) -> Result<Self, String> {
        let socket = bind(preferred).map_err(|error| format!("Could not bind OSC: {error}"))?;
        socket
            .set_nonblocking(true)
            .map_err(|error| format!("Could not configure OSC: {error}"))?;
        let port = socket
            .local_addr()
            .map_err(|error| format!("Could not read the OSC port: {error}"))?
            .port();
        Ok(Self {
            socket,
            port,
            inbox: RefCell::new(Inbox {
                buffer: vec![0; UDP_BUFFER_SIZE].into_boxed_slice(),
                commands: VecDeque::new(),
                diagnostic: None,
                reported: None,
            }),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Reads at most a fixed number of datagrams. Callers should continue
    /// polling later even if this call returns no command.
    pub fn next_command(&self) -> Option<Command> {
        let mut inbox = self.inbox.borrow_mut();
        if let Some(command) = inbox.commands.pop_front() {
            return Some(command);
        }

        for _ in 0..READ_BUDGET {
            match self.socket.recv_from(&mut inbox.buffer) {
                Ok((size, _)) => {
                    match packet::decode(&inbox.buffer[..size]) {
                        Ok(commands) => inbox.commands = commands,
                        Err(diagnostic) => inbox.diagnostic = Some(diagnostic.into()),
                    }
                    if let Some(command) = inbox.commands.pop_front() {
                        return Some(command);
                    }
                }
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                Err(error) => {
                    inbox.diagnostic = Some(format!("Could not receive OSC: {error}"));
                    break;
                }
            }
        }
        None
    }

    /// Invalidate both decoded commands and unread datagrams on a project
    /// change. The drain is bounded, so steady input cannot hold it.
    pub fn discard_pending(&self) {
        let mut inbox = self.inbox.borrow_mut();
        inbox.commands.clear();
        inbox.diagnostic = None;
        for _ in 0..DRAIN_LIMIT {
            match self.socket.recv_from(&mut inbox.buffer) {
                Err(error) if error.kind() == ErrorKind::WouldBlock => break,
                _ => {}
            }
        }
    }

    /// The last problem, at most once a second however often it happens.
    pub fn take_diagnostic(&self) -> Option<String> {
        let mut inbox = self.inbox.borrow_mut();
        if inbox
            .reported
            .is_some_and(|at| at.elapsed() < DIAGNOSTIC_INTERVAL)
        {
            return None;
        }
        let diagnostic = inbox.diagnostic.take();
        if diagnostic.is_some() {
            inbox.reported = Some(Instant::now());
        }
        diagnostic
    }
}

fn bind(preferred: u16) -> io::Result<UdpSocket> {
    let last = preferred.saturating_add(BIND_ATTEMPTS - 1);
    let mut port = preferred;
    loop {
        match UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)) {
            Err(error) if error.kind() == ErrorKind::AddrInUse && port < last => port += 1,
            result => return result,
        }
    }
}
