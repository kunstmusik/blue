use super::*;

fn granted() -> Options {
    Options {
        javascript: true,
        ..Options::default()
    }
}

fn evaluation(console: &JavaScriptConsole, code: &str) -> Result<crate::ConsoleEvaluation, String> {
    console
        .submit(code.into(), None)?
        .recv_timeout(Duration::from_secs(3))
        .expect("console response")
}

#[test]
fn javascript_console_captures_output_and_keeps_only_its_own_definitions() {
    assert_eq!(
        JavaScriptConsole::start(&Options::default())
            .err()
            .as_deref(),
        Some("JavaScript disabled"),
    );
    let console = JavaScriptConsole::start(&granted()).unwrap();
    let other = JavaScriptConsole::start(&granted()).unwrap();
    let first = evaluation(
        &console,
        "let x = 7; var previousPrint = print; print('value', x); console.warn('warning'); ({x})",
    )
    .unwrap();
    assert_eq!(first.stdout, "value 7");
    assert_eq!(first.stderr, "warning");
    assert_eq!(first.result.unwrap(), "{\n  \"x\": 7\n}");
    assert_eq!(
        evaluation(&console, "print(''); console.log('next')")
            .unwrap()
            .stdout,
        "\nnext"
    );
    let failure = evaluation(
        &console,
        "previousPrint('stale'); console.error('details'); throw new Error('test failure')",
    )
    .unwrap();
    assert!(failure.stdout.is_empty());
    assert_eq!(failure.stderr, "details");
    assert_eq!(failure.result.unwrap_err(), "test failure");
    assert_eq!(evaluation(&console, "x + 2").unwrap().result.unwrap(), "9");
    assert_eq!(
        evaluation(&other, "typeof x").unwrap().result.unwrap(),
        "undefined"
    );
    console
        .reset()
        .unwrap()
        .recv_timeout(Duration::from_secs(3))
        .unwrap()
        .unwrap();
    assert_eq!(
        evaluation(&console, "typeof x").unwrap().result.unwrap(),
        "undefined"
    );
}

#[test]
fn console_has_no_host_apis_and_never_runs_queued_promise_jobs() {
    let console = JavaScriptConsole::start(&granted()).unwrap();
    let no_api = evaluation(
        &console,
        "[typeof require, typeof process, typeof os, typeof std, typeof fetch, typeof setTimeout, typeof blueProjectDir, typeof blueProject, typeof blueData].every(x => x === 'undefined')",
    )
    .unwrap();
    assert_eq!(no_api.result.unwrap(), "true");
    let blocked = evaluation(
        &console,
        "Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 25)",
    )
    .unwrap();
    assert!(blocked.result.is_err(), "the runtime must not block");
    let asynchronous = evaluation(
        &console,
        "var leaked = 1; Promise.resolve().then(() => { leaked = 2; })",
    )
    .unwrap_err();
    assert!(asynchronous.contains("Asynchronous JavaScript"));
    assert_eq!(
        evaluation(&console, "typeof leaked")
            .unwrap()
            .result
            .unwrap(),
        "undefined"
    );
}

#[test]
fn javascript_bounds_code_results_messages_memory_and_stack() {
    let options = granted();
    let too_long = " ".repeat(MAX_INPUT + 1);
    assert!(
        test_javascript_instrument(too_long.clone(), &options)
            .unwrap_err()
            .contains("source exceeds")
    );
    let console = JavaScriptConsole::start(&options).unwrap();
    assert!(console.submit(too_long, None).is_err());
    assert!(
        test_javascript_instrument("instrument = 'x'.repeat(1048577)".into(), &options)
            .unwrap_err()
            .contains("output exceeds")
    );
    for code in [
        "instrument = 'x'.repeat(67108864)",
        "function recur(){ recur(); } recur();",
    ] {
        assert!(test_javascript_instrument(code.into(), &options).is_err());
    }
    let bounded = evaluation(&console, "print('x'.repeat(1048577))").unwrap();
    assert!(bounded.stdout.is_empty());
    assert!(bounded.result.unwrap_err().contains("output exceeds"));
    let diagnostic = evaluation(&console, "throw new Error('x'.repeat(10000))")
        .unwrap()
        .result
        .unwrap_err();
    assert!(diagnostic.len() <= MAX_DIAGNOSTIC);
    let reentrant = evaluation(
        &console,
        "console.log({get x(){console.log('inner'); return 7;}})",
    )
    .unwrap();
    assert_eq!(reentrant.stdout, "inner\n{\n  \"x\": 7\n}");
}

