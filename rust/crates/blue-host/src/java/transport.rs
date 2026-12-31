//! One serial stream per trusted compilation or console. Blocking pipe I/O runs off the
//! owning thread so cancellation can always kill and reap a wedged helper.
use super::JavaConfig;
use blue_data::project::ClojureDependency;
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
    child: Option<Child>,
    #[cfg(test)]
    fake_killed: Option<Arc<AtomicBool>>,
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

#[cfg(test)]
type FakeRespond = Box<dyn FnMut(&str, &Value) -> Result<Value, String> + Send>;

#[cfg(test)]
pub(super) struct FakeHelper {
    pub(super) killed: Arc<AtomicBool>,
    pub(super) respond: FakeRespond,
}

#[cfg(test)]
type TestLauncher = Box<dyn FnMut(&JavaConfig) -> Result<FakeHelper, String>>;

#[cfg(test)]
thread_local! {
    static TEST_LAUNCHER: std::cell::RefCell<Option<TestLauncher>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
pub(super) fn with_test_launcher<R>(
    launcher: impl FnMut(&JavaConfig) -> Result<FakeHelper, String> + 'static,
    run: impl FnOnce() -> R,
) -> R {
    let previous = TEST_LAUNCHER.with(|slot| slot.borrow_mut().replace(Box::new(launcher)));
    struct Restore(Option<TestLauncher>);
    impl Drop for Restore {
        fn drop(&mut self) {
            TEST_LAUNCHER.with(|slot| *slot.borrow_mut() = self.0.take());
        }
    }
    let _restore = Restore(previous);
    run()
}

fn dependency_params(deps: &[ClojureDependency]) -> Vec<Value> {
    deps.iter()
        .map(|dep| json!({ "coordinates": dep.coordinates, "version": dep.version }))
        .collect()
}

fn sanitize_helper_message(message: &str) -> String {
    let mut cleaned = String::new();
    for c in message.trim().chars().take(512) {
        if c.is_control()
            || matches!(
                c,
                '\u{00ad}'
                    | '\u{061c}'
                    | '\u{200b}'..='\u{200f}'
                    | '\u{2028}'..='\u{202e}'
                    | '\u{2060}'..='\u{2069}'
                    | '\u{feff}'
                    | '\u{e0000}'..='\u{e007f}'
            )
        {
            cleaned.extend(c.escape_unicode());
        } else {
            cleaned.push(c);
        }
    }
    cleaned
}

fn verify_dependencies_loaded(
    status: &Value,
    expected: &[ClojureDependency],
) -> Result<(), String> {
    let Some(loaded) = status["dependenciesLoaded"].as_array() else {
        return Err("Invalid Java project session".into());
    };
    if loaded.len() != expected.len() {
        return Err(format!(
            "Invalid Java project session: expected {} Clojure libraries, got {}",
            expected.len(),
            loaded.len()
        ));
    }
    for (want, got) in expected.iter().zip(loaded.iter()) {
        let coords = got["coordinates"].as_str().map(str::trim);
        let version = got["version"].as_str().map(str::trim);
        if coords != Some(want.coordinates.as_str()) || version != Some(want.version.as_str()) {
            return Err(format!(
                "Java helper returned unexpected Clojure library status for {} {}",
                want.coordinates, want.version
            ));
        }
        if got["status"].as_str() != Some("loaded") {
            let detail = got["message"]
                .as_str()
                .map(sanitize_helper_message)
                .filter(|message| !message.is_empty())
                .map(|message| format!(": {message}"))
                .unwrap_or_default();
            return Err(format!(
                "Failed to load Clojure library {} {}{detail}",
                want.coordinates, want.version
            ));
        }
    }
    Ok(())
}

fn user_library(path: &Path) -> Result<String, String> {
    if !path.is_absolute() {
        return Err("Use an absolute path for the Python library folder.".into());
    }
    let folder = path.canonicalize().map_err(|error| {
        format!(
            "Cannot open Python library folder {}: {error}",
            path.display()
        )
    })?;
    std::fs::read_dir(&folder).map_err(|error| {
        format!(
            "Cannot read Python library folder {}: {error}",
            path.display()
        )
    })?;
    folder
        .into_os_string()
        .into_string()
        .map_err(|_| "Java requires a Unicode Python library path.".into())
}

impl Helper {
    pub(super) fn start(
        config: &JavaConfig,
        clojure_dependencies: &[ClojureDependency],
        cancelled: Arc<AtomicBool>,
    ) -> Result<(Self, bool), String> {
        if cancelled.load(Ordering::Acquire) {
            return Err("Java request cancelled".into());
        }
        let validated = super::validate_clojure_dependencies(clojure_dependencies)?;
        // The Java helper creates absent user roots. Check on the host worker
        // first, before a typo can create a folder or launch a process.
        let user_lib = config
            .user_python_lib
            .as_deref()
            .map(user_library)
            .transpose()?;
        let token = format!("{:016x}", RandomState::new().hash_one(std::process::id()));
        #[cfg(test)]
        let fake = TEST_LAUNCHER.with(|slot| slot.borrow_mut().as_mut().map(|f| f(config)));
        #[cfg(test)]
        let (mut helper, mut init) = if let Some(fake) = fake {
            let mut fake = fake?;
            let (tx, requests) = mpsc::channel::<(Vec<u8>, Instant)>();
            let (replies, rx) = mpsc::channel();
            let helper = Self {
                child: None,
                fake_killed: Some(fake.killed),
                input: Some(tx),
                output: rx,
                log: Log::default(),
                token: token.clone(),
                next: 0,
                timeout: config.timeout.min(Duration::from_secs(120)),
                cancelled,
                in_flight: true,
            };
            thread::Builder::new()
                .name("blue-java-fake-rpc".into())
                .spawn(move || {
                    for (frame, deadline) in requests {
                        if Instant::now() >= deadline {
                            break;
                        }
                        let req: Value = serde_json::from_slice(&frame).unwrap();
                        let id = req["id"].as_str().unwrap().to_owned();
                        let method = req["method"].as_str().unwrap().to_owned();
                        let params = req["params"].clone();
                        let envelope = match (fake.respond)(&method, &params) {
                            Ok(result) => json!({
                                "id": id,
                                "ok": true,
                                "result": result,
                                "error": Value::Null,
                                "stdout": "",
                                "stderr": ""
                            }),
                            Err(message) => json!({
                                "id": id,
                                "ok": false,
                                "result": Value::Null,
                                "error": { "code": "FAKE_ERROR", "message": message },
                                "stdout": "",
                                "stderr": ""
                            }),
                        };
                        let bytes = serde_json::to_vec(&envelope).unwrap();
                        if replies.send(Ok(bytes)).is_err() {
                            break;
                        }
                    }
                })
                .map_err(|e| e.to_string())?;
            let init = json!({
                "projectSessionId": 1,
                "projectDir": config.project_dir.to_string_lossy(),
                "jythonPythonLibRoot": config.jar.with_file_name("pythonLib").to_string_lossy(),
                "clojureDependencies": dependency_params(&validated)
            });
            (helper, init)
        } else {
            Self::spawn_real(config, &validated, &token, cancelled)?
        };
        #[cfg(not(test))]
        let (mut helper, mut init) = Self::spawn_real(config, &validated, &token, cancelled)?;
        if let Some(path) = user_lib {
            init["jythonUserPythonLibRoot"] = Value::String(path);
        }
        let health = helper.call("runtime.health", json!({}))?;
        if !health["methods"]
            .as_array()
            .is_some_and(|methods| methods.iter().any(|m| m == "session.init"))
        {
            return Err("Incompatible Blue Java helper. Rebuild the JAR.".into());
        }
        let status = helper.call("session.init", init)?;
        if status["projectSessionId"] != 1 {
            return Err("Invalid Java project session".into());
        }
        verify_dependencies_loaded(&status, &validated)?;
        let ready = status["jythonReady"]
            .as_bool()
            .ok_or("Missing Jython status")?;
        Ok((helper, ready))
    }

    fn spawn_real(
        config: &JavaConfig,
        validated: &[ClojureDependency],
        token: &str,
        cancelled: Arc<AtomicBool>,
    ) -> Result<(Self, Value), String> {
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
            "clojureDependencies":dependency_params(validated)
        });
        // The private pipes are the transport boundary. Keep the helper's
        // existing per-session token check even though it binds no sockets.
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
                token,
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
            child: Some(child),
            #[cfg(test)]
            fake_killed: None,
            input: Some(tx),
            output: rx,
            log: Log::default(),
            token: token.to_owned(),
            next: 0,
            timeout: config.timeout.min(Duration::from_secs(120)),
            cancelled,
            in_flight: true,
        };
        let child = helper.child.as_mut().unwrap();
        let mut writer = child.stdin.take().unwrap();
        let mut reader = BufReader::new(child.stdout.take().unwrap());
        let mut stderr = child.stderr.take().unwrap();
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
        Ok((helper, init))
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
        #[cfg(test)]
        if let Some(killed) = self.fake_killed.take() {
            if self.in_flight || self.cancelled.load(Ordering::Acquire) {
                killed.store(true, Ordering::Release);
            }
            return;
        }
        let Some(child) = self.child.as_mut() else {
            return;
        };
        let start = Instant::now();
        while !self.in_flight
            && !self.cancelled.load(Ordering::Acquire)
            && start.elapsed() < Duration::from_millis(300)
        {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = child.kill();
        let _ = child.wait();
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
    fn user_python_library_is_checked_before_launch_and_sent_with_the_packaged_root() {
        let folder = std::env::temp_dir();
        let mut config = JavaConfig::new(folder.join("fake.jar"), &folder);
        with_test_launcher(
            |config| {
                let user = config
                    .user_python_lib
                    .as_ref()
                    .map(|path| path.canonicalize().unwrap());
                let packaged = config.jar.with_file_name("pythonLib");
                Ok(FakeHelper {
                    killed: Arc::default(),
                    respond: Box::new(move |method, params| {
                        Ok(match method {
                            "runtime.health" => json!({ "methods": ["session.init"] }),
                            "session.init" => {
                                assert_eq!(params["jythonPythonLibRoot"], json!(packaged));
                                assert_eq!(params["jythonUserPythonLibRoot"], json!(user));
                                json!({"projectSessionId":1, "jythonReady":true, "dependenciesLoaded":[]})
                            }
                            "session.close" => json!({}),
                            other => panic!("unexpected method {other}"),
                        })
                    }),
                })
            },
            || {
                Helper::start(&config, &[], Arc::default()).unwrap();
                config.user_python_lib = Some(folder.clone());
                Helper::start(&config, &[], Arc::default()).unwrap();
                config.user_python_lib = Some("relative".into());
                assert!(
                    Helper::start(&config, &[], Arc::default())
                        .err()
                        .unwrap()
                        .contains("absolute")
                );
                let missing = folder.join(format!("absent-blue-library-{}", std::process::id()));
                config.user_python_lib = Some(missing.clone());
                assert_eq!(
                    Helper::start(&config, &[], Arc::new(AtomicBool::new(true)))
                        .err()
                        .unwrap(),
                    "Java request cancelled"
                );
                assert!(
                    Helper::start(&config, &[], Arc::default())
                        .err()
                        .unwrap()
                        .contains("absent-blue-library")
                );
                assert!(!missing.exists());
            },
        );
    }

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
        let (mut helper, ready) = Helper::start(&config, &[], Arc::default()).unwrap();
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

    fn dep(coordinates: &str, version: &str) -> ClojureDependency {
        ClojureDependency {
            coordinates: coordinates.into(),
            version: version.into(),
        }
    }

    #[test]
    fn malformed_clojure_dependencies_rejected_before_spawning_helper() {
        let spawns = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let spawns_seen = spawns.clone();
        let bad_cases = [
            dep("bad-no-slash", "1.0.0"),
            dep("org/two/slashes", "1.0.0"),
            dep("org/\"quote\"", "1.0.0"),
            dep("org/lib", "1.0 (evil)"),
            dep("", "1.0.0"),
            dep("org/lib", " "),
            dep("org/lib\n", "1.0\t0"),
            dep("../foo", "1.0.0"),
            dep("org/..", "1.0.0"),
            dep("org/.hidden", "1.0.0"),
            dep("org/lib", "1..0"),
            dep("org/lib", ".."),
            dep("org/lib", "."),
        ];
        with_test_launcher(
            move |_| {
                spawns_seen.fetch_add(1, Ordering::SeqCst);
                panic!("helper must not spawn for malformed dependencies");
            },
            || {
                let config = JavaConfig::new("fake.jar", std::env::temp_dir());
                for bad in &bad_cases {
                    let error = Helper::start(&config, std::slice::from_ref(bad), Arc::default())
                        .err()
                        .unwrap_or_else(|| panic!("expected error for {bad:?}"));
                    assert!(
                        error.contains(&format!("{:?}", bad.coordinates))
                            || error.contains(&format!("{:?}", bad.version)),
                        "error must name offending entry {bad:?}: {error}"
                    );
                }
            },
        );
        assert_eq!(spawns.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn library_failure_names_offending_coordinates_version_and_message() {
        let deps = vec![
            dep("org.clojure/data.json", "2.5.1"),
            dep("example/missing", "9.9.9"),
        ];
        with_test_launcher(
            |_| {
                Ok(FakeHelper {
                    killed: Arc::new(AtomicBool::new(false)),
                    respond: Box::new(|method, params| {
                        Ok(match method {
                            "runtime.health" => json!({ "methods": ["session.init"] }),
                            "session.init" => {
                                assert_eq!(
                                    params["clojureDependencies"],
                                    json!([
                                        { "coordinates": "org.clojure/data.json", "version": "2.5.1" },
                                        { "coordinates": "example/missing", "version": "9.9.9" }
                                    ])
                                );
                                json!({
                                    "projectSessionId": 1,
                                    "jythonReady": true,
                                    "dependenciesLoaded": [
                                        { "coordinates": "org.clojure/data.json", "version": "2.5.1", "status": "loaded" },
                                        { "coordinates": "example/missing", "version": "9.9.9", "status": "failed", "message": "  artifact not found in Central or Clojars  " }
                                    ]
                                })
                            }
                            other => panic!("unexpected method {other}"),
                        })
                    }),
                })
            },
            || {
                let config = JavaConfig::new("fake.jar", std::env::temp_dir());
                let err = Helper::start(&config, &deps, Arc::default()).err().unwrap();
                assert!(err.contains("example/missing"), "{err}");
                assert!(err.contains("9.9.9"), "{err}");
                assert!(err.contains("artifact not found"), "{err}");
            },
        );
    }

    #[test]
    fn verify_dependencies_loaded_sanitizes_control_and_bidi_characters() {
        let deps = vec![dep("example/hostile", "1.0.0")];
        let status = json!({
            "dependenciesLoaded": [{
                "coordinates": "example/hostile",
                "version": "1.0.0",
                "status": "failed",
                "message": "bad\x1b[31m\n\r\u{202e}spoof\u{200b}end"
            }]
        });
        let err = verify_dependencies_loaded(&status, &deps).unwrap_err();
        assert!(err.contains("example/hostile 1.0.0"), "{err}");
        assert!(!err.contains('\x1b'), "{err}");
        assert!(!err.contains('\n'), "{err}");
        assert!(!err.contains('\r'), "{err}");
        assert!(!err.contains('\u{202e}'), "{err}");
        assert!(!err.contains('\u{200b}'), "{err}");
        assert!(err.contains("\\u{1b}"), "{err}");
        assert!(err.contains("\\u{202e}"), "{err}");
    }

    #[test]
    fn cancel_during_session_init_aborts_and_kills_helper() {
        let killed = Arc::new(AtomicBool::new(false));
        let killed_clone = killed.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancel_clone = cancelled.clone();
        let deps = vec![dep("org.clojure/data.json", "2.5.1")];
        with_test_launcher(
            move |_| {
                let cancel_clone = cancel_clone.clone();
                Ok(FakeHelper {
                    killed: killed_clone.clone(),
                    respond: Box::new(move |method, _| {
                        if method == "runtime.health" {
                            return Ok(json!({ "methods": ["session.init"] }));
                        }
                        if method == "session.init" {
                            let cancel = cancel_clone.clone();
                            thread::spawn(move || {
                                thread::sleep(Duration::from_millis(30));
                                cancel.store(true, Ordering::Release);
                            });
                            thread::sleep(Duration::from_millis(500));
                            return Ok(json!({
                                "projectSessionId": 1,
                                "jythonReady": true,
                                "dependenciesLoaded": [
                                    { "coordinates": "org.clojure/data.json", "version": "2.5.1", "status": "loaded" }
                                ]
                            }));
                        }
                        panic!("unexpected method {method}");
                    }),
                })
            },
            || {
                let config = JavaConfig::new("fake.jar", std::env::temp_dir());
                let start = Instant::now();
                let err = Helper::start(&config, &deps, cancelled).err().unwrap();
                assert!(err.contains("cancelled"), "{err}");
                assert!(start.elapsed() < Duration::from_millis(400));
            },
        );
        assert!(killed.load(Ordering::Acquire));
    }

    #[test]
    fn timeout_during_session_init_fails_and_kills_helper() {
        let killed = Arc::new(AtomicBool::new(false));
        let killed_clone = killed.clone();
        let deps = vec![dep("org.clojure/data.json", "2.5.1")];
        with_test_launcher(
            move |_| {
                Ok(FakeHelper {
                    killed: killed_clone.clone(),
                    respond: Box::new(|method, _| {
                        if method == "runtime.health" {
                            return Ok(json!({ "methods": ["session.init"] }));
                        }
                        thread::sleep(Duration::from_millis(500));
                        Ok(json!({
                            "projectSessionId": 1,
                            "jythonReady": true,
                            "dependenciesLoaded": []
                        }))
                    }),
                })
            },
            || {
                let mut config = JavaConfig::new("fake.jar", std::env::temp_dir());
                config.timeout = Duration::from_millis(60);
                let err = Helper::start(&config, &deps, Arc::default()).err().unwrap();
                assert!(err.contains("session.init timed out"), "{err}");
            },
        );
        assert!(killed.load(Ordering::Acquire));
    }

    #[test]
    #[ignore = "requires BLUE_JAVA_JAR and network access (or local Maven cache)"]
    fn downloads_real_clojure_library_and_evaluates_code() {
        let jar = std::env::var_os("BLUE_JAVA_JAR")
            .expect("Set BLUE_JAVA_JAR to the standalone helper JAR");
        let deps = vec![dep("org.clojure/data.json", "2.5.1")];
        let config =
            JavaConfig::new(jar, std::env::temp_dir()).with_clojure_dependencies(deps.clone());
        let (mut helper, _) = Helper::start(&config, &deps, Arc::default()).unwrap();
        let reply = helper
            .call(
                "clojure.eval",
                json!({
                    "code": "(require '[clojure.data.json :as json]) (json/write-str {:ok true})"
                }),
            )
            .unwrap();
        assert_eq!(reply["value"].as_str(), Some("{\"ok\":true}"));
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
