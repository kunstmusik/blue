//! Opt-in, bounded external score command runner.
//! Mirrors packages/blue-score-host/index.cjs and external-executor.ts (MIT).
use super::Options;
use blue_data::project::{HostReply, HostRequest, ProjectDocument};
use std::{
    collections::{HashSet, hash_map::RandomState},
    fs::{self, File, OpenOptions},
    hash::{BuildHasher, Hasher},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

pub const EXTERNAL_DISABLED: &str = "External command execution is disabled.";

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_OUTPUT_BYTES: usize = 1024 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(20);
// 2000-01-01T00:00:00Z, matching Electron's backdated $outfile marker.
const BACKDATED_MARKER_SECS: u64 = 946_684_800;
const TEMP_ATTEMPTS: usize = 16;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempFiles {
    paths: Vec<PathBuf>,
}

impl TempFiles {
    fn new() -> Self {
        Self { paths: Vec::new() }
    }

    fn push(&mut self, path: PathBuf) {
        self.paths.push(path);
    }
}

impl Drop for TempFiles {
    fn drop(&mut self) {
        for path in &self.paths {
            let _ = fs::remove_file(path);
        }
    }
}

struct OutputMarker {
    modified: Option<SystemTime>,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
}

impl OutputMarker {
    fn capture(meta: &fs::Metadata) -> Self {
        Self {
            modified: meta.modified().ok(),
            #[cfg(unix)]
            dev: std::os::unix::fs::MetadataExt::dev(meta),
            #[cfg(unix)]
            ino: std::os::unix::fs::MetadataExt::ino(meta),
        }
    }

    fn matches(&self, meta: &fs::Metadata) -> bool {
        let time_same = self.modified.is_some() && meta.modified().ok() == self.modified;
        #[cfg(unix)]
        {
            time_same
                && std::os::unix::fs::MetadataExt::dev(meta) == self.dev
                && std::os::unix::fs::MetadataExt::ino(meta) == self.ino
        }
        #[cfg(not(unix))]
        {
            time_same
        }
    }
}

fn random_hex() -> String {
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u32(std::process::id());
    hasher.write_u64(TEMP_COUNTER.fetch_add(1, Ordering::Relaxed));
    format!("{:016x}", hasher.finish())
}

fn create_temp_file(
    dir: &Path,
    prefix: &str,
    suffix: &str,
    content: &str,
) -> Result<(String, PathBuf, File), String> {
    for _ in 0..TEMP_ATTEMPTS {
        let name = format!("{prefix}{}{suffix}", random_hex());
        let full_path = dir.join(&name);
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        match opts.open(&full_path) {
            Ok(mut file) => {
                if let Err(err) = file.write_all(content.as_bytes()) {
                    let _ = fs::remove_file(&full_path);
                    return Err(format!("Failed to create temp file: {err}"));
                }
                if let Err(err) = file.flush() {
                    let _ = fs::remove_file(&full_path);
                    return Err(format!("Failed to create temp file: {err}"));
                }
                return Ok((name, full_path, file));
            }
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(format!("Failed to create temp file: {err}")),
        }
    }
    Err("Failed to allocate unique temporary file".into())
}

fn prepare_command_line(command_line: &str, input_name: &str, output_name: Option<&str>) -> String {
    let template = if command_line.contains("$infile") {
        command_line.to_owned()
    } else {
        format!("{command_line} $infile")
    };
    let command = template.replace("$infile", input_name);
    let command = match output_name {
        Some(out) => command.replace("$outfile", out),
        None => command,
    };
    command.trim().to_owned()
}

fn parse_path_entries(content: &str, home_dir: Option<&str>) -> Vec<String> {
    let mut entries = Vec::new();
    for raw in content.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line == "~" {
            if let Some(home) = home_dir.filter(|h| !h.is_empty()) {
                entries.push(home.to_owned());
            }
        } else if let Some(rest) = line.strip_prefix("~/") {
            if let Some(home) = home_dir.filter(|h| !h.is_empty()) {
                entries.push(format!("{}/{rest}", home.trim_end_matches('/')));
            }
        } else {
            entries.push(line.to_owned());
        }
    }
    entries
}

