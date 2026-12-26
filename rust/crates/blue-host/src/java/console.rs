//! A console keeps definitions in a dedicated helper. Project compilation and
//! other consoles never share this helper or execute its input.
use super::{JavaConfig, transport::Helper};
use crate::ConsoleBindings;
use serde::Serialize;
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
}

impl JavaConsole {
    /// The caller must capture the Java grant for its current trusted project.
    /// Starts a fresh interpreter without evaluating any user or project code.
    pub fn start(
        language: ConsoleLanguage,
        config: &JavaConfig,
        cancelled: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let dependencies = match language {
            ConsoleLanguage::Python => &[][..],
            ConsoleLanguage::Clojure => &config.clojure_dependencies[..],
        };
        let (helper, jython_ready) = Helper::start(config, dependencies, cancelled)?;
        if language == ConsoleLanguage::Python && !jython_ready {
            return Err(
                "Jython unavailable. Check the pythonLib/blue directory beside the helper JAR."
                    .into(),
            );
        }
        Ok(Self { helper, language })
    }

    /// An outer error is a transport failure. Drop the session before retrying.
    /// The bindings replace those of the previous evaluation.
    pub fn evaluate(
        &mut self,
        code: &str,
        bindings: Option<&ConsoleBindings>,
    ) -> Result<ConsoleEvaluation, String> {
        let method = self.language.evaluation_method();
        #[derive(Serialize)]
        struct Params<'a> {
            code: &'a str,
            bindings: Option<&'a ConsoleBindings>,
        }
        let reply = self
            .helper
            .call_with_output(method, Params { code, bindings })?;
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
    fn user_python_library_imports_are_session_local_and_packaged_modules_win() {
        let mut config = configured();
        let root = std::env::temp_dir().join(format!("blue-python 音 {}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let user = root.join("personal modules");
        std::fs::create_dir(&user).unwrap();
        std::fs::write(user.join("blue_personal_probe.py"), "number = 417").unwrap();
        std::fs::write(
            user.join("ScriptingUtils.py"),
            "raise ImportError('shadowed')",
        )
        .unwrap();
        config.project_dir = root.clone();
        config.user_python_lib = Some(user);
        let mut python =
            JavaConsole::start(ConsoleLanguage::Python, &config, Arc::default()).unwrap();
        let result = python.evaluate("import blue_personal_probe, ScriptingUtils\nScriptingUtils.alert(blue_personal_probe.number)", None).unwrap();
        result.result.unwrap();
        assert_eq!(result.stdout.trim(), "Alert: 417");
        config.user_python_lib = None;
        let mut other =
            JavaConsole::start(ConsoleLanguage::Python, &config, Arc::default()).unwrap();
        let error = other
            .evaluate("import blue_personal_probe", None)
            .unwrap()
            .result
            .unwrap_err();
        assert!(error.contains("blue_personal_probe"), "{error}");
        drop(other);
        drop(python);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "requires BLUE_JAVA_JAR and adjacent pythonLib"]
    fn console_preserves_definitions_and_output_but_isolates_restart_and_other_languages() {
        let config = configured();
        let mut python =
            JavaConsole::start(ConsoleLanguage::Python, &config, Arc::default()).unwrap();
        let mut clojure =
            JavaConsole::start(ConsoleLanguage::Clojure, &config, Arc::default()).unwrap();
        assert!(python.evaluate("x = 7", None).unwrap().result.is_ok());
        let error = python
            .evaluate(
                "import sys\nprint(x)\nsys.stderr.write('details')\nraise ValueError('bad')",
                None,
            )
            .unwrap();
        assert_eq!(error.stdout.trim(), "7");
        assert_eq!(error.stderr, "details");
        assert!(error.result.unwrap_err().contains("bad"));
        assert_eq!(
            python.evaluate("print(x)", None).unwrap().stdout.trim(),
            "7"
        );
        assert!(clojure.evaluate("x", None).unwrap().result.is_err());
        assert!(clojure.evaluate("(def x 9)", None).unwrap().result.is_ok());
        let reply = clojure
            .evaluate(
                "(println x) (binding [*out* *err*] (print \"detail\")) (+ x 1)",
                None,
            )
            .unwrap();
        assert_eq!(reply.stdout.trim(), "9");
        assert_eq!(reply.stderr, "detail");
        assert_eq!(reply.result.unwrap(), "10");

        let mut other =
            JavaConsole::start(ConsoleLanguage::Python, &config, Arc::default()).unwrap();
        assert!(other.evaluate("print(x)", None).unwrap().result.is_err());
        drop(python);
        let mut restarted =
            JavaConsole::start(ConsoleLanguage::Python, &config, Arc::default()).unwrap();
        assert!(
            restarted
                .evaluate("print(x)", None)
                .unwrap()
                .result
                .is_err()
        );
        assert_eq!(clojure.evaluate("x", None).unwrap().result.unwrap(), "9");
    }

    #[test]
    #[ignore = "requires BLUE_JAVA_JAR and adjacent pythonLib"]
    fn project_bindings_reach_python_and_clojure_as_data_for_each_evaluation() {
        let config = configured();
        let hostile = "\"}); (System/exit 1) __import__('os')._exit(1) #{x} \\ \u{1F3B5}";
        let xml = include_str!("../../../../fixtures/sine.blue").replace(
            "</blueData>",
            &format!(
                "<scratchPadData><scratchText>{}</scratchText></scratchPadData></blueData>",
                hostile.replace('&', "&amp;").replace('<', "&lt;")
            ),
        );
        let mut document = blue_data::project::ProjectDocument::default();
        assert!(document.load_xml(&xml, "java", "test").ok);
        let file = config.project_dir.join("bound.blue");
        let bindings = ConsoleBindings::new(&document, Some(&file), file.parent()).unwrap();
        let directory = format!(
            "{}{}",
            file.parent().unwrap().display(),
            std::path::MAIN_SEPARATOR
        );
        for (language, text, change, rest) in [
            (
                ConsoleLanguage::Python,
                "print(blueData['scratchPad']['text'])",
                "blueData['scratchPad']['text'] = 'changed'\nblueProjectDir = 'changed'",
                "print(blueProject['loaded'] and blueData['filePath'].endswith('bound.blue'))",
            ),
            (
                ConsoleLanguage::Clojure,
                "(print (get-in blueData [\"scratchPad\" \"text\"]))",
                "(.put (get blueData \"scratchPad\") \"text\" \"changed\") (def blueProjectDir 1)",
                "(print (and (get blueProject \"loaded\") (.endsWith (get blueData \"filePath\") \"bound.blue\")))",
            ),
        ] {
            let mut console = JavaConsole::start(language, &config, Arc::default()).unwrap();
            let mut read = |code: &str| {
                let reply = console.evaluate(code, Some(&bindings)).unwrap();
                reply.result.unwrap();
                reply.stdout.trim_end().to_owned()
            };
            assert_eq!(read(text), hostile);
            read(change);
            assert_eq!(read(text), hostile);
            assert!(read(rest).eq_ignore_ascii_case("true"));
            let show = match language {
                ConsoleLanguage::Python => "print(blueProjectDir)",
                ConsoleLanguage::Clojure => "(print blueProjectDir)",
            };
            assert_eq!(read(show), directory);
        }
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
        let result = session.evaluate("import time\ntime.sleep(30)", None);
        assert!(result.unwrap_err().contains("cancelled"));
        drop(session);
        cancel.join().unwrap();
    }
}
