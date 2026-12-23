//! Trusted projects only. The separately installed Blue helper runs with the
//! user's permissions. Neither the project nor a saved setting can opt in.
mod console;
mod transport;

pub use console::{ConsoleEvaluation, ConsoleLanguage, JavaConsole};
pub use transport::find_java;

use super::{HostReply, HostRequest, ProjectDocument};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use transport::Helper;

/// The command line's refusal. An application replaces it with its own words.
pub const JAVA_DISABLED: &str =
    "Java execution disabled. For a trusted project supply --java-jar PATH.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JavaConfig {
    /// The rebuilt Blue Java JAR. Its companion pythonLib is used for Jython.
    pub jar: PathBuf,
    pub project_dir: PathBuf,
    /// Maximum time for an individual round trip, including initialization.
    pub timeout: Duration,
}

impl JavaConfig {
    pub fn new(jar: impl Into<PathBuf>, project_dir: impl Into<PathBuf>) -> Self {
        Self {
            jar: jar.into(),
            project_dir: project_dir.into(),
            timeout: Duration::from_secs(30),
        }
    }
}

/// Evaluate just this Python instrument in a fresh, explicitly granted helper.
/// The caller must authorize the project before capturing its source and config.
/// This does not compile a project, load its initializers, or start an engine.
pub fn test_python_instrument(
    code: String,
    config: &JavaConfig,
    cancelled: Arc<AtomicBool>,
) -> Result<String, String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("Python instrument test cancelled".into());
    }
    let mut session = Session::default();
    let helper = session.helper(config, &cancelled, true)?;
    run_script(helper, "python", "instrument", code, 0., None)
}

/// Test one Python or Clojure placement from the captured project snapshot.
/// The caller must supply an explicit grant. The helper belongs to this Test,
/// including its selected On Load and score phases, and is reaped before return.
pub fn test_score_object(
    doc: &ProjectDocument,
    target: &str,
    config: &JavaConfig,
    cancelled: Arc<AtomicBool>,
) -> Result<String, String> {
    if cancelled.load(Ordering::Acquire) {
        return Err("SoundObject test cancelled".into());
    }
    let mut session = Session::default();
    let result = doc.test_score_object_with_host(target, &mut |request| {
        session.resolve(doc, request, Some(config), &cancelled)
    });
    drop(session);
    if cancelled.load(Ordering::Acquire) {
        return Err("SoundObject test cancelled".into());
    }
    result.map_err(|error| error.to_string())
}

// Lazy by design. An ordinary project never needs a Java installation.
#[derive(Default)]
pub(super) struct Session {
    helper: Option<Helper>,
    jython_ready: bool,
}

impl Session {
    /// A request that never completed leaves the helper's stream unusable.
    pub(super) fn broken(&self) -> bool {
        self.helper.as_ref().is_some_and(Helper::in_flight)
    }

    pub(super) fn resolve(
        &mut self,
        doc: &ProjectDocument,
        request: HostRequest,
        config: Option<&JavaConfig>,
        cancelled: &Arc<AtomicBool>,
    ) -> Result<HostReply, String> {
        let python = match &request {
            HostRequest::PythonProcessor { .. } => true,
            HostRequest::Script { language, .. } => match language.as_str() {
                "python" => true,
                "clojure" => false,
                _ => return Err(format!("No native runtime for {language}")),
            },
            HostRequest::Audio { .. } => return Err("Expected a Java request".into()),
        };
        let config = config.ok_or(JAVA_DISABLED)?;
        if !python && doc.project().is_some_and(|p| p.has_clojure_dependencies()) {
            return Err("Project Clojure dependencies require a resolver. Automatic downloads are disabled.".into());
        }
        let helper = self.helper(config, cancelled, python)?;
        match request {
            HostRequest::PythonProcessor { code, notes } => {
                let mut result = helper.call(
                    "jython.processNoteList",
                    json!({ "code":code, "notes":notes }),
                )?;
                let notes = serde_json::from_value(result["notes"].take())
                    .map_err(|e| format!("Invalid Java processor notes: {e}"))?;
                Ok(HostReply::Notes { notes })
            }
            HostRequest::Script {
                language,
                phase,
                code,
                duration,
                command,
            } => {
                let text = run_script(helper, &language, &phase, code, duration, command)?;
                Ok(HostReply::Text { text })
            }
            HostRequest::Audio { .. } => unreachable!(),
        }
    }

    fn helper(
        &mut self,
        config: &JavaConfig,
        cancelled: &Arc<AtomicBool>,
        python: bool,
    ) -> Result<&mut Helper, String> {
        let helper = match &mut self.helper {
            Some(helper) => {
                helper.follow(cancelled.clone());
                helper
            }
            slot @ None => {
                let (helper, ready) = Helper::start(config, cancelled.clone())?;
                self.jython_ready = ready;
                slot.insert(helper)
            }
        };
        if python && !self.jython_ready {
            return Err(
                "Jython unavailable. Check the pythonLib/blue directory beside the helper JAR."
                    .into(),
            );
        }
        Ok(helper)
    }
}

fn run_script(
    helper: &mut Helper,
    language: &str,
    phase: &str,
    code: String,
    duration: f64,
    command: Option<String>,
) -> Result<String, String> {
    let (method, params, key) = script_request(language, phase, code, duration, command)?;
    helper.call(method, params)?[key]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| format!("Missing Java {method} {key}"))
}

fn script_request(
    language: &str,
    phase: &str,
    code: String,
    duration: f64,
    command: Option<String>,
) -> Result<(&'static str, Value, &'static str), String> {
    // A present command, even the empty string, denotes Machine/ObjectBuilder.
    // The helper supplies the session's project directory to score operations.
    Ok(match (language, phase, command) {
        ("python", "instrument", None) => (
            "jython.evalInstrument",
            json!({ "code":code }),
            "instrumentText",
        ),
        ("python", "score" | "onLoad", None) => (
            "jython.evalScoreObject",
            json!({ "code":code, "blueDuration":duration }),
            "scoreText",
        ),
        ("python", "score", Some(command)) => (
            "jython.evalObjectBuilder",
            json!({ "code":code, "blueDuration":duration, "commandline":command }),
            "scoreText",
        ),
        ("clojure", "onLoad", None) => ("clojure.eval", json!({ "code":code }), "value"),
        ("clojure", "score", command) => (
            "clojure.evalScoreObject",
            json!({ "code":code, "blueDuration":duration, "commandline":command }),
            "scoreText",
        ),
        _ => return Err(format!("Unsupported Java request: {language} {phase}")),
    })
}