#[cfg(target_os = "macos")]
fn read_macos_system_paths(home_dir: Option<&str>) -> Vec<String> {
    let mut entries = fs::read_to_string("/etc/paths")
        .map(|s| parse_path_entries(&s, home_dir))
        .unwrap_or_default();
    if let Ok(read_dir) = fs::read_dir("/etc/paths.d") {
        let mut names: Vec<String> = read_dir
            .filter_map(Result::ok)
            .filter(|entry| {
                entry
                    .file_type()
                    .is_ok_and(|ft| ft.is_file() || ft.is_symlink())
            })
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect();
        names.sort();
        for name in names {
            if let Ok(content) = fs::read_to_string(Path::new("/etc/paths.d").join(name)) {
                entries.extend(parse_path_entries(&content, home_dir));
            }
        }
    }
    entries
}

fn dedup_non_empty(entries: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for entry in entries {
        if !entry.is_empty() && seen.insert(entry.clone()) {
            result.push(entry);
        }
    }
    result
}

/// Pure helper mirroring Electron's `buildExternalProcessEnv` PATH merge.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub(crate) fn build_macos_path(
    base_path: &str,
    home_dir: Option<&str>,
    is_arm64: bool,
    system_paths: &[String],
) -> String {
    let system_set: HashSet<&str> = ["/usr/bin", "/bin", "/usr/sbin", "/sbin"]
        .into_iter()
        .collect();
    let arch_preferred: &[&str] = if is_arm64 {
        &[
            "/opt/homebrew/bin",
            "/opt/homebrew/sbin",
            "/usr/local/bin",
            "/usr/local/sbin",
            "/opt/local/bin",
            "/opt/local/sbin",
        ]
    } else {
        &[
            "/usr/local/bin",
            "/usr/local/sbin",
            "/opt/homebrew/bin",
            "/opt/homebrew/sbin",
            "/opt/local/bin",
            "/opt/local/sbin",
        ]
    };
    let mut candidates: Vec<String> = arch_preferred.iter().map(|&s| s.to_owned()).collect();
    if let Some(home) = home_dir.filter(|h| !h.is_empty()) {
        let home = home.trim_end_matches('/');
        candidates.push(format!("{home}/.local/bin"));
        candidates.push(format!("{home}/bin"));
    }
    candidates.extend(system_paths.iter().cloned());
    candidates.extend(
        ["/usr/bin", "/bin", "/usr/sbin", "/sbin"]
            .into_iter()
            .map(str::to_owned),
    );

    let existing = dedup_non_empty(base_path.split(':').map(str::to_owned));
    let existing_set: HashSet<String> = existing.iter().cloned().collect();
    let mut missing_non_system = Vec::new();
    let mut missing_system = Vec::new();
    for candidate in dedup_non_empty(candidates) {
        if existing_set.contains(&candidate) {
            continue;
        }
        if system_set.contains(candidate.as_str()) {
            missing_system.push(candidate);
        } else {
            missing_non_system.push(candidate);
        }
    }
    let first_system = existing
        .iter()
        .position(|entry| system_set.contains(entry.as_str()));
    let mut merged = Vec::new();
    match first_system {
        None => {
            merged.extend(existing);
            merged.extend(missing_non_system);
            merged.extend(missing_system);
        }
        Some(index) => {
            merged.extend(existing[..index].iter().cloned());
            merged.extend(missing_non_system);
            merged.extend(existing[index..].iter().cloned());
            merged.extend(missing_system);
        }
    }
    merged.join(":")
}

#[cfg(unix)]
fn terminate_process_group(child: &mut Child) {
    let pid = child.id();
    if pid > 0 && pid <= i32::MAX as u32 {
        // SAFETY: `pid` is the leader of the child's own process group
        // created via `process_group(0)`. Negating it signals only that group.
        unsafe extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }
        const SIGKILL: i32 = 9;
        unsafe {
            let _ = kill(-(pid as i32), SIGKILL);
        }
    }
    let _ = child.kill();
}

