//! Trusted projects only. The separately installed Blue helper runs with the
//! user's permissions. Neither the project nor a saved setting can opt in.
mod console;
mod transport;

pub use console::{ConsoleEvaluation, ConsoleLanguage, JavaConsole};
pub use transport::find_java;

use super::{HostReply, HostRequest, ProjectDocument};
use blue_data::project::ClojureDependency;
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

/// Refusal when a project lists Clojure libraries that were not explicitly allowed.
pub const CLOJURE_DEPENDENCIES_DISABLED: &str =
    "Clojure libraries for this project are not allowed. Allow them in Blue first.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JavaConfig {
    /// The rebuilt Blue Java JAR. Its companion pythonLib is used for Jython.
    pub jar: PathBuf,
    pub project_dir: PathBuf,
    /// Optional absolute directory of trusted modules, searched after pythonLib/blue.
    pub user_python_lib: Option<PathBuf>,
    /// Maximum time for an individual round trip, including initialization.
    pub timeout: Duration,
    /// Explicitly allowed Clojure dependencies for this session. Empty by default.
    pub clojure_dependencies: Vec<ClojureDependency>,
}

impl JavaConfig {
    pub fn new(jar: impl Into<PathBuf>, project_dir: impl Into<PathBuf>) -> Self {
        Self {
            jar: jar.into(),
            project_dir: project_dir.into(),
            user_python_lib: None,
            timeout: Duration::from_secs(30),
            clojure_dependencies: Vec::new(),
        }
    }

    pub fn with_clojure_dependencies(mut self, dependencies: Vec<ClojureDependency>) -> Self {
        self.clojure_dependencies = dependencies;
        self
    }
}

