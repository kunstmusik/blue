//! A console keeps definitions in a dedicated helper. Project compilation and
//! other consoles never share this helper or execute its input.
use super::{JavaConfig, transport::Helper};
use serde_json::json;
use std::sync::{Arc, atomic::AtomicBool};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleLanguage {
    Python,
    Clojure,
}

impl ConsoleLanguage {
    fn evaluation_method(self) -> &'static str {
        match self {
            Self::Python => "jython.evalScript",
            Self::Clojure => "clojure.eval",
        }
    }
}

#[derive(Debug)]
pub struct ConsoleEvaluation {
    /// A language error can include output and leaves the interpreter usable.
    pub result: Result<String, String>,
    pub stdout: String,
    pub stderr: String,
}

/// Explicitly granted Java execution. Run and drop on a worker.
pub struct JavaConsole {
    helper: Helper,
    language: ConsoleLanguage,
    directory: String,
}

impl JavaConsole {
    /// The caller must capture the Java grant for its current trusted project.
    /// Starts a fresh interpreter without evaluating any user or project code.
    pub fn start(
        language: ConsoleLanguage,
        config: &JavaConfig,
        cancelled: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let directory = config
            .project_dir
            .to_str()
            .ok_or("Java requires Unicode paths")?
            .to_owned();
        let (helper, jython_ready) = Helper::start(config, cancelled)?;
        if language == ConsoleLanguage::Python && !jython_ready {
            return Err(
                "Jython unavailable. Check the pythonLib/blue directory beside the helper JAR."
                    .into(),
            );
        }
        Ok(Self {
            helper,
            language,
            directory,
        })
    }

    /// An outer error is a transport failure. Drop the session before retrying.
    pub fn evaluate(&mut self, code: &str) -> Result<ConsoleEvaluation, String> {
        let method = self.language.evaluation_method();
        let reply = self.helper.call_with_output(
            method,
            json!({ "code": code, "bindings": { "blueProjectDir": self.directory } }),
        )?;
        let result = match reply.result {
            Ok(value) => Ok(value["value"]
                .as_str()
                .ok_or_else(|| format!("Missing Java {method} value"))?
                .to_owned()),
            Err(error) => Err(error),
        };
        Ok(ConsoleEvaluation {
            result,
            stdout: reply.stdout,
            stderr: reply.stderr,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::atomic::Ordering, thread, time::Duration};

    #[test]
    fn cancellation_does_not_require_resolving_the_jar() {
        let config = JavaConfig::new("missing.jar", std::env::temp_dir());
        let cancelled = Arc::new(AtomicBool::new(true));
        assert_eq!(
            JavaConsole::start(ConsoleLanguage::Python, &config, cancelled)
                .err()
                .as_deref(),
            Some("Java request cancelled")
        );
    }

    fn configured() -> JavaConfig {
        JavaConfig::new(
            std::env::var_os("BLUE_JAVA_JAR")
                .expect("Set BLUE_JAVA_JAR to the standalone helper JAR"),
            std::env::temp_dir(),
        )
    }

    #[test]
    #[ignore = "requires BLUE_JAVA_JAR and adjacent pythonLib"]
    fn console_preserves_definitions_and_output_but_isolates_restart_and_other_languages() {
        let config = configured();
        let mut python =
            JavaConsole::start(ConsoleLanguage::Python, &config, Arc::default()).unwrap();
        let mut clojure =
            JavaConsole::start(ConsoleLanguage::Clojure, &config, Arc::default()).unwrap();
        assert!(python.evaluate("x = 7").unwrap().result.is_ok());
        let error = python
            .evaluate("import sys\nprint(x)\nsys.stderr.write('details')\nraise ValueError('bad')")
            .unwrap();
        assert_eq!(error.stdout.trim(), "7");
        assert_eq!(error.stderr, "details");
        assert!(error.result.unwrap_err().contains("bad"));
        assert_eq!(python.evaluate("print(x)").unwrap().stdout.trim(), "7");
        assert_eq!(
            python
                .evaluate("print(blueProjectDir)")
                .unwrap()
                .stdout
                .trim(),
            config.project_dir.to_str().unwrap()
        );
        assert!(clojure.evaluate("x").unwrap().result.is_err());
        assert!(clojure.evaluate("(def x 9)").unwrap().result.is_ok());
        let reply = clojure
            .evaluate("(println x) (binding [*out* *err*] (print \"detail\")) (+ x 1)")
            .unwrap();
        assert_eq!(reply.stdout.trim(), "9");
        assert_eq!(reply.stderr, "detail");
        assert_eq!(reply.result.unwrap(), "10");

        let mut other =
            JavaConsole::start(ConsoleLanguage::Python, &config, Arc::default()).unwrap();
        assert!(other.evaluate("print(x)").unwrap().result.is_err());
        drop(python);
        let mut restarted =
            JavaConsole::start(ConsoleLanguage::Python, &config, Arc::default()).unwrap();
        assert!(restarted.evaluate("print(x)").unwrap().result.is_err());
        assert_eq!(clojure.evaluate("x").unwrap().result.unwrap(), "9");
    }

    #[test]
    #[ignore = "requires BLUE_JAVA_JAR and adjacent pythonLib"]
    fn cancels_an_in_flight_console_request() {
        let token = Arc::new(AtomicBool::new(false));
        let mut session =
            JavaConsole::start(ConsoleLanguage::Python, &configured(), token.clone()).unwrap();
        let cancel = thread::spawn(move || {
            thread::sleep(Duration::from_millis(250));
            token.store(true, Ordering::Release);
        });
        let result = session.evaluate("import time\ntime.sleep(30)");
        assert!(result.unwrap_err().contains("cancelled"));
        drop(session);
        cancel.join().unwrap();
    }
}