#[cfg(windows)]
fn terminate_process_group(child: &mut Child) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let pid = child.id();
    if pid > 0 {
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let taskkill = Path::new(&root).join("System32").join("taskkill.exe");
        let status = Command::new(taskkill)
            .args(["/pid", &pid.to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        if status.is_ok_and(|s| s.success()) {
            return;
        }
    }
    let _ = child.kill();
}

#[cfg(not(any(unix, windows)))]
fn terminate_process_group(child: &mut Child) {
    let _ = child.kill();
}

fn spawn_bounded_reader<R: Read + Send + 'static>(
    mut stream: R,
    overflow: Arc<AtomicBool>,
) -> mpsc::Receiver<Result<Vec<u8>, String>> {
    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    if buf.len() + n > MAX_OUTPUT_BYTES {
                        overflow.store(true, Ordering::Release);
                        let _ = tx.send(Err(
                            "External score generator exceeded the process output limit.".into(),
                        ));
                        return;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(err) => {
                    let _ = tx.send(Err(format!("Failed to read process output: {err}")));
                    return;
                }
            }
        }
        let _ = tx.send(Ok(buf));
    });
    rx
}

fn format_exit_error(status: std::process::ExitStatus, stdout: &[u8], stderr: &[u8]) -> String {
    let head = {
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            if let Some(code) = status.code() {
                format!("External score generator exited with status {code}.")
            } else if let Some(sig) = status.signal() {
                format!("External score generator exited with signal {sig}.")
            } else {
                "External score generator failed.".to_owned()
            }
        }
        #[cfg(not(unix))]
        {
            match status.code() {
                Some(code) => format!("External score generator exited with status {code}."),
                None => "External score generator failed.".to_owned(),
            }
        }
    };
    let mut parts = vec![head];
    for (name, bytes) in [("stderr", stderr), ("stdout", stdout)] {
        let text = String::from_utf8_lossy(bytes);
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            parts.push(format!("{name}:\n{trimmed}"));
        }
    }
    parts.join("\n")
}

fn resolve_cwd(project_dir: Option<&Path>) -> PathBuf {
    project_dir
        .and_then(|dir| dir.canonicalize().ok())
        .filter(|dir| dir.is_dir())
        .unwrap_or_else(std::env::temp_dir)
}

fn effective_timeout(external_timeout: Option<Duration>) -> Duration {
    match external_timeout {
        Some(timeout) if !timeout.is_zero() => timeout.min(DEFAULT_TIMEOUT),
        _ => DEFAULT_TIMEOUT,
    }
}

fn read_outfile(path: &Path, marker: &OutputMarker) -> Result<String, String> {
    let file = File::open(path).map_err(|err| format!("Failed to read $outfile: {err}"))?;
    let meta = file.metadata().ok();
    let mut bytes = Vec::new();
    file.take(MAX_OUTPUT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| format!("Failed to read $outfile: {err}"))?;
    if bytes.len() > MAX_OUTPUT_BYTES {
        return Err("External score generator exceeded the process output limit.".into());
    }
    let score = String::from_utf8_lossy(&bytes).into_owned();
    if score.is_empty()
        && let Some(meta) = meta
        && marker.matches(&meta)
    {
        return Err("External score generator did not write $outfile.".into());
    }
    Ok(score)
}

