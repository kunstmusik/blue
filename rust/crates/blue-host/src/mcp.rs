//! Opt-in, stateless MCP inspection over private IPv4 loopback.

mod http;
mod rpc;

#[cfg(test)]
mod tests;

pub use rpc::{Query, ScoreLayerLocator, ScoreObjectsQuery};
use serde_json::Value;
use std::fmt::Write;
use std::net::{Ipv4Addr, SocketAddrV4, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TryRecvError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const POLL_INTERVAL: Duration = Duration::from_millis(10);
const CONNECTION_LIMIT: Duration = Duration::from_secs(3);
const CONNECTION_WORKERS: usize = 4;
const PROJECT_LIMIT: Duration = Duration::from_secs(1);

type InspectionResult = Result<Value, String>;

/// Owns a loopback listener and the credential for this instance.
pub struct Server {
    port: u16,
    credential: Arc<str>,
    pending: Receiver<Request>,
    stop: Arc<AtomicBool>,
    workers: Vec<JoinHandle<()>>,
}

impl Server {
    /// Port zero lets the OS choose an available port.
    pub fn start(preferred: u16) -> Result<Self, String> {
        let listener = TcpListener::bind(SocketAddrV4::new(Ipv4Addr::LOCALHOST, preferred))
            .map_err(|error| format!("Could not bind MCP listener: {error}"))?;
        listener
            .set_nonblocking(true)
            .map_err(|error| format!("Could not configure MCP listener: {error}"))?;
        let port = listener
            .local_addr()
            .map_err(|error| format!("Could not read MCP listener address: {error}"))?
            .port();
        let (send, pending) = mpsc::sync_channel(1);
        let mut server = Self {
            port,
            credential: make_credential()?.into(),
            pending,
            stop: Arc::new(AtomicBool::new(false)),
            workers: Vec::with_capacity(CONNECTION_WORKERS),
        };
        let listener = Arc::new(listener);
        for _ in 0..CONNECTION_WORKERS {
            let listener = Arc::clone(&listener);
            let credential = Arc::clone(&server.credential);
            let stop = Arc::clone(&server.stop);
            let send = send.clone();
            let worker = thread::Builder::new()
                .name("blue-mcp".into())
                .spawn(move || serve(&listener, port, &credential, &send, &stop))
                .map_err(|error| format!("Could not start MCP worker: {error}"))?;
            server.workers.push(worker);
        }
        Ok(server)
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn credential(&self) -> &str {
        &self.credential
    }

    /// Returns a live request for inspection of the active committed project.
    pub fn next_request(&self) -> Option<Request> {
        let request = self.pending.try_recv().ok()?;
        (Instant::now() < request.expires).then_some(request)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        for worker in &self.workers {
            worker.thread().unpark();
        }
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

/// A single reply channel. The worker discards replies that arrive after expiry.
pub struct Request {
    query: Query,
    expires: Instant,
    reply: SyncSender<InspectionResult>,
}

impl Request {
    pub fn query(&self) -> &Query {
        &self.query
    }

    /// Report the result as a JSON object, or a short user-facing tool error.
    pub fn respond(self, result: Result<Value, String>) {
        if Instant::now() < self.expires {
            let _ = self.reply.try_send(result);
        }
    }
}

fn make_credential() -> Result<String, String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|_| "Could not generate an MCP credential".to_owned())?;
    let mut credential = String::with_capacity(2 * bytes.len());
    for byte in bytes {
        let _ = write!(credential, "{byte:02x}");
    }
    Ok(credential)
}

fn serve(
    listener: &TcpListener,
    port: u16,
    credential: &str,
    pending: &SyncSender<Request>,
    stop: &AtomicBool,
) {
    // Each worker owns at most one connection. The kernel retains the listen
    // backlog. Socket operations and summary waits check stop and a deadline.
    while !stop.load(Ordering::Acquire) {
        match listener.accept() {
            Ok((socket, peer)) if peer.ip().is_loopback() => {
                handle_connection(socket, port, credential, pending, stop);
            }
            Ok(_) => {}
            Err(_) => thread::park_timeout(POLL_INTERVAL),
        }
    }
}

fn handle_connection(
    mut socket: TcpStream,
    port: u16,
    credential: &str,
    pending: &SyncSender<Request>,
    stop: &AtomicBool,
) {
    if socket.set_nonblocking(true).is_err() {
        return;
    }
    let deadline = Instant::now() + CONNECTION_LIMIT;
    let mut connection = http::Connection {
        socket: &mut socket,
        deadline,
        stop,
    };
    let response = match connection.read_request(port, credential) {
        Ok(body) => match rpc::dispatch(&body) {
            rpc::Action::Respond(response) => response,
            rpc::Action::Inspect { id, query } => {
                let expires = deadline.min(Instant::now() + PROJECT_LIMIT);
                let subject = query.subject();
                let result = request_project(pending, query, expires, stop);
                rpc::inspection_response(id, subject, result)
            }
        },
        Err(error) => error,
    };
    connection.write_response(response);
}

fn request_project(
    pending: &SyncSender<Request>,
    query: Query,
    expires: Instant,
    stop: &AtomicBool,
) -> InspectionResult {
    let subject = query.subject();
    let (reply, response) = mpsc::sync_channel(1);
    pending
        .try_send(Request {
            query,
            expires,
            reply,
        })
        .map_err(|_| format!("The {subject} is busy. Try again."))?;
    while Instant::now() < expires && !stop.load(Ordering::Acquire) {
        match response.try_recv() {
            Ok(summary @ Err(_)) => return summary,
            Ok(Ok(summary)) if summary.is_object() => return Ok(summary),
            Ok(Ok(_)) => return Err(format!("The {subject} is unavailable.")),
            Err(TryRecvError::Disconnected) => {
                return Err(format!("The {subject} is unavailable."));
            }
            Err(TryRecvError::Empty) => thread::park_timeout(POLL_INTERVAL),
        }
    }
    Err(format!("The {subject} request expired."))
}
