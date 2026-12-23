//! One serial stream per trusted compilation or console. Blocking pipe I/O runs off the
//! owning thread so cancellation can always kill and reap a wedged helper.
use super::JavaConfig;
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    ffi::OsStr,
    hash::{BuildHasher, RandomState},
    io::{self, BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

const MAX_FRAME: usize = 8 * 1024 * 1024;
const LOG_LIMIT: usize = 4096;
const POLL: Duration = Duration::from_millis(20);
type Log = Arc<Mutex<VecDeque<u8>>>;

#[derive(Debug)]
pub(super) struct Reply {
    pub(super) result: Result<Value, String>,
    pub(super) stdout: String,
    pub(super) stderr: String,
}

/// The `java` to run, from the absolute entries of `PATH` only. A relative or
/// empty entry would be read from the project folder, where the helper starts.
pub fn find_java() -> Option<PathBuf> {
    first_java(&std::env::var_os("PATH")?)
}

fn first_java(paths: &OsStr) -> Option<PathBuf> {
    let name = if cfg!(windows) { "java.exe" } else { "java" };
    std::env::split_paths(paths)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(name))
        .find(|java| executable(java))
}

fn executable(path: &Path) -> bool {
    let Ok(found) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    let runs = std::os::unix::fs::PermissionsExt::mode(&found.permissions()) & 0o111 != 0;
    #[cfg(not(unix))]
    let runs = true;
    found.is_file() && runs
}

pub(super) struct Helper {
    child: Child,
    input: Option<Sender<(Vec<u8>, Instant)>>,
    output: Receiver<io::Result<Vec<u8>>>,
    log: Log,
    token: String,
    next: u64,
    timeout: Duration,
    cancelled: Arc<AtomicBool>,
    // Failed sends, timeouts and truncated replies invalidate the stream.
    in_flight: bool,
}