/// Run an external score command under explicit opt-in options.
/// Refuses with `EXTERNAL_DISABLED` before creating temp files or spawning.
pub fn run_external_score_command(
    command_line: &str,
    text: &str,
    options: &Options,
) -> Result<String, String> {
    if !options.external {
        return Err(EXTERNAL_DISABLED.into());
    }
    if options.cancelled.load(Ordering::Acquire) {
        return Err("External score generation was cancelled.".into());
    }
    if command_line.trim().is_empty() && text.trim().is_empty() {
        return Err("No command line or text to execute.".into());
    }

    let cwd = resolve_cwd(options.project_dir.as_deref());
    let mut files = TempFiles::new();

    let (input_name, input_path, input_file) =
        create_temp_file(&cwd, "blue-ext-in-", ".txt", text)?;
    files.push(input_path);
    drop(input_file);

    let output = if command_line.contains("$outfile") {
        let (out_name, out_path, out_file) = create_temp_file(&cwd, "blue-ext-out-", ".sco", "")?;
        files.push(out_path.clone());
        let marker_time = SystemTime::UNIX_EPOCH + Duration::from_secs(BACKDATED_MARKER_SECS);
        out_file
            .set_modified(marker_time)
            .map_err(|err| format!("Failed to create temp file: {err}"))?;
        let meta = out_file
            .metadata()
            .map_err(|err| format!("Failed to create temp file: {err}"))?;
        drop(out_file);
        Some((out_name, out_path, OutputMarker::capture(&meta)))
    } else {
        None
    };

    let cmd_str = prepare_command_line(
        command_line,
        &input_name,
        output.as_ref().map(|(name, _, _)| name.as_str()),
    );

    let mut command = {
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            let mut c = Command::new("/bin/sh");
            c.arg("-c").arg(&cmd_str).process_group(0);
            c
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let mut c = Command::new("powershell.exe");
            c.args(["-NoProfile", "-Command", &cmd_str])
                .creation_flags(CREATE_NO_WINDOW);
            c
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = &cmd_str;
            return Err("External score commands are not supported on this platform.".into());
        }
    };

    command
        .current_dir(&cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(target_os = "macos")]
    {
        let base_path = std::env::var("PATH").unwrap_or_default();
        let home_dir = std::env::var("HOME").ok();
        let system_paths = read_macos_system_paths(home_dir.as_deref());
        let merged = build_macos_path(
            &base_path,
            home_dir.as_deref(),
            cfg!(target_arch = "aarch64"),
            &system_paths,
        );
        command.env("PATH", merged);
    }

    let mut child = command
        .spawn()
        .map_err(|err| format!("Failed to start external score generator: {err}"))?;

    let overflow = Arc::new(AtomicBool::new(false));
    let stdout_rx = child
        .stdout
        .take()
        .map(|s| spawn_bounded_reader(s, overflow.clone()));
    let stderr_rx = child
        .stderr
        .take()
        .map(|s| spawn_bounded_reader(s, overflow.clone()));

    let timeout = effective_timeout(options.external_timeout);
    let started = Instant::now();
    let status = loop {
        if options.cancelled.load(Ordering::Acquire) {
            terminate_process_group(&mut child);
            let _ = child.wait();
            return Err("External score generation was cancelled.".into());
        }
        if overflow.load(Ordering::Acquire) {
            terminate_process_group(&mut child);
            let _ = child.wait();
            return Err("External score generator exceeded the process output limit.".into());
        }
        if started.elapsed() >= timeout {
            terminate_process_group(&mut child);
            let _ = child.wait();
            return Err(format!(
                "External score generation timed out after {} ms.",
                timeout.as_millis()
            ));
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => thread::sleep(POLL_INTERVAL),
            Err(err) => {
                terminate_process_group(&mut child);
                let _ = child.wait();
                return Err(format!("Failed while waiting for external command: {err}"));
            }
        }
    };

    // `child.try_wait()` has already reaped the leader PID, so never signal
    // `-pid` here (the OS may already have reused that PID).
    let collect = |rx: Option<mpsc::Receiver<Result<Vec<u8>, String>>>| -> Result<Vec<u8>, String> {
        let Some(rx) = rx else {
            return Ok(Vec::new());
        };
        loop {
            if options.cancelled.load(Ordering::Acquire) {
                return Err("External score generation was cancelled.".into());
            }
            if overflow.load(Ordering::Acquire) {
                return Err("External score generator exceeded the process output limit.".into());
            }
            if started.elapsed() >= timeout {
                return Err(format!(
                    "External score generation timed out after {} ms.",
                    timeout.as_millis()
                ));
            }
            match rx.recv_timeout(POLL_INTERVAL) {
                Ok(result) => return result,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(Vec::new()),
            }
        }
    };

    let stdout = collect(stdout_rx)?;
    let stderr = collect(stderr_rx)?;

    if options.cancelled.load(Ordering::Acquire) {
        return Err("External score generation was cancelled.".into());
    }
    if !status.success() {
        return Err(format_exit_error(status, &stdout, &stderr));
    }

    match output {
        Some((_, out_path, marker)) => read_outfile(&out_path, &marker),
        None => Ok(String::from_utf8_lossy(&stdout).into_owned()),
    }
}

pub(super) fn resolve(
    command_line: &str,
    code: &str,
    options: &Options,
) -> Result<HostReply, String> {
    let text = run_external_score_command(command_line, code, options)?;
    Ok(HostReply::Text { text })
}

