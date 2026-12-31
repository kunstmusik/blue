//! Opt-in tests for the local shaded helper. All guest programs are synthetic.
use blue_data::project::{CsdOptions, ProjectDocument};
use blue_host::{
    JavaConfig, Options, compile, compile_playback_observed, test_python_instrument,
    test_score_object,
};
use std::{
    env, fs,
    path::PathBuf,
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};

const SINE: &str = include_str!("../../../fixtures/sine.blue");
const SCORE: &str = "<score>i1 0 2 440 0.2</score>";

fn enabled(dir: PathBuf) -> Options {
    let jar = env::var_os("BLUE_JAVA_JAR").expect("Set BLUE_JAVA_JAR to the standalone helper JAR");
    options_with_jar(jar.into(), dir)
}

fn options_with_jar(jar: PathBuf, dir: PathBuf) -> Options {
    let mut java = JavaConfig::new(jar, dir);
    java.timeout = Duration::from_secs(30);
    Options {
        java: Some(java),
        ..Default::default()
    }
}

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "synthetic.blue", "test");
    assert!(report.ok, "{:?}", report.diagnostics);
    doc
}

fn python(code: &str) -> String {
    SINE.replace(
        "GenericScore\"",
        "PythonObject\" onLoadProcessable=\"true\"",
    )
    .replace(SCORE, &format!("<pythonCode>{code}</pythonCode>"))
}

#[test]
fn cancelled_instrument_test_does_not_open_java_helper() {
    use std::sync::{Arc, atomic::AtomicBool};

    let config = JavaConfig::new(env::temp_dir(), env::temp_dir());
    let error = test_python_instrument(
        "instrument = 'unused'".into(),
        &config,
        Arc::new(AtomicBool::new(true)),
    )
    .unwrap_err();
    assert_eq!(error, "Python instrument test cancelled");
}

#[test]
#[ignore = "requires BLUE_JAVA_JAR"]
fn instrument_test_returns_only_generated_body_from_a_fresh_jython_helper() {
    let options = enabled(env::temp_dir());
    let config = options.java.as_ref().unwrap();
    let source = "counter = globals().get('counter', 0) + 1\ninstrument = 'out %d' % counter";
    for _ in 0..2 {
        assert_eq!(
            test_python_instrument(source.into(), config, options.cancelled.clone()).unwrap(),
            "out 1"
        );
    }
    let error =
        test_python_instrument("if :".into(), config, options.cancelled.clone()).unwrap_err();
    assert!(error.contains("JYTHON_SYNTAX_ERROR"), "{error}");
}

fn clojure(code: &str) -> String {
    SINE.replace(
        "GenericScore\"",
        "ClojureObject\" onLoadProcessable=\"true\"",
    )
    .replace(SCORE, &format!("<clojureCode>{code}</clojureCode>"))
}

fn score_test_target(doc: &ProjectDocument) -> String {
    doc.keyed_score_timeline()[0].layers[0].objects[0]
        .key
        .to_opaque_id()
}