impl Helper {
    pub(super) fn start(
        config: &JavaConfig,
        cancelled: Arc<AtomicBool>,
    ) -> Result<(Self, bool), String> {
        if cancelled.load(Ordering::Acquire) {
            return Err("Java request cancelled".into());
        }
        let jar = config
            .jar
            .canonicalize()
            .map_err(|e| format!("Cannot open Java helper {}: {e}", config.jar.display()))?;
        if !jar.is_file() {
            return Err("Expected a Blue Java helper JAR".into());
        }
        let project = config
            .project_dir
            .canonicalize()
            .map_err(|e| format!("Invalid project directory: {e}"))?;
        let lib = jar.with_file_name("pythonLib");
        let text = |p: &std::path::Path| {
            p.to_str()
                .map(str::to_owned)
                .ok_or("Java requires Unicode paths")
        };
        let init = json!({
            "projectSessionId":1,
            "projectDir":text(&project)?,
            "jythonPythonLibRoot":text(&lib)?,
            "clojureDependencies":[]
        });
        // The private pipes are the transport boundary. Keep the helper's
        // existing per-session token check even though it binds no sockets.
        let token = format!("{:016x}", RandomState::new().hash_one(std::process::id()));
        if cancelled.load(Ordering::Acquire) {
            return Err("Java request cancelled".into());
        }
        let java = find_java().ok_or("Cannot launch java. Install Java 17 or later.")?;
        let child = Command::new(java)
            .args([
                "-Dfile.encoding=UTF-8",
                "-Dpython.cachedir.skip=true",
                "-jar",
            ])
            .arg(&jar)
            .args([
                "--stdio",
                "--auth-token",
                &token,
                "--parent-pid",
                &std::process::id().to_string(),
            ])
            .current_dir(&project)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Cannot launch java. Install Java 17 or later: {e}"))?;
        let (tx, requests) = mpsc::channel::<(Vec<u8>, Instant)>();
        let (replies, rx) = mpsc::channel();
        // Take ownership before any fallible setup so Drop also covers partial startup.
        let mut helper = Self {
            child,
            input: Some(tx),
            output: rx,
            log: Log::default(),
            token,
            next: 0,
            timeout: config.timeout.min(Duration::from_secs(120)),
            cancelled,
            in_flight: true,
        };
        let mut writer = helper.child.stdin.take().unwrap();
        let mut reader = BufReader::new(helper.child.stdout.take().unwrap());
        let mut stderr = helper.child.stderr.take().unwrap();
        let log = helper.log.clone();
        thread::Builder::new()
            .name("blue-java-stderr".into())
            .spawn(move || {
                let mut block = [0; LOG_LIMIT];
                while let Ok(n) = stderr.read(&mut block) {
                    if n == 0 {
                        break;
                    }
                    let mut tail = log.lock().unwrap_or_else(PoisonError::into_inner);
                    let discard = (tail.len() + n).saturating_sub(LOG_LIMIT);
                    tail.drain(..discard);
                    tail.extend(&block[..n]);
                }
            })
            .map_err(|e| e.to_string())?;
        // call() checks cancellation, which differs between the operations
        // of a lasting helper.
        thread::Builder::new()
            .name("blue-java-rpc".into())
            .spawn(move || {
                for (frame, deadline) in requests {
                    if Instant::now() >= deadline {
                        break;
                    }
                    let response = writer
                        .write_all(&frame)
                        .and_then(|_| writer.flush())
                        .and_then(|_| read_frame(&mut reader));
                    let failed = response.is_err();
                    if replies.send(response).is_err() || failed {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let health = helper.call("runtime.health", json!({}))?;
        if !health["methods"]
            .as_array()
            .is_some_and(|methods| methods.iter().any(|m| m == "session.init"))
        {
            return Err("Incompatible Blue Java helper. Rebuild the JAR.".into());
        }
        let status = helper.call("session.init", init)?;
        if status["projectSessionId"] != 1
            || !status["dependenciesLoaded"]
                .as_array()
                .is_some_and(Vec::is_empty)
        {
            return Err("Invalid Java project session".into());
        }
        let ready = status["jythonReady"]
            .as_bool()
            .ok_or("Missing Jython status")?;
        Ok((helper, ready))
    }

    pub(super) fn in_flight(&self) -> bool {
        self.in_flight
    }

    /// A helper kept between operations obeys the cancellation of each.
    pub(super) fn follow(&mut self, cancelled: Arc<AtomicBool>) {
        self.cancelled = cancelled;
    }

    pub(super) fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let Reply {
            result,
            stdout,
            stderr,
        } = self.call_with_output(method, params)?;
        result.map_err(|mut details| {
            for (field, text) in [("stdout", stdout), ("stderr", stderr)] {
                if !text.is_empty() {
                    details.push_str(&format!("\n{field}: {text}"));
                }
            }
            details.chars().take(LOG_LIMIT).collect()
        })
    }

    pub(super) fn call_with_output(
        &mut self,
        method: &str,
        params: impl Serialize,
    ) -> Result<Reply, String> {
        if self.cancelled.load(Ordering::Acquire) {
            return Err("Java request cancelled".into());
        }
        let deadline = Instant::now() + self.timeout;
        let id = self.next.to_string();
        self.next += 1;
        // Serialized directly: a `Value` would reorder the keys of `params`.
        #[derive(Serialize)]
        struct Request<'a, P> {
            id: &'a str,
            method: &'a str,
            params: P,
            #[serde(rename = "authToken")]
            token: &'a str,
        }
        let mut bytes = serde_json::to_vec(&Request {
            id: &id,
            method,
            params,
            token: &self.token,
        })
        .map_err(|e| e.to_string())?;
        if bytes.len() > MAX_FRAME {
            return Err("Java request exceeds 8 MiB".into());
        }
        bytes.push(b'\n');
        let check = || {
            if self.cancelled.load(Ordering::Acquire) {
                return Err("Java request cancelled".into());
            }
            deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| format!("Java {method} timed out"))
        };
        check()?;
        self.in_flight = true;
        self.input
            .as_ref()
            .unwrap()
            .send((bytes, deadline))
            .map_err(|_| self.failure("Java request pipe closed"))?;
        loop {
            let response = self.output.recv_timeout(POLL.min(check()?));
            check()?;
            match response {
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(self.failure("Java helper disconnected"));
                }
                Ok(Err(e)) => return Err(self.failure(&format!("Java {method} failed: {e}"))),
                Ok(Ok(frame)) => {
                    let reply = decode(&frame, &id)?;
                    check()?;
                    self.in_flight = false;
                    return Ok(reply);
                }
            }
        }
    }