#[test]
fn deadline_covers_guest_result_conversion_and_cancellation_retires_work() {
    let options = Options {
        timeout: Duration::from_millis(50),
        ..granted()
    };
    let result = test_javascript_instrument(
        "instrument = {toString(){while (true) {}}}".into(),
        &options,
    );
    assert_eq!(result.unwrap_err(), "JavaScript timed out");
    let console = JavaScriptConsole::start(&options).unwrap();
    let result = evaluation(&console, "var timedOut = 1; while (true) {}");
    assert_eq!(result.unwrap_err(), "JavaScript timed out");
    assert_eq!(
        evaluation(&console, "typeof timedOut")
            .unwrap()
            .result
            .unwrap(),
        "undefined"
    );

    let within_deadline = granted();
    let console = JavaScriptConsole::start(&within_deadline).unwrap();
    let response = console.submit("while (true) {}".into(), None).unwrap();
    within_deadline.cancelled.store(true, Ordering::Release);
    assert_eq!(
        response
            .recv_timeout(Duration::from_secs(3))
            .unwrap()
            .unwrap_err(),
        "JavaScript cancelled"
    );
    assert!(console.submit("7".into(), None).is_err());

    let live_options = granted();
    let console = JavaScriptConsole::start(&live_options).unwrap();
    let response = console.submit("while (true) {}".into(), None).unwrap();
    drop(console);
    assert!(!live_options.cancelled.load(Ordering::Acquire));
    assert_eq!(
        response
            .recv_timeout(Duration::from_secs(3))
            .unwrap()
            .unwrap_err(),
        "JavaScript cancelled"
    );
}

#[test]
fn instrument_tests_require_a_grant_and_never_share_console_state() {
    let code = "var count = (count || 0) + 1; instrument = 'out ' + count;";
    assert_eq!(
        test_javascript_instrument(code.into(), &Options::default()).unwrap_err(),
        "JavaScript disabled"
    );
    let options = granted();
    let console = JavaScriptConsole::start(&options).unwrap();
    assert_eq!(
        evaluation(&console, "var count = 7; count")
            .unwrap()
            .result
            .unwrap(),
        "7"
    );
    for _ in 0..2 {
        assert_eq!(
            test_javascript_instrument(code.into(), &options).unwrap(),
            "out 1"
        );
    }
    assert_eq!(evaluation(&console, "count").unwrap().result.unwrap(), "7");
}

#[test]
fn javascript_score_object_test_runs_only_its_on_load_and_score_in_a_fresh_runtime() {
    let xml = include_str!("../../../../fixtures/sine.blue")
        .replace(
            "GenericScore\"",
            "JavaScriptObject\" onLoadProcessable=\"true\"",
        )
        .replace(
            "<score>i1 0 2 440 0.2</score>",
            "<javaScriptCode>var passes = (passes || 0) + 1; score = 'i1 0 ' + blueDuration + ' ' + passes;</javaScriptCode>",
        );
    let mut document = ProjectDocument::default();
    assert!(document.load_xml(&xml, "synthetic", "test").ok);
    let target = document.keyed_score_timeline()[0].layers[0].objects[0]
        .key
        .to_opaque_id();
    let before = document.project().unwrap().save_xml();
    assert_eq!(
        test_javascript_score_object(&document, &target, &Options::default()).unwrap_err(),
        "JavaScript disabled"
    );
    for _ in 0..2 {
        assert_eq!(
            test_javascript_score_object(&document, &target, &granted()).unwrap(),
            "i1\t0.0\t2\t2"
        );
    }
    assert!(test_javascript_score_object(&document, "stale", &granted()).is_err());
    assert_eq!(document.project().unwrap().save_xml(), before);
}

#[test]
fn compilation_output_budget_spans_multiple_requests() {
    let mut session = Session {
        output_bytes: MAX_COMPILE_OUTPUT - 2,
        ..Session::default()
    };
    let request = || HostRequest::Script {
        language: "javascript".into(),
        phase: "instrument".into(),
        duration: 0.,
        command: None,
        code: "instrument = 'π'".into(),
    };
    assert!(session.resolve(request(), &granted()).is_ok());
    assert_eq!(session.output_bytes, MAX_COMPILE_OUTPUT);
    let error = session.resolve(request(), &granted()).unwrap_err();
    assert!(error.contains("16 MiB"), "{error}");
    assert!(Session::default().resolve(request(), &granted()).is_ok());
}

