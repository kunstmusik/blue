//! Trusted projects only. The separately installed Blue helper runs with the
//! user's permissions. Neither the project nor a saved setting can opt in.
mod transport;

use super::{HostReply, HostRequest, Options, ProjectDocument};
use serde_json::{Value, json};
use std::{path::PathBuf, time::Duration};
use transport::Helper;

#[derive(Debug, Clone)]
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

// Lazy by design. An ordinary project never needs a Java installation.
#[derive(Default)]
pub(super) struct Session {
    helper: Option<Helper>,
    jython_ready: bool,
}

impl Session {
    pub(super) fn resolve(
        &mut self,
        doc: &ProjectDocument,
        request: HostRequest,
        options: &Options,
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
        let config = options
            .java
            .as_ref()
            .ok_or("Java execution disabled. For a trusted project supply --java-jar PATH.")?;
        if !python && doc.project().is_some_and(|p| p.has_clojure_dependencies()) {
            return Err("Project Clojure dependencies require a resolver. Automatic downloads are disabled.".into());
        }
        let helper = match &mut self.helper {
            Some(helper) => helper,
            None => {
                let (helper, ready) = Helper::start(config, options.cancelled.clone())?;
                self.jython_ready = ready;
                self.helper.insert(helper)
            }
        };
        if python && !self.jython_ready {
            return Err(
                "Jython unavailable. Check the pythonLib/blue directory beside the helper JAR."
                    .into(),
            );
        }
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
                let (method, params, key) =
                    script_request(&language, &phase, code, duration, command)?;
                let result = helper.call(method, params)?;
                let text = result[key]
                    .as_str()
                    .ok_or_else(|| format!("Missing Java {method} {key}"))?;
                Ok(HostReply::Text {
                    text: text.to_owned(),
                })
            }
            HostRequest::Audio { .. } => unreachable!(),
        }
    }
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