#[test]
#[ignore = "requires BLUE_JAVA_JAR"]
fn soundobject_test_initializes_and_resets_each_java_language() {
    let options = enabled(env::temp_dir());
    let config = options.java.as_ref().unwrap();
    for (xml, failing, diagnostic) in [
        (
            python(
                "counter = globals().get('counter', 0) + 1\nscore = 'i1 0 %d %d' % (blueDuration, counter)",
            ),
            python("if :"),
            "JYTHON_SYNTAX_ERROR",
        ),
        (
            clojure(
                r#"(defonce passes (atom 0))
(swap! passes inc)
(if (= 1 @passes)
    (assert (nil? (resolve 'blueDuration)))
    (def score (str "i1 0 " (int (var-get (resolve 'blueDuration))) " " @passes)))"#,
            ),
            clojure(r#"(throw (Exception. "controlled score test error"))"#),
            "controlled score test error",
        ),
    ] {
        let doc = load(&xml);
        let id = score_test_target(&doc);
        let before = doc.project().unwrap().save_xml();
        assert_eq!(
            test_score_object(&doc, &id, config, options.cancelled.clone()).unwrap(),
            "i1\t0.0\t2\t2",
        );
        let failure = load(&failing);
        let error = test_score_object(
            &failure,
            &score_test_target(&failure),
            config,
            options.cancelled.clone(),
        )
        .unwrap_err();
        assert!(error.contains(diagnostic), "{error}");
        assert_eq!(
            test_score_object(&doc, &id, config, options.cancelled.clone()).unwrap(),
            "i1\t0.0\t2\t2",
        );
        assert_eq!(doc.project().unwrap().save_xml(), before);
        assert_eq!(doc.revision(), 0);
    }
}

#[test]
fn cancelled_soundobject_test_does_not_initialize_a_helper() {
    use std::sync::{Arc, atomic::AtomicBool};

    let doc = load(&python("score = 'i1 0 2 220'"));
    let config = JavaConfig::new(env::temp_dir(), env::temp_dir());
    let error = test_score_object(
        &doc,
        &score_test_target(&doc),
        &config,
        Arc::new(AtomicBool::new(true)),
    )
    .unwrap_err();
    assert_eq!(error, "SoundObject test cancelled");
}

#[test]
#[ignore = "requires BLUE_JAVA_JAR"]
fn cancels_active_soundobject_test_in_each_java_language() {
    for (language, xml) in [
        (
            "python",
            python("import time\nopen('started', 'w').close()\ntime.sleep(60)"),
        ),
        (
            "clojure",
            clojure(r#"(spit "started" "") (Thread/sleep 60000)"#),
        ),
    ] {
        let dir = env::temp_dir().join(format!(
            "blue score test cancel {language} {}",
            std::process::id()
        ));
        fs::create_dir(&dir).unwrap();
        let marker = dir.join("started");
        let options = enabled(dir.clone());
        let cancelled = options.cancelled.clone();
        let signal = thread::spawn(move || {
            let started = Instant::now();
            while !marker.is_file() {
                if started.elapsed() > Duration::from_secs(30) {
                    return false;
                }
                thread::sleep(Duration::from_millis(10));
            }
            cancelled.store(true, Ordering::Release);
            true
        });
        let doc = load(&xml);
        let result = test_score_object(
            &doc,
            &score_test_target(&doc),
            options.java.as_ref().unwrap(),
            options.cancelled,
        );
        let started = signal.join().unwrap();
        fs::remove_dir_all(dir).unwrap();
        assert!(started, "{language}: {result:?}");
        assert_eq!(
            result.unwrap_err(),
            "SoundObject test cancelled",
            "{language}"
        );
    }
}

#[test]
#[ignore = "requires BLUE_JAVA_JAR"]
fn jython_shares_on_load_score_and_instrument_only_within_one_compile() {
    let mut xml = python(
        r#"from java.io import File
from java.lang import System
import pmask
System.out.println('guest console')
counter = globals().get('counter', 0) + 1
if counter == 2:
    assert File(blueProjectDir).getCanonicalFile() == File('.').getCanonicalFile()
    score = 'i1 0 %d %d' % (blueDuration, counter)"#,
    )
    .replace("GenericInstrument", "PythonInstrument");
    let start = xml.find("<instrumentText>").unwrap() + "<instrumentText>".len();
    let end = xml.find("</instrumentText>").unwrap();
    xml.replace_range(start..end, "instrument = 'out %d' % counter");
    let doc = load(&xml);
    let before = doc.project().unwrap().save_xml();
    let options = enabled(env::temp_dir());
    for disk in [false, true] {
        let csd = compile(&doc, disk, &options).unwrap();
        assert!(csd.contains("i1\t0.0\t2\t2"), "{csd}");
        assert!(csd.contains("out 2"));
        assert!(!csd.contains("guest console"));
    }
    let (plan, channels) = compile_playback_observed(&doc, &options, CsdOptions::default());
    let csd = plan.unwrap().playback.csd_text;
    assert!(csd.contains("i1\t0.0\t2\t2"), "{csd}");
    assert!(csd.contains("out 2"));
    assert!(channels.is_empty());
    assert_eq!(doc.project().unwrap().save_xml(), before);
}

#[test]
#[ignore = "requires BLUE_JAVA_JAR"]
fn machine_command_and_python_processor_round_trip() {
    let xml = SINE.replace("GenericScore", "Machine").replace(SCORE,
        r#"<outputMode>SCORE</outputMode>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name><instrumentText>outs 0, 0</instrumentText></instrument>
        <scoreGeneration mode="SCRIPT" languageType="PYTHON">
          <code>score = 'i1 0 %d %s 0.2' % (blueDuration, commandline)</code>
          <noteText/><commandLine>440</commandLine>
        </scoreGeneration><comment/>"#)
        .replace("</soundLayer>", r#"<noteProcessorChain>
        <noteProcessor type="blue.noteProcessor.PythonProcessor"><code>for note in noteList:
    note.setPField(str(2 * int(note.getPField(4))), 4)</code></noteProcessor>
        </noteProcessorChain></soundLayer>"#);
    let csd = compile(&load(&xml), false, &enabled(env::temp_dir())).unwrap();
    assert!(csd.contains("i1\t0.0\t2\t880\t0.2"), "{csd}");
}

#[test]
#[ignore = "requires BLUE_JAVA_JAR"]
fn clojure_on_load_and_score_share_namespace() {
    let xml = SINE
        .replace(
            "GenericScore\"",
            "ClojureObject\" onLoadProcessable=\"true\"",
        )
        .replace(
            SCORE,
            r#"<clojureCode>(defonce passes (atom 0))
(swap! passes inc)
(if (= 1 @passes)
    (assert (nil? (resolve 'blueDuration)))
    (def score (str "i1 0 " (int (var-get (resolve 'blueDuration))) " " @passes)))</clojureCode>"#,
        );
    let csd = compile(&load(&xml), false, &enabled(env::temp_dir())).unwrap();
    assert!(csd.contains("i1\t0.0\t2\t2"), "{csd}");
}

#[test]
#[ignore = "requires BLUE_JAVA_JAR"]
fn syntax_error_and_timeout_fail_compilation() {
    let mut options = enabled(env::temp_dir());
    let error = compile(&load(&python("if :")), false, &options).unwrap_err();
    assert!(error.contains("JYTHON_SYNTAX_ERROR"), "{error}");
    options.java.as_mut().unwrap().timeout = Duration::from_millis(10);
    let error = compile(
        &load(&python("import time\ntime.sleep(60)")),
        false,
        &options,
    )
    .unwrap_err();
    assert!(error.contains("timed out"), "{error}");
}

#[test]
#[ignore = "requires BLUE_JAVA_JAR"]
fn cancel_during_guest_evaluation() {
    let dir = env::temp_dir().join(format!("blue java cancellation {}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let marker = dir.join("started");
    let options = enabled(dir.clone());
    let cancelled = options.cancelled.clone();
    let doc = load(&python(
        "import time\nopen('started', 'w').close()\ntime.sleep(60)",
    ));
    let signal = thread::spawn(move || {
        let start = Instant::now();
        while !marker.is_file() {
            if start.elapsed() > Duration::from_secs(30) {
                return false;
            }
            thread::sleep(Duration::from_millis(10));
        }
        cancelled.store(true, Ordering::Release);
        true
    });
    let (result, _) = compile_playback_observed(&doc, &options, CsdOptions::default());
    let started = signal.join().unwrap();
    fs::remove_dir_all(dir).unwrap();
    assert!(started, "{result:?}");
    let error = result.unwrap_err();
    assert!(error.contains("cancelled"), "{error}");
}

#[test]
fn loading_does_not_require_java_or_grant_execution() {
    let doc = load(&python("score = 'i1 0 2 220 0.2'"));
    let before = doc.project().unwrap().save_xml();
    assert!(
        compile(&doc, false, &Options::default())
            .unwrap_err()
            .contains("Java execution disabled")
    );
    let options = options_with_jar(PathBuf::new(), env::temp_dir());
    assert!(
        compile(&doc, false, &options)
            .unwrap_err()
            .contains("Cannot open Java helper")
    );
    for (options, message) in [
        (Options::default(), "Java execution disabled"),
        (options.clone(), "Cannot open Java helper"),
    ] {
        let (plan, channels) = compile_playback_observed(&doc, &options, CsdOptions::default());
        assert!(plan.unwrap_err().contains(message));
        assert!(channels.is_empty());
    }
    assert_eq!(before, doc.project().unwrap().save_xml());
    // An unused Java option does not probe or start the helper.
    let plain = load(SINE);
    assert_eq!(
        compile(&plain, false, &options).unwrap(),
        plain.to_csd().unwrap()
    );
}

#[test]
fn unresolved_clojure_dependencies_are_diagnosed_before_java_starts() {
    let xml = SINE.replace("GenericScore","ClojureObject")
        .replace(SCORE,"<clojureCode>unused</clojureCode>")
        .replace("</blueData>",r#"<pluginData><blueDataObject bdoType="blue.clojure.project.ClojureProjectData"><clojureLibraryEntry><coordinates>example/unresolved</coordinates><version>1.0</version></clojureLibraryEntry></blueDataObject></pluginData></blueData>"#);
    let doc = load(&xml);
    let options = options_with_jar(PathBuf::new(), env::temp_dir());
    let error = compile(&doc, false, &options).unwrap_err();
    assert!(
        error.contains(blue_host::CLOJURE_DEPENDENCIES_DISABLED),
        "{error}"
    );
}

// A terminating desktop process cannot rely on Rust destructors. The helper
// must notice its parent has gone even while it is busy evaluating code.
#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_JAVA_JAR and ps"]
fn helper_stops_when_its_parent_exits_during_a_script() {
    use std::process::{Command, Stdio};
    let dir = env::temp_dir().join(format!("blue-java-parent-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let marker = dir.join("pid");
    let doc = dir.join("trusted.blue");
    fs::write(
        &doc,
        python(
            r#"from java.lang import ProcessHandle
import time
with open('pid', 'w') as pid:
    pid.write(str(ProcessHandle.current().pid()))
time.sleep(30)"#,
        ),
    )
    .unwrap();
    let mut parent = Command::new(env!("CARGO_BIN_EXE_blue-host"))
        .arg("--java-jar")
        .arg(enabled(dir.clone()).java.unwrap().jar)
        .arg(&doc)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let started = Instant::now();
    let pid = loop {
        if let Some(pid) = fs::read_to_string(&marker)
            .ok()
            .and_then(|s| s.parse::<u32>().ok())
        {
            break pid;
        }
        if parent.try_wait().unwrap().is_some() || started.elapsed() > Duration::from_secs(25) {
            let _ = parent.kill();
            let _ = parent.wait();
            panic!("Synthetic script did not start");
        }
        thread::sleep(Duration::from_millis(20));
    };
    parent.kill().unwrap();
    parent.wait().unwrap();
    let stopped = Instant::now();
    loop {
        let status = Command::new("ps")
            .args(["-p", &pid.to_string(), "-o", "stat="])
            .output()
            .unwrap();
        let state = String::from_utf8_lossy(&status.stdout);
        if state.trim().is_empty() || state.trim().starts_with('Z') {
            break;
        }
        assert!(
            stopped.elapsed() < Duration::from_secs(5),
            "helper {pid} survived its owner"
        );
        thread::sleep(Duration::from_millis(30));
    }
    fs::remove_dir_all(dir).unwrap();
}
#[test]
#[ignore = "requires BLUE_JAVA_JAR"]
fn machine_test_runs_only_the_active_score_language() {
    let options = enabled(env::temp_dir());
    let config = options.java.as_ref().unwrap();
    for (language, code) in [
        ("PYTHON", "score = 'i1 0 %d 330' % blueDuration"),
        (
            "CLOJURE",
            r#"(def score (str "i1 0 " (int blueDuration) " 330"))"#,
        ),
    ] {
        let xml = SINE.replace("blue.soundObject.GenericScore", "Machine").replace(SCORE,&format!(r#"
        <outputMode>SCORE</outputMode>
        <instrument type="blue.orchestra.BlueSynthBuilder"><instrumentText>out 0</instrumentText></instrument>
        <scoreGeneration mode="SCRIPT" languageType="{language}">
        <code>{code}</code><noteText>inactive</noteText><commandLine/>
        </scoreGeneration><comment/>"#));
        let doc = load(&xml);
        let before = doc.project().unwrap().save_xml();
        assert_eq!(
            test_score_object(
                &doc,
                &score_test_target(&doc),
                config,
                options.cancelled.clone()
            )
            .unwrap(),
            "i1\t0.0\t2\t330"
        );
        assert_eq!(doc.project().unwrap().save_xml(), before);
        assert_eq!(doc.revision(), 0);
    }
}

#[test]
#[ignore = "requires BLUE_JAVA_JAR"]
fn python_processor_records_each_scope_once_in_render_order() {
    let mut xml = SINE.to_owned();
    for (anchor, digit) in [
        ("<name>Sine Phrase</name>", 1),
        ("<soundLayer name=\"Layer 1\">", 2),
        ("<name>SoundObject Layer Group</name>", 3),
        ("<score>", 4),
    ] {
        let chain = format!(
            r#"<noteProcessorChain>
        <noteProcessor type="blue.noteProcessor.PythonProcessor"><code>for note in noteList:
    note.setPField(str(10 * int(float(note.getPField(4))) + {digit}), 4)</code></noteProcessor>
        </noteProcessorChain>"#
        );
        xml = xml.replacen(anchor, &format!("{anchor}{chain}"), 1);
    }
    let document = load(&xml);
    let saved = document.project().unwrap().checked_save_xml().unwrap();
    let csd = compile(&load(&saved), false, &enabled(env::temp_dir())).unwrap();
    assert!(csd.contains("i1\t0.0\t2\t4401234\t0.2"), "{csd}");
    assert_eq!(
        document.project().unwrap().checked_save_xml().unwrap(),
        saved
    );
}