/// Test one External or Machine(EXTERNAL) placement from the captured project snapshot.
pub fn test_external_score_object(
    doc: &ProjectDocument,
    target: &str,
    options: &Options,
) -> Result<String, String> {
    if !options.external {
        return Err(EXTERNAL_DISABLED.into());
    }
    options.check()?;
    let result = doc.test_external_score_object_with_host(target, &mut |request| {
        options.check()?;
        match request {
            HostRequest::Script {
                language,
                code,
                command,
                ..
            } if language == "external" => {
                resolve(command.as_deref().unwrap_or(""), &code, options)
            }
            other => Err(format!("Unexpected external test request: {other:?}")),
        }
    });
    options.check()?;
    result.map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_path_augmentation_orders_candidates_and_dedups() {
        let sys = ["/usr/local/bin", "~/custom", "# comment", "/opt/custom/bin"];
        let parsed = parse_path_entries(&sys.join("\n"), Some("/Users/test"));
        assert_eq!(
            parsed,
            vec!["/usr/local/bin", "/Users/test/custom", "/opt/custom/bin"]
        );

        let merged_arm = build_macos_path("/usr/bin:/bin", Some("/Users/test"), true, &parsed);
        let parts: Vec<&str> = merged_arm.split(':').collect();
        let hb = parts
            .iter()
            .position(|&p| p == "/opt/homebrew/bin")
            .unwrap();
        let ul = parts.iter().position(|&p| p == "/usr/local/bin").unwrap();
        let ub = parts.iter().position(|&p| p == "/usr/bin").unwrap();
        let home_bin = parts
            .iter()
            .position(|&p| p == "/Users/test/.local/bin")
            .unwrap();
        assert!(hb < ul);
        assert!(ul < home_bin);
        assert!(home_bin < ub);
        assert_eq!(
            parts.iter().filter(|&&p| p == "/usr/bin").count(),
            1,
            "deduped"
        );
        assert!(parts.contains(&"/usr/sbin"));
        assert!(parts.contains(&"/sbin"));

        let merged_intel = build_macos_path("/usr/bin:/bin", Some("/Users/test"), false, &parsed);
        let iparts: Vec<&str> = merged_intel.split(':').collect();
        let ihb = iparts
            .iter()
            .position(|&p| p == "/opt/homebrew/bin")
            .unwrap();
        let iul = iparts.iter().position(|&p| p == "/usr/local/bin").unwrap();
        assert!(iul < ihb);

        // Existing non-system entries stay first up to first system entry.
        let custom_first = build_macos_path("/my/bin:/usr/bin", None, true, &[]);
        assert!(custom_first.starts_with("/my/bin:/opt/homebrew/bin:"));
    }

    #[test]
    fn command_line_template_substitution() {
        assert_eq!(
            prepare_command_line("cat", "blue-ext-in-1.txt", None),
            "cat blue-ext-in-1.txt"
        );
        assert_eq!(
            prepare_command_line("awk '{print}' $infile", "blue-ext-in-1.txt", None),
            "awk '{print}' blue-ext-in-1.txt"
        );
        assert_eq!(
            prepare_command_line(
                "cp $infile $outfile && echo done $outfile",
                "in.txt",
                Some("out.sco"),
            ),
            "cp in.txt out.sco && echo done out.sco"
        );
    }

    #[test]
    fn effective_timeout_defaults_to_thirty_seconds_and_honors_shorter() {
        assert_eq!(effective_timeout(None), Duration::from_secs(30));
        assert_eq!(
            effective_timeout(Some(Duration::ZERO)),
            Duration::from_secs(30)
        );
        assert_eq!(
            effective_timeout(Some(Duration::from_secs(14))),
            Duration::from_secs(14)
        );
        assert_eq!(
            effective_timeout(Some(Duration::from_secs(15))),
            Duration::from_secs(15)
        );
        assert_eq!(
            effective_timeout(Some(Duration::from_secs(16))),
            Duration::from_secs(16)
        );
        assert_eq!(
            effective_timeout(Some(Duration::from_secs(45))),
            Duration::from_secs(30)
        );
    }
}
