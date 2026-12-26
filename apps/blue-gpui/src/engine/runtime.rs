//! Captured application runtime paths and a cancellable, read-only engine check.
use super::{bundled_executable, output};
use blue_host::engine::audio_io::{
    MAX_REPORT_BYTES, RealtimeOutput, RuntimeQuery, RuntimeReport, diagnostic,
    opcodes::{self, Opcode},
};
use serde::{Deserialize, Serialize};
use std::{
    env,
    io::{self, Read},
    path::{Path, PathBuf},
    process::{Command, ExitStatus},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const QUERY_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct RuntimePreferences {
    pub(crate) engine: String,
    pub(crate) library: String,
    pub(crate) output: RealtimeOutput,
}

impl RuntimePreferences {
    pub(crate) fn validate(&self) -> Result<(), String> {
        for (name, value) in [
            ("Blue Engine", &self.engine),
            ("Csound library", &self.library),
        ] {
            if !value.is_empty()
                && (!Path::new(value).is_absolute() || value.chars().any(char::is_control))
            {
                return Err(format!("{name} override must be an absolute path."));
            }
        }
        self.output.options().map_err(|error| error.to_string())?;
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Runtime {
    pub(crate) startup: Option<Arc<blue_host::engine::StartupRecovery>>,
    engine: Option<PathBuf>,
    library: Option<PathBuf>,
    pub(super) output: RealtimeOutput,
}

impl Default for Runtime {
    fn default() -> Self {
        Self::capture(RuntimePreferences::default())
    }
}

impl Runtime {
    pub(crate) fn capture(preferences: RuntimePreferences) -> Self {
        fn path(override_text: String, environment: &str) -> Option<PathBuf> {
            if override_text.is_empty() {
                env::var_os(environment)
                    .filter(|text| !text.is_empty())
                    .map(PathBuf::from)
            } else {
                Some(PathBuf::from(override_text))
            }
        }
        Self {
            startup: None,
            engine: path(preferences.engine, "BLUE_ENGINE_PATH"),
            library: path(preferences.library, "LIBCSOUND_PATH"),
            output: preferences.output,
        }
    }

    pub(crate) fn resolve(&self) -> Result<(PathBuf, Option<PathBuf>), String> {
        let engine = match &self.engine {
            Some(path) => resolve_file(path, "Blue Engine executable")?,
            None => bundled_executable().map_err(|error| error.to_string())?,
        };
        let library = self
            .library
            .as_deref()
            .map(|path| resolve_file(path, "Csound library"))
            .transpose()?;
        Ok((engine, library))
    }

    pub(super) fn qualify_output(
        &self,
        engine: &Path,
        library: Option<&Path>,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<(), String> {
        self.output.options().map_err(|error| error.to_string())?;
        if self.output.module.is_none() {
            return Ok(());
        }
        let report = query(
            RuntimeQuery::AudioDevices,
            engine,
            library,
            self.output.module.as_deref(),
            cancelled,
        )?;
        self.output.check_availability(&report)
    }
}

fn resolve_file(path: &Path, kind: &str) -> Result<PathBuf, String> {
    let describe = |error: io::Error| format!("{kind} {} — {error}", path.display());
    let resolved = path.canonicalize().map_err(describe)?;
    if !resolved.is_file() {
        return Err(format!("{kind} {} is not a file.", path.display()));
    }
    Ok(resolved)
}

#[derive(Debug)]
pub(crate) struct RuntimeInspection {
    pub(crate) engine: PathBuf,
    pub(crate) library: Option<PathBuf>,
    pub(crate) report: RuntimeReport,
}

pub(crate) fn inspect(
    preferences: RuntimePreferences,
    kind: RuntimeQuery,
    cancelled: Arc<AtomicBool>,
) -> Result<RuntimeInspection, String> {
    preferences.validate()?;
    let runtime = Runtime::capture(preferences);
    let (engine, library) = runtime.resolve()?;
    let report = query(
        kind,
        &engine,
        library.as_deref(),
        runtime.output.module.as_deref(),
        &cancelled,
    )
    .map_err(|error| format!("Blue Engine {} — {error}", engine.display()))?;
    Ok(RuntimeInspection {
        engine,
        library,
        report,
    })
}

/// The opcodes of the Csound that the saved engine and library paths select.
pub(crate) fn list_opcodes(
    preferences: RuntimePreferences,
    cancelled: &Arc<AtomicBool>,
) -> Result<Vec<Opcode>, String> {
    preferences.validate()?;
    let (engine, library) = Runtime::capture(preferences).resolve()?;
    opcodes::list(&engine, library.as_deref(), |mut command, limit| {
        let (_, stdout, stderr) = collect(&mut command, cancelled, QUERY_TIMEOUT, limit)?;
        if stdout.is_empty() && !stderr.is_empty() {
            return Err(diagnostic(&String::from_utf8_lossy(&stderr)));
        }
        Ok(stdout)
    })
}

fn query(
    kind: RuntimeQuery,
    engine: &Path,
    library: Option<&Path>,
    module: Option<&str>,
    cancelled: &Arc<AtomicBool>,
) -> Result<RuntimeReport, String> {
    let mut command = kind
        .command(engine, library, module)
        .map_err(|error| error.to_string())?;
    let (status, stdout, stderr) =
        collect(&mut command, cancelled, QUERY_TIMEOUT, MAX_REPORT_BYTES)?;
    if stdout.is_empty() && !stderr.is_empty() {
        return Err(diagnostic(&String::from_utf8_lossy(&stderr)));
    }
    decode_query(kind, status, &stdout)
}

fn decode_query(
    kind: RuntimeQuery,
    status: ExitStatus,
    stdout: &[u8],
) -> Result<RuntimeReport, String> {
    let mut report = kind.decode(stdout).map_err(|error| error.to_string())?;
    // list-io keeps runtime readiness separate from module discovery success.
    if kind == RuntimeQuery::AudioDevices && status.code() == Some(65) {
        report.ready = false;
        return Ok(report);
    }
    if !status.success() && report.ready {
        return Err(format!(
            "Engine returned a ready report but exited with {status}."
        ));
    }
    Ok(report)
}

fn read_stream(mut stream: impl Read, limit: usize, exceeded: &AtomicBool) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    match (&mut stream).take(limit as u64 + 1).read_to_end(&mut bytes) {
        Ok(_) => {}
        Err(error)
            if error.kind() == io::ErrorKind::BrokenPipe
                || cfg!(windows) && error.raw_os_error() == Some(109) => {}
        Err(error) => return Err(error),
    }
    if bytes.len() > limit {
        exceeded.store(true, Ordering::Release);
        return Err(io::Error::other("Csound report exceeded its output limit."));
    }
    Ok(bytes)
}

fn collect(
    command: &mut Command,
    cancelled: &Arc<AtomicBool>,
    timeout: Duration,
    limit: usize,
) -> Result<(ExitStatus, Vec<u8>, Vec<u8>), String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("Engine check cancelled.".into());
    }
    let deadline = Instant::now() + timeout;
    let (mut child, stdout, stderr) =
        output::spawn(command).map_err(|error| format!("Launch engine check: {error}"))?;
    let readers = Arc::new(AtomicBool::new(false));
    let exceeded = Arc::new(AtomicBool::new(false));
    thread::scope(|scope| {
        let stdout = output::Output::new(stdout, &readers);
        let stderr = output::Output::new(stderr, &readers);
        let out_exceeded = exceeded.clone();
        let err_exceeded = exceeded.clone();
        let stdout = scope.spawn(move || read_stream(stdout, limit, &out_exceeded));
        let stderr = scope.spawn(move || read_stream(stderr, output::LOG_LIMIT, &err_exceeded));
        let result = loop {
            if cancelled.load(Ordering::Acquire) {
                break Err("Engine check cancelled.".into());
            }
            if exceeded.load(Ordering::Acquire) {
                break Err("Csound report exceeded its output limit.".into());
            }
            if Instant::now() >= deadline {
                break Err("Engine check timed out.".into());
            }
            match child.try_wait() {
                Ok(Some(status)) if stdout.is_finished() && stderr.is_finished() => {
                    break Ok(status);
                }
                Ok(_) => thread::sleep(Duration::from_millis(10)),
                Err(error) => break Err(error.to_string()),
            }
        };
        if result.is_err() {
            readers.store(true, Ordering::Release);
            let _ = child.kill();
            child
                .wait()
                .map_err(|error| format!("Could not confirm engine check exit: {error}"))?;
        }
        let status = result?;
        let joined = |value: thread::Result<io::Result<Vec<u8>>>| {
            value
                .map_err(|_| "Engine report worker stopped.".to_owned())?
                .map_err(|error| error.to_string())
        };
        Ok((status, joined(stdout.join())?, joined(stderr.join())?))
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn failed_device_query_keeps_module_list_and_reports_the_last_error() {
        use std::os::unix::process::ExitStatusExt;
        let data = serde_json::json!({
            "schemaVersion":1,"engine":{"schemaVersion":1,"engineVersion":"0.1.0","protocolVersion":2,"features":["csound-io-v1"]},
            "csound":{"major":7,"message":"Ready"},"ready":true,
            "audioModules":[{"name":"auhal","kind":"audio"}],
            "diagnostics":["Loaded library","Requested module missing"]
        });
        let report = decode_query(
            RuntimeQuery::AudioDevices,
            ExitStatus::from_raw(65 << 8),
            data.to_string().as_bytes(),
        )
        .unwrap();
        assert!(!report.ready);
        assert_eq!(report.message(), "Requested module missing");
        assert_eq!(report.audio_modules[0].name, "auhal");
    }

    #[test]
    #[ignore = "requires a compatible Blue Engine and Csound library, no audio stream"]
    fn installed_engine_check_and_driver_inventory_decode() {
        for query in [RuntimeQuery::Check, RuntimeQuery::AudioDevices] {
            let inspection = inspect(RuntimePreferences::default(), query, Arc::default()).unwrap();
            assert!(inspection.report.ready, "{}", inspection.report.message());
            assert_eq!(inspection.report.csound.major, Some(7));
        }
    }

    #[test]
    fn a_listing_may_exceed_the_ordinary_report_limit() {
        use std::os::unix::fs::PermissionsExt;
        let directory = tempfile::tempdir().unwrap();
        let report = serde_json::json!({
            "schemaVersion":1,"engine":{"schemaVersion":1,"engineVersion":"0.1.0","protocolVersion":2,
            "features":["csound-probe-v1","csound-opcodes-v1"]},
            "csound":{"major":7,"message":"Ready"},"ready":true
        });
        let mut listing = report.clone();
        let opcode =
            serde_json::json!({"name":"oscili","outputs":"a","inputs":"kk","deprecated":false});
        listing["opcodes"] = vec![opcode; 5000].into();
        let listing = listing.to_string();
        assert!(listing.len() > MAX_REPORT_BYTES);
        std::fs::write(directory.path().join("report"), report.to_string()).unwrap();
        std::fs::write(directory.path().join("listing"), listing).unwrap();
        let engine = directory.path().join("engine");
        std::fs::write(
            &engine,
            "#!/bin/sh\ncd \"${0%/*}\"\ncase \"$*\" in *--opcodes*) exec /bin/cat listing;; esac\nexec /bin/cat report\n",
        )
        .unwrap();
        std::fs::set_permissions(&engine, std::fs::Permissions::from_mode(0o755)).unwrap();
        let preferences = RuntimePreferences {
            engine: engine.display().to_string(),
            ..Default::default()
        };
        let listed = list_opcodes(preferences, &Arc::default()).unwrap();
        assert_eq!(listed.len(), 5000);
    }

    #[test]
    fn configured_paths_report_missing_engine_and_library_without_launching() {
        let directory = tempfile::tempdir().unwrap();
        let engine = directory.path().join("missing engine");
        let library = directory.path().join("missing Csound library");
        let preferences = RuntimePreferences {
            engine: engine.display().to_string(),
            library: library.display().to_string(),
            ..Default::default()
        };
        let check = || inspect(preferences.clone(), RuntimeQuery::Check, Arc::default());
        assert!(check().unwrap_err().contains("missing engine"));
        // A nonexecutable empty file cannot be launched. The library error
        // still reports the configured path before the engine is invoked.
        std::fs::write(engine, []).unwrap();
        assert!(check().unwrap_err().contains("missing Csound library"));
    }

    #[test]
    fn bounded_engine_report_uses_no_audio_and_handles_cancel_timeout_and_flood() {
        let token = Arc::new(AtomicBool::new(false));
        let fake = |source, timeout| {
            let mut cmd = Command::new("/bin/sh");
            cmd.args(["-c", source]);
            collect(&mut cmd, &token, timeout, MAX_REPORT_BYTES)
        };
        let (status, stdout, stderr) =
            fake("printf report; printf diagnostic >&2", QUERY_TIMEOUT).unwrap();
        assert!(status.success());
        assert_eq!(stdout, b"report");
        assert_eq!(stderr, b"diagnostic");
        let timeout_err = fake("exec /bin/sleep 10", Duration::from_millis(300)).unwrap_err();
        assert!(timeout_err.contains("timed out"), "{timeout_err}");
        let limit_err = fake("exec /usr/bin/head -c 262145 /dev/zero", QUERY_TIMEOUT).unwrap_err();
        assert!(limit_err.contains("limit"), "{limit_err}");
        token.store(true, Ordering::Release);
        let cancel_err = fake("exit 9", QUERY_TIMEOUT).unwrap_err();
        assert!(cancel_err.contains("cancelled"), "{cancel_err}");
    }
}