    fn failure(&self, message: &str) -> String {
        let mut log = self.log.lock().unwrap_or_else(PoisonError::into_inner);
        let text = String::from_utf8_lossy(log.make_contiguous());
        format!(
            "{message}. Check Java 17+ and rebuild blue-java.jar. {}",
            text.trim()
        )
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        // Closing the request channel drops stdin in the worker, requesting
        // clean EOF shutdown. Never block on a pipe inherited by guest code.
        self.input.take();
        let start = Instant::now();
        while !self.in_flight
            && !self.cancelled.load(Ordering::Acquire)
            && start.elapsed() < Duration::from_millis(300)
        {
            if matches!(self.child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn read_frame(input: &mut impl BufRead) -> io::Result<Vec<u8>> {
    let mut frame = Vec::new();
    input
        .take(MAX_FRAME as u64 + 1)
        .read_until(b'\n', &mut frame)?;
    if frame.pop() != Some(b'\n') {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "missing, truncated or oversized reply",
        ));
    }
    Ok(frame)
}

fn decode(frame: &[u8], id: &str) -> Result<Reply, String> {
    let mut reply: Value =
        serde_json::from_slice(frame).map_err(|e| format!("Invalid Java reply: {e}"))?;
    if reply["id"].as_str() != Some(id) {
        return Err("Mismatched Java reply ID".into());
    }
    let result = match reply["ok"].as_bool() {
        Some(true) if reply["result"].is_object() && reply["error"].is_null() => {
            Ok(reply["result"].take())
        }
        Some(false) if reply["error"].is_object() && reply["result"].is_null() => {
            let e = &reply["error"];
            let code = e["code"].as_str().unwrap_or("JAVA_ERROR");
            let mut details = format!(
                "{code}: {}",
                e["message"].as_str().unwrap_or("Java execution failed")
            );
            for field in ["line", "column"] {
                if let Some(n) = e[field].as_i64() {
                    details.push_str(&format!(" ({field} {n})"));
                }
            }
            Err(details)
        }
        _ => return Err("Invalid Java response envelope".into()),
    };
    Ok(Reply {
        result,
        stdout: reply["stdout"].as_str().unwrap_or_default().to_owned(),
        stderr: reply["stderr"].as_str().unwrap_or_default().to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_truncated_mismatched_and_corrupt_replies() {
        assert!(read_frame(&mut &b"{}"[..]).is_err());
        assert!(read_frame(&mut vec![b'x'; MAX_FRAME + 1].as_slice()).is_err());
        assert!(decode(br#"{"id":"1","ok":true,"result":{}}"#, "2").is_err());
        assert!(decode(br#"{"id":"1","ok":true,"result":null}"#, "1").is_err());
        assert!(decode(b"!", "1").is_err());
        let reply = decode(
            br#"{"id":"1","ok":false,"error":{"code":"TEST","message":"bad","line":4},"stderr":"details"}"#,
            "1",
        )
        .unwrap();
        assert_eq!(reply.result.unwrap_err(), "TEST: bad (line 4)");
        assert_eq!(reply.stderr, "details");
    }

    #[test]
    #[ignore = "requires BLUE_JAVA_JAR"]
    fn evaluation_timeout_stops_an_initialized_guest() {
        let jar = std::env::var_os("BLUE_JAVA_JAR")
            .expect("Set BLUE_JAVA_JAR to the standalone helper JAR");
        let config = JavaConfig::new(jar, std::env::temp_dir());
        let (mut helper, ready) = Helper::start(&config, Arc::default()).unwrap();
        assert!(ready);
        helper.timeout = Duration::from_millis(200);
        let error = helper
            .call(
                "jython.evalInstrument",
                json!({"code":"import time\ntime.sleep(30)"}),
            )
            .unwrap_err();
        assert!(error.contains("jython.evalInstrument timed out"), "{error}");
        assert!(helper.in_flight);
    }
}

#[cfg(test)]
mod java_lookup {
    use super::*;

    #[test]
    fn java_comes_from_an_absolute_path_entry_only() {
        let root = std::env::temp_dir().join(format!("blue-java-path-{}", std::process::id()));
        let name = if cfg!(windows) { "java.exe" } else { "java" };
        let (plain, real) = (root.join("plain"), root.join("real"));
        for folder in [&plain, &real] {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join(name), "").unwrap();
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let run = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(real.join(name), run).unwrap();
        }
        // A planted java beside the project, named by relative and empty entries.
        let relative = std::env::join_paths([Path::new(""), Path::new(".")]).unwrap();
        assert_eq!(first_java(&relative), None);
        let entries = [Path::new("."), &plain, &real];
        let found = first_java(&std::env::join_paths(entries).unwrap());
        // A relative entry that does reach a runnable java from here.
        #[cfg(unix)]
        {
            let up = std::env::current_dir().unwrap().components().count() - 1;
            let planted: PathBuf = std::iter::repeat_n(Path::new(".."), up)
                .chain([real.strip_prefix("/").unwrap()])
                .collect();
            assert!(planted.join(name).is_file(), "{planted:?}");
            assert_eq!(first_java(planted.as_os_str()), None);
        }
        // Windows has no executable bit, so the first file counts there.
        let expected = if cfg!(unix) { &real } else { &plain };
        assert_eq!(found, Some(expected.join(name)));
        std::fs::remove_dir_all(root).unwrap();
    }
}