#[test]
fn queued_work_cannot_publish_incomplete_score_or_instrument_output() {
    let source = include_str!("../../../../fixtures/scripted.blue");
    for (marker, assignment) in [
        ("var counter", "score = 'i1 0 1'"),
        ("instrument =", "instrument = 'out 0'"),
    ] {
        let deferred = format!("Promise.resolve().then(() => {{ {assignment}; }}); {marker}");
        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(&source.replace(marker, &deferred), "async", "test")
                .ok
        );
        let error = crate::compile(&doc, false, &granted()).unwrap_err();
        assert!(error.contains("Asynchronous JavaScript"), "{error}");
        if marker == "var counter" {
            let target = doc.keyed_score_timeline()[0].layers[0].objects[0]
                .key
                .to_opaque_id();
            let error = test_javascript_score_object(&doc, &target, &granted()).unwrap_err();
            assert!(error.contains("Asynchronous JavaScript"), "{error}");
        }
    }
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(source, "clean", "test").ok);
    assert!(
        crate::compile(&doc, false, &granted())
            .unwrap()
            .contains("iamp = p5 * 1")
    );
}
#[test]
fn javascript_machine_test_requires_a_grant_and_keeps_the_private_voice_local() {
    let xml = include_str!("../../../../fixtures/sine.blue").replace("blue.soundObject.GenericScore", "Machine").replace(
        "<score>i1 0 2 440 0.2</score>",
        r#"<outputMode>BOTH</outputMode>
        <instrument type="blue.orchestra.BlueSynthBuilder"><instrumentText>out 0</instrumentText></instrument>
        <scoreGeneration mode="SCRIPT" languageType="JAVASCRIPT">
        <code>var count = (count || 0) + 1; score = 'i&lt;MACHINE_ID&gt;.5 0 ' + blueDuration + ' ' + count;</code>
        <noteText/><commandLine/></scoreGeneration><comment/>"#,
    );
    let mut document = ProjectDocument::default();
    assert!(document.load_xml(&xml, "synthetic", "test").ok);
    let target = document.keyed_score_timeline()[0].layers[0].objects[0]
        .key
        .to_opaque_id();
    let before = document.project().unwrap().save_xml();
    assert!(test_javascript_score_object(&document, &target, &Options::default()).is_err());
    for _ in 0..2 {
        assert_eq!(
            test_javascript_score_object(&document, &target, &granted()).unwrap(),
            "i1.5\t0.0\t2\t1"
        );
    }
    assert_eq!(document.project().unwrap().save_xml(), before);
    assert_eq!(document.revision(), 0);
}

#[test]
fn project_text_reaches_the_console_as_data() {
    let hostile = "\"}); globalThis.pwned = 1; ({x:\" ' ` ${globalThis.pwned = 2} \\ \u{2028}";
    let escaped = hostile.replace('&', "&amp;").replace('<', "&lt;");
    let xml = include_str!("../../../../fixtures/sine.blue").replace(
        "</blueData>",
        &format!(
            "<scratchPadData><scratchText>{escaped}</scratchText></scratchPadData></blueData>"
        ),
    );
    let mut document = blue_data::project::ProjectDocument::default();
    assert!(document.load_xml(&xml, "hostile", "test").ok);
    let console = JavaScriptConsole::start(&granted()).unwrap();
    let read = |code: &str| {
        let bindings = crate::ConsoleBindings::new(&document, None, None).unwrap();
        console
            .submit(code.into(), Some(bindings))
            .unwrap()
            .recv_timeout(Duration::from_secs(3))
            .unwrap()
            .unwrap()
            .result
            .unwrap()
    };
    // A guest replacement of the parser does not see the next copy.
    read("JSON.parse = () => 'replaced'; blueData.scratchPad.text = 'changed'; 1");
    assert_eq!(read("blueData.scratchPad.text"), hostile);
    assert_eq!(read("typeof globalThis.pwned"), "undefined");
    assert_eq!(read("[blueData.filePath, blueProjectDir].join('|')"), "|");
}

#[test]
fn a_user_variable_survives_a_command_that_carries_bindings() {
    let mut document = blue_data::project::ProjectDocument::default();
    assert!(
        document
            .load_xml(
                include_str!("../../../../fixtures/sine.blue"),
                "kept",
                "test"
            )
            .ok
    );
    let console = JavaScriptConsole::start(&granted()).unwrap();
    let read = |code: &str| {
        let bindings = crate::ConsoleBindings::new(&document, None, None).unwrap();
        console
            .submit(code.into(), Some(bindings))
            .unwrap()
            .recv_timeout(Duration::from_secs(3))
            .unwrap()
            .unwrap()
            .result
            .unwrap()
    };
    read("var kept = 7; globalThis.also = 'yes'; let lexical = 1");
    assert_eq!(read("[kept, also, lexical].join()"), "7,yes,1");
}