/// Validate and trim Clojure dependency entries using the exact rules of
/// `ClojureLibraryLoader.java` before launching Java.
pub(super) fn validate_clojure_dependencies(
    deps: &[ClojureDependency],
) -> Result<Vec<ClojureDependency>, String> {
    let mut validated = Vec::with_capacity(deps.len());
    for dep in deps {
        let coordinates = dep.coordinates.trim();
        let version = dep.version.trim();
        if !ClojureDependency::is_valid_coordinates(coordinates) {
            return Err(format!(
                "Invalid Clojure library coordinates {:?} (version {:?}). Use group/artifact with ASCII letters, digits, dots, underscores, or hyphens.",
                dep.coordinates, dep.version
            ));
        }
        if !ClojureDependency::is_valid_version(version) {
            return Err(format!(
                "Invalid Clojure library version {:?} for {:?}. Use ASCII letters, digits, dots, underscores, or hyphens.",
                dep.version, dep.coordinates
            ));
        }
        validated.push(ClojureDependency {
            coordinates: coordinates.to_owned(),
            version: version.to_owned(),
        });
    }
    Ok(validated)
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
    let helper = session.helper(config, &[], &cancelled, true)?;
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

struct LoadedHelper {
    helper: Helper,
    deps: Vec<ClojureDependency>,
    jython_ready: bool,
}

// Lazy by design. An ordinary project never needs a Java installation.
#[derive(Default)]
pub(super) struct Session {
    helper: Option<LoadedHelper>,
    // Only started if Python ran first without dependencies and a Clojure
    // script with allowed dependencies runs later in the same session.
    clojure_helper: Option<LoadedHelper>,
}

impl Session {
    /// A request that never completed leaves the helper's stream unusable.
    pub(super) fn broken(&self) -> bool {
        self.helper
            .as_ref()
            .is_some_and(|loaded| loaded.helper.in_flight())
            || self
                .clojure_helper
                .as_ref()
                .is_some_and(|loaded| loaded.helper.in_flight())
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
        let helper = if python {
            self.helper(config, &[], cancelled, true)?
        } else {
            let project_deps = doc.clojure_dependencies();
            if !project_deps.is_empty() {
                if config.clojure_dependencies != project_deps {
                    return Err(CLOJURE_DEPENDENCIES_DISABLED.into());
                }
                validate_clojure_dependencies(project_deps)?;
            }
            self.helper(config, project_deps, cancelled, false)?
        };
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
        clojure_dependencies: &[ClojureDependency],
        cancelled: &Arc<AtomicBool>,
        python: bool,
    ) -> Result<&mut Helper, String> {
        let loaded = if !python && !clojure_dependencies.is_empty() {
            let main_matches = self
                .helper
                .as_ref()
                .is_some_and(|loaded| loaded.deps == clojure_dependencies);
            let main_is_clean = self
                .helper
                .as_ref()
                .is_some_and(|loaded| loaded.deps.is_empty());
            if main_matches {
                let loaded = self.helper.as_mut().unwrap();
                loaded.helper.follow(cancelled.clone());
                loaded
            } else if main_is_clean {
                if self
                    .clojure_helper
                    .as_ref()
                    .is_some_and(|loaded| loaded.deps != clojure_dependencies)
                {
                    self.clojure_helper = None;
                }
                match &mut self.clojure_helper {
                    Some(loaded) => {
                        loaded.helper.follow(cancelled.clone());
                        loaded
                    }
                    slot @ None => {
                        let (helper, jython_ready) =
                            Helper::start(config, clojure_dependencies, cancelled.clone())?;
                        slot.insert(LoadedHelper {
                            helper,
                            deps: clojure_dependencies.to_vec(),
                            jython_ready,
                        })
                    }
                }
            } else {
                // Either no helper exists yet, or the existing one loaded a
                // different dependency list. Retire any stale helpers first.
                self.helper = None;
                self.clojure_helper = None;
                let (helper, jython_ready) =
                    Helper::start(config, clojure_dependencies, cancelled.clone())?;
                self.helper.insert(LoadedHelper {
                    helper,
                    deps: clojure_dependencies.to_vec(),
                    jython_ready,
                })
            }
        } else {
            // Retire a helper loaded with Clojure deps when deps were removed
            // or no longer match the allowed config.
            let stale = self.helper.as_ref().is_some_and(|loaded| {
                !loaded.deps.is_empty()
                    && (config.clojure_dependencies != loaded.deps
                        || (!python && clojure_dependencies.is_empty()))
            });
            if stale {
                self.helper = None;
                self.clojure_helper = None;
            } else if self.clojure_helper.as_ref().is_some_and(|loaded| {
                config.clojure_dependencies != loaded.deps
                    || (!python && clojure_dependencies.is_empty())
            }) {
                self.clojure_helper = None;
            }
            match &mut self.helper {
                Some(loaded) => {
                    loaded.helper.follow(cancelled.clone());
                    loaded
                }
                slot @ None => {
                    let (helper, jython_ready) = Helper::start(config, &[], cancelled.clone())?;
                    slot.insert(LoadedHelper {
                        helper,
                        deps: Vec::new(),
                        jython_ready,
                    })
                }
            }
        };
        if python && !loaded.jython_ready {
            return Err(
                "Jython unavailable. Check the pythonLib/blue directory beside the helper JAR."
                    .into(),
            );
        }
        Ok(&mut loaded.helper)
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

#[cfg(test)]
mod tests {
    use super::{
        CLOJURE_DEPENDENCIES_DISABLED, ClojureDependency, ConsoleLanguage, HostRequest, JavaConfig,
        JavaConsole, ProjectDocument, Session,
        transport::{FakeHelper, with_test_launcher},
    };
    use serde_json::{Value, json};
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };

    fn dep(coordinates: &str, version: &str) -> ClojureDependency {
        ClojureDependency {
            coordinates: coordinates.into(),
            version: version.into(),
        }
    }

    fn doc_with_deps(deps: &[(&str, &str)]) -> ProjectDocument {
        let items: String = deps
            .iter()
            .map(|(c, v)| {
                format!(
                    "<clojureLibraryEntry><coordinates>{c}</coordinates><version>{v}</version></clojureLibraryEntry>"
                )
            })
            .collect();
        let xml = format!(
            r#"<blueData version="2.10.1"><score/><pluginData><blueDataObject bdoType="blue.clojure.project.ClojureProjectData">{items}</blueDataObject></pluginData></blueData>"#
        );
        let mut doc = ProjectDocument::default();
        let report = doc.load_xml(&xml, "test.blue", "test");
        assert!(report.ok, "{:?}", report.diagnostics);
        doc
    }

    fn clj_request(code: &str) -> HostRequest {
        HostRequest::Script {
            language: "clojure".into(),
            phase: "score".into(),
            code: code.into(),
            duration: 1.0,
            command: None,
        }
    }

    fn py_request(code: &str) -> HostRequest {
        HostRequest::Script {
            language: "python".into(),
            phase: "score".into(),
            code: code.into(),
            duration: 1.0,
            command: None,
        }
    }

    #[test]
    fn no_java_spawn_before_exact_clojure_dependency_permission() {
        let deps = vec![
            dep("org.clojure/data.json", "2.5.1"),
            dep("org.clojure/core.async", "1.6.681"),
        ];
        let doc = doc_with_deps(&[
            ("org.clojure/data.json", "2.5.1"),
            ("org.clojure/core.async", "1.6.681"),
        ]);
        let configs = [
            JavaConfig::new("fake.jar", std::env::temp_dir()),
            JavaConfig::new("fake.jar", std::env::temp_dir())
                .with_clojure_dependencies(vec![dep("org.clojure/data.json", "2.5.1")]),
            JavaConfig::new("fake.jar", std::env::temp_dir()).with_clojure_dependencies(vec![
                dep("org.clojure/core.async", "1.6.681"),
                dep("org.clojure/data.json", "2.5.1"),
            ]),
            JavaConfig::new("fake.jar", std::env::temp_dir()).with_clojure_dependencies(vec![
                dep("org.clojure/data.json", "2.5.0"),
                dep("org.clojure/core.async", "1.6.681"),
            ]),
        ];
        let _ = deps;
        let spawns = Arc::new(AtomicUsize::new(0));
        let spawns_seen = spawns.clone();
        with_test_launcher(
            move |_| {
                spawns_seen.fetch_add(1, Ordering::SeqCst);
                panic!("helper must not spawn without exact permission");
            },
            || {
                for config in &configs {
                    let mut session = Session::default();
                    let err = session
                        .resolve(&doc, clj_request("(+ 1 1)"), Some(config), &Arc::default())
                        .unwrap_err();
                    assert_eq!(err, CLOJURE_DEPENDENCIES_DISABLED);
                }
            },
        );
        assert_eq!(spawns.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn loads_clojure_dependencies_once_per_session_across_multiple_objects() {
        let deps = vec![dep("org.clojure/data.json", "2.5.1")];
        let doc = doc_with_deps(&[("org.clojure/data.json", "2.5.1")]);
        let config =
            JavaConfig::new("fake.jar", std::env::temp_dir()).with_clojure_dependencies(deps);
        let events: Arc<Mutex<Vec<(usize, String, Value)>>> = Arc::default();
        let next_helper = Arc::new(AtomicUsize::new(0));
        let events_seen = events.clone();
        with_test_launcher(
            move |_| {
                let id = next_helper.fetch_add(1, Ordering::SeqCst);
                let events = events_seen.clone();
                Ok(FakeHelper {
                    killed: Arc::new(AtomicBool::new(false)),
                    respond: Box::new(move |method, params| {
                        events
                            .lock()
                            .unwrap()
                            .push((id, method.to_owned(), params.clone()));
                        Ok(match method {
                            "runtime.health" => json!({ "methods": ["session.init"] }),
                            "session.init" => json!({
                                "projectSessionId": 1,
                                "jythonReady": true,
                                "dependenciesLoaded": params["clojureDependencies"]
                                    .as_array()
                                    .unwrap()
                                    .iter()
                                    .map(|d| json!({
                                        "coordinates": d["coordinates"],
                                        "version": d["version"],
                                        "status": "loaded"
                                    }))
                                    .collect::<Vec<_>>()
                            }),
                            "clojure.evalScoreObject" => json!({ "scoreText": "i1 0 1" }),
                            "jython.evalScoreObject" => json!({ "scoreText": "i2 0 1" }),
                            other => panic!("unexpected method {other}"),
                        })
                    }),
                })
            },
            || {
                let mut session = Session::default();
                let cancel = Arc::default();
                session
                    .resolve(&doc, clj_request("first"), Some(&config), &cancel)
                    .unwrap();
                session
                    .resolve(&doc, clj_request("second"), Some(&config), &cancel)
                    .unwrap();
                session
                    .resolve(&doc, py_request("score = 'i2 0 1'"), Some(&config), &cancel)
                    .unwrap();
            },
        );
        let log = events.lock().unwrap();
        let inits: Vec<_> = log.iter().filter(|(_, m, _)| m == "session.init").collect();
        assert_eq!(inits.len(), 1, "must initialize helper strictly once");
        assert_eq!(inits[0].0, 0);
        assert_eq!(
            inits[0].2["clojureDependencies"],
            json!([{ "coordinates": "org.clojure/data.json", "version": "2.5.1" }])
        );
        let evals: Vec<_> = log
            .iter()
            .filter(|(_, m, _)| m == "clojure.evalScoreObject")
            .collect();
        assert_eq!(evals.len(), 2);
        assert_eq!(evals[0].0, 0);
        assert_eq!(evals[1].0, 0);
    }

    #[test]
    fn python_is_unaffected_and_mixed_session_preserves_python_helper() {
        let doc = doc_with_deps(&[("org.clojure/data.json", "2.5.1")]);
        let unallowed = JavaConfig::new("fake.jar", std::env::temp_dir());
        let allowed = JavaConfig::new("fake.jar", std::env::temp_dir())
            .with_clojure_dependencies(vec![dep("org.clojure/data.json", "2.5.1")]);
        let events: Arc<Mutex<Vec<(usize, String, Value)>>> = Arc::default();
        let next_helper = Arc::new(AtomicUsize::new(0));
        let events_seen = events.clone();
        with_test_launcher(
            move |_| {
                let id = next_helper.fetch_add(1, Ordering::SeqCst);
                let events = events_seen.clone();
                Ok(FakeHelper {
                    killed: Arc::new(AtomicBool::new(false)),
                    respond: Box::new(move |method, params| {
                        events
                            .lock()
                            .unwrap()
                            .push((id, method.to_owned(), params.clone()));
                        Ok(match method {
                            "runtime.health" => json!({ "methods": ["session.init"] }),
                            "session.init" => json!({
                                "projectSessionId": 1,
                                "jythonReady": true,
                                "dependenciesLoaded": params["clojureDependencies"]
                                    .as_array()
                                    .unwrap()
                                    .iter()
                                    .map(|d| json!({
                                        "coordinates": d["coordinates"],
                                        "version": d["version"],
                                        "status": "loaded"
                                    }))
                                    .collect::<Vec<_>>()
                            }),
                            "clojure.evalScoreObject" => json!({ "scoreText": "i1 0 1" }),
                            "jython.evalScoreObject" => json!({ "scoreText": "i2 0 1" }),
                            other => panic!("unexpected method {other}"),
                        })
                    }),
                })
            },
            || {
                let cancel = Arc::default();
                // Python runs cleanly in a project with unallowed Clojure deps.
                let mut py_only = Session::default();
                py_only
                    .resolve(&doc, py_request("score = ''"), Some(&unallowed), &cancel)
                    .unwrap();
                assert!(!py_only.broken());

                // Mixed Python-then-Clojure keeps Python on helper 1 and starts
                // Clojure with deps once on helper 2.
                let mut mixed = Session::default();
                mixed
                    .resolve(&doc, py_request("score = 'a'"), Some(&allowed), &cancel)
                    .unwrap();
                mixed
                    .resolve(&doc, clj_request("c1"), Some(&allowed), &cancel)
                    .unwrap();
                mixed
                    .resolve(&doc, clj_request("c2"), Some(&allowed), &cancel)
                    .unwrap();
                mixed
                    .resolve(&doc, py_request("score = 'b'"), Some(&allowed), &cancel)
                    .unwrap();
            },
        );
        let log = events.lock().unwrap();
        let inits: Vec<_> = log.iter().filter(|(_, m, _)| m == "session.init").collect();
        assert_eq!(inits.len(), 3);
        assert_eq!(inits[0].2["clojureDependencies"], json!([]));
        assert_eq!(inits[1].2["clojureDependencies"], json!([]));
        assert_eq!(
            inits[2].2["clojureDependencies"],
            json!([{ "coordinates": "org.clojure/data.json", "version": "2.5.1" }])
        );
        // Both Python calls in mixed session stayed on helper 1; both Clojure calls on helper 2.
        let py_helpers: Vec<_> = log
            .iter()
            .filter(|(id, m, _)| *id >= 1 && m == "jython.evalScoreObject")
            .map(|(id, _, _)| *id)
            .collect();
        let clj_helpers: Vec<_> = log
            .iter()
            .filter(|(id, m, _)| *id >= 1 && m == "clojure.evalScoreObject")
            .map(|(id, _, _)| *id)
            .collect();
        assert_eq!(py_helpers, vec![1, 1]);
        assert_eq!(clj_helpers, vec![2, 2]);
    }

    #[test]
    fn console_passes_dependencies_only_for_clojure() {
        let config = JavaConfig::new("fake.jar", std::env::temp_dir())
            .with_clojure_dependencies(vec![dep("org.clojure/data.json", "2.5.1")]);
        let seen: Arc<Mutex<Vec<Value>>> = Arc::default();
        let seen_clone = seen.clone();
        with_test_launcher(
            move |_| {
                let seen = seen_clone.clone();
                Ok(FakeHelper {
                    killed: Arc::new(AtomicBool::new(false)),
                    respond: Box::new(move |method, params| {
                        Ok(match method {
                            "runtime.health" => json!({ "methods": ["session.init"] }),
                            "session.init" => {
                                seen.lock()
                                    .unwrap()
                                    .push(params["clojureDependencies"].clone());
                                json!({
                                    "projectSessionId": 1,
                                    "jythonReady": true,
                                    "dependenciesLoaded": params["clojureDependencies"]
                                        .as_array()
                                        .unwrap()
                                        .iter()
                                        .map(|d| json!({
                                            "coordinates": d["coordinates"],
                                            "version": d["version"],
                                            "status": "loaded"
                                        }))
                                        .collect::<Vec<_>>()
                                })
                            }
                            other => panic!("unexpected method {other}"),
                        })
                    }),
                })
            },
            || {
                drop(JavaConsole::start(ConsoleLanguage::Python, &config, Arc::default()).unwrap());
                drop(
                    JavaConsole::start(ConsoleLanguage::Clojure, &config, Arc::default()).unwrap(),
                );
            },
        );
        let seen = seen.lock().unwrap();
        assert_eq!(
            *seen,
            vec![
                json!([]),
                json!([{ "coordinates": "org.clojure/data.json", "version": "2.5.1" }])
            ]
        );
    }

    #[test]
    fn session_restarts_helper_when_clojure_dependencies_change_or_are_removed() {
        let doc_a = doc_with_deps(&[("org.clojure/data.json", "2.5.1")]);
        let doc_b = doc_with_deps(&[("org.clojure/core.async", "1.6.681")]);
        let doc_none = doc_with_deps(&[]);
        let cfg_a = JavaConfig::new("fake.jar", std::env::temp_dir())
            .with_clojure_dependencies(vec![dep("org.clojure/data.json", "2.5.1")]);
        let cfg_b = JavaConfig::new("fake.jar", std::env::temp_dir())
            .with_clojure_dependencies(vec![dep("org.clojure/core.async", "1.6.681")]);
        let cfg_none = JavaConfig::new("fake.jar", std::env::temp_dir());
        let inits: Arc<Mutex<Vec<(usize, Value)>>> = Arc::default();
        let next_helper = Arc::new(AtomicUsize::new(0));
        let inits_seen = inits.clone();
        with_test_launcher(
            move |_| {
                let id = next_helper.fetch_add(1, Ordering::SeqCst);
                let inits = inits_seen.clone();
                Ok(FakeHelper {
                    killed: Arc::new(AtomicBool::new(false)),
                    respond: Box::new(move |method, params| {
                        Ok(match method {
                            "runtime.health" => json!({ "methods": ["session.init"] }),
                            "session.init" => {
                                inits
                                    .lock()
                                    .unwrap()
                                    .push((id, params["clojureDependencies"].clone()));
                                json!({
                                    "projectSessionId": 1,
                                    "jythonReady": true,
                                    "dependenciesLoaded": params["clojureDependencies"]
                                        .as_array()
                                        .unwrap()
                                        .iter()
                                        .map(|d| json!({
                                            "coordinates": d["coordinates"],
                                            "version": d["version"],
                                            "status": "loaded"
                                        }))
                                        .collect::<Vec<_>>()
                                })
                            }
                            "clojure.evalScoreObject" => json!({ "scoreText": "i1 0 1" }),
                            "jython.evalScoreObject" => json!({ "scoreText": "i2 0 1" }),
                            other => panic!("unexpected method {other}"),
                        })
                    }),
                })
            },
            || {
                let cancel = Arc::default();
                let mut session = Session::default();
                // Start with [A].
                session
                    .resolve(&doc_a, clj_request("a"), Some(&cfg_a), &cancel)
                    .unwrap();
                // Switch to [B] -> must restart helper with [B].
                session
                    .resolve(&doc_b, clj_request("b"), Some(&cfg_b), &cancel)
                    .unwrap();
                // Remove deps ([]) -> must restart helper with [].
                session
                    .resolve(&doc_none, clj_request("none"), Some(&cfg_none), &cancel)
                    .unwrap();
                // Clojure with [A] then Python after revocation (cfg_none) -> must restart Python helper with [].
                let mut py_session = Session::default();
                py_session
                    .resolve(&doc_a, clj_request("a"), Some(&cfg_a), &cancel)
                    .unwrap();
                py_session
                    .resolve(
                        &doc_none,
                        py_request("score = ''"),
                        Some(&cfg_none),
                        &cancel,
                    )
                    .unwrap();
            },
        );
        let inits = inits.lock().unwrap();
        assert_eq!(inits.len(), 5, "{inits:?}");
        assert_eq!(
            inits[0].1,
            json!([{ "coordinates": "org.clojure/data.json", "version": "2.5.1" }])
        );
        assert_eq!(
            inits[1].1,
            json!([{ "coordinates": "org.clojure/core.async", "version": "1.6.681" }])
        );
        assert_eq!(inits[2].1, json!([]));
        assert_eq!(
            inits[3].1,
            json!([{ "coordinates": "org.clojure/data.json", "version": "2.5.1" }])
        );
        assert_eq!(inits[4].1, json!([]));
    }

    #[test]
    fn mixed_python_first_session_retires_clojure_helper_on_change_empty_and_revocation() {
        let doc_a = doc_with_deps(&[("org.clojure/data.json", "2.5.1")]);
        let doc_b = doc_with_deps(&[("org.clojure/core.async", "1.6.681")]);
        let doc_none = doc_with_deps(&[]);
        let cfg_a = JavaConfig::new("fake.jar", std::env::temp_dir())
            .with_clojure_dependencies(vec![dep("org.clojure/data.json", "2.5.1")]);
        let cfg_b = JavaConfig::new("fake.jar", std::env::temp_dir())
            .with_clojure_dependencies(vec![dep("org.clojure/core.async", "1.6.681")]);
        let cfg_none = JavaConfig::new("fake.jar", std::env::temp_dir());
        with_test_launcher(
            |_| {
                Ok(FakeHelper {
                    killed: Arc::new(AtomicBool::new(false)),
                    respond: Box::new(|method, params| {
                        Ok(match method {
                            "runtime.health" => json!({ "methods": ["session.init"] }),
                            "session.init" => json!({
                                "projectSessionId": 1,
                                "jythonReady": true,
                                "dependenciesLoaded": params["clojureDependencies"]
                                    .as_array()
                                    .unwrap()
                                    .iter()
                                    .map(|d| json!({
                                        "coordinates": d["coordinates"],
                                        "version": d["version"],
                                        "status": "loaded"
                                    }))
                                    .collect::<Vec<_>>()
                            }),
                            "clojure.evalScoreObject" => json!({ "scoreText": "i1 0 1" }),
                            "jython.evalScoreObject" => json!({ "scoreText": "i2 0 1" }),
                            other => panic!("unexpected method {other}"),
                        })
                    }),
                })
            },
            || {
                let cancel = Arc::default();
                // Python -> Clojure [A] -> Clojure [B] -> Clojure [] retires clojure_helper on [].
                let mut s1 = Session::default();
                s1.resolve(&doc_a, py_request("score = ''"), Some(&cfg_a), &cancel)
                    .unwrap();
                s1.resolve(&doc_a, clj_request("a"), Some(&cfg_a), &cancel)
                    .unwrap();
                assert_eq!(
                    s1.clojure_helper.as_ref().unwrap().deps,
                    vec![dep("org.clojure/data.json", "2.5.1")]
                );
                s1.resolve(&doc_b, clj_request("b"), Some(&cfg_b), &cancel)
                    .unwrap();
                assert_eq!(
                    s1.clojure_helper.as_ref().unwrap().deps,
                    vec![dep("org.clojure/core.async", "1.6.681")]
                );
                s1.resolve(&doc_none, clj_request("none"), Some(&cfg_none), &cancel)
                    .unwrap();
                assert!(s1.clojure_helper.is_none());

                // Python -> Clojure [A] -> Python with cfg_none retires clojure_helper on revocation.
                let mut s2 = Session::default();
                s2.resolve(&doc_a, py_request("score = ''"), Some(&cfg_a), &cancel)
                    .unwrap();
                s2.resolve(&doc_a, clj_request("a"), Some(&cfg_a), &cancel)
                    .unwrap();
                assert!(s2.clojure_helper.is_some());
                s2.resolve(
                    &doc_none,
                    py_request("score = ''"),
                    Some(&cfg_none),
                    &cancel,
                )
                .unwrap();
                assert!(s2.clojure_helper.is_none());
            },
        );
    }
}
