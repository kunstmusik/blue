#![cfg(feature = "javascript")]
use blue_data::project::{
    BlueLiveField, BlueLiveTrigger, ProjectDocument, ProjectOperation, ScoreScriptLanguage,
    SoundObjectContent, SoundObjectEdit,
};
use blue_host::{BlueLiveWorker, Options, prepare_blue_live_trigger};
use std::{
    sync::{Arc, atomic::Ordering},
    thread,
    time::{Duration, Instant},
};

const FIXTURE: &str = include_str!("../../../../fixtures/scheduled-piano-roll.blue");

fn document(codes: &[&str]) -> ProjectDocument {
    let bin: String = codes
        .iter()
        .enumerate()
        .map(|(index, code)| {
            format!(r#"<liveObject uniqueId="c{index}"><enabled>true</enabled><soundObject type="blue.soundObject.JavaScriptObject"><name>JS</name><timeBehavior>2</timeBehavior><javaScriptCode>{code}</javaScriptCode></soundObject></liveObject>"#)
        })
        .collect();
    let xml = FIXTURE.replace(
        "</blueData>",
        &format!(
            r#"<liveData><liveObjectBins columns="1" rows="{}"><bin>{bin}</bin></liveObjectBins></liveData></blueData>"#,
            codes.len()
        ),
    );
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "live.blue", "live");
    assert!(report.ok, "{report:?}");
    doc
}

fn prepare(doc: &ProjectDocument, options: &Options) -> Result<usize, String> {
    prepare_blue_live_trigger(doc, BlueLiveTrigger::Enabled, options).map(|b| b.notes.len())
}

fn granted() -> Options {
    Options {
        javascript: true,
        ..Options::default()
    }
}

#[test]
fn one_session_serves_a_granted_batch_and_nothing_runs_without_the_grant() {
    // The second cell reads what the first one defined.
    let doc = document(&[
        "var pitch = 440; score = 'i1 0 1 ' + pitch;",
        "score = 'i1 1 1 ' + pitch;",
    ]);
    assert_eq!(prepare(&doc, &granted()), Ok(2));
    let error = prepare(&doc, &Options::default()).unwrap_err();
    assert!(error.contains("needs JavaScript"), "{error}");
}

#[test]
fn scripts_are_bounded_by_the_time_limit_and_cancellation() {
    let doc = document(&["while (true) {}"]);
    let error = prepare(
        &doc,
        &Options {
            timeout: Duration::from_millis(50),
            ..granted()
        },
    )
    .unwrap_err();
    assert!(error.contains("timed out"), "{error}");

    let options = granted();
    let cancelled = options.cancelled.clone();
    let cancel = thread::spawn(move || {
        thread::sleep(Duration::from_millis(100));
        cancelled.store(true, Ordering::Release);
    });
    let started = Instant::now();
    let error = prepare(&doc, &options).unwrap_err();
    cancel.join().unwrap();
    assert!(error.contains("cancelled"), "{error}");
    assert!(started.elapsed() < Duration::from_secs(10));
}

/// One cell beside an On Load script that counts its own runs.
fn session_document(on_load: &str, cell: &str) -> ProjectDocument {
    let script = |attributes: &str, code: &str| {
        format!(
            r#"<soundObject type="blue.soundObject.JavaScriptObject"{attributes}><name>JS</name><timeBehavior>2</timeBehavior><javaScriptCode>{code}</javaScriptCode></soundObject>"#
        )
    };
    let xml = FIXTURE
        .replacen(
            "</soundLayer>",
            &format!(
                "{}</soundLayer>",
                script(r#" onLoadProcessable="true""#, on_load)
            ),
            1,
        )
        .replace(
            "</blueData>",
            &format!(
                r#"<liveData><liveObjectBins columns="1" rows="1"><bin><liveObject uniqueId="c0"><enabled>true</enabled>{}</liveObject></bin></liveObjectBins></liveData></blueData>"#,
                script("", cell)
            ),
        );
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "live.blue", "live");
    assert!(report.ok, "{report:?}");
    doc
}

#[test]
fn a_worker_keeps_one_session_until_it_dies_or_its_on_load_changes() {
    const LOAD: &str = "var loads = (typeof loads === 'number' ? loads : 0) + 1; var beat = 0;";
    const CELL: &str =
        "beat += 1; if (beat === 4) { while (true) {} } score = 'i1 0 1 ' + loads + ' ' + beat;";
    let worker = BlueLiveWorker::start().unwrap();
    let run = |doc: &ProjectDocument| {
        let options = Options {
            timeout: Duration::from_millis(200),
            ..granted()
        };
        let batch = worker
            .submit(Arc::new(doc.clone()), BlueLiveTrigger::Enabled, options)
            .unwrap()
            .recv()
            .unwrap()?;
        let number = |field: &BlueLiveField| match field {
            BlueLiveField::Number(n) => *n,
            BlueLiveField::Text(_) => panic!(),
        };
        Ok::<_, String>((
            number(&batch.notes[0].pfields[0]),
            number(&batch.notes[0].pfields[1]),
        ))
    };
    let doc = session_document(LOAD, CELL);
    for beat in 1..=3 {
        assert_eq!(run(&doc), Ok((1., f64::from(beat))));
    }
    // A killed script retires the session, so On Load starts over.
    assert!(run(&doc).unwrap_err().contains("timed out"));
    assert_eq!(run(&doc), Ok((1., 1.)));
    // So does different On Load code in the same document.
    let mut changed = doc.clone();
    let timeline = changed.keyed_score_timeline();
    let target = timeline[0].layers[0]
        .objects
        .last()
        .unwrap()
        .key
        .to_opaque_id();
    let patch = changed.sound_object_patch(
        target,
        SoundObjectEdit::SetContent {
            content: SoundObjectContent::Script {
                language: ScoreScriptLanguage::JavaScript,
                text: format!("{LOAD} beat = 10;"),
                on_load_processable: true,
            },
        },
    );
    changed
        .submit(ProjectOperation::SoundObject(patch))
        .unwrap();
    assert_eq!(run(&changed), Ok((1., 11.)));
    assert_eq!(run(&changed), Ok((1., 12.)));

    let failing = session_document("throw new Error('no setup')", CELL);
    let error = run(&failing).unwrap_err();
    assert!(
        error.contains("An On Load script failed") && error.contains("no setup"),
        "{error}"
    );
}

/// Script objects the old On Load walk could not count past.
#[test]
fn a_batch_without_scripts_does_not_walk_the_score() {
    let filler = r#"<soundObject type="blue.soundObject.Comment"><name>c</name></soundObject>"#;
    let xml = FIXTURE
        .replacen("</soundLayer>", &format!("{}</soundLayer>", filler.repeat(9000)), 1)
        .replace(
            "</blueData>",
            r#"<liveData><liveObjectBins columns="1" rows="1"><bin><liveObject uniqueId="c0"><enabled>true</enabled><soundObject type="blue.soundObject.GenericScore"><score>i1 0 1</score></soundObject></liveObject></bin></liveObjectBins></liveData></blueData>"#,
        );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "live.blue", "live").ok);
    assert_eq!(prepare(&doc, &Options::default()), Ok(1));
}

#[test]
fn a_cell_recovers_after_leaving_the_interpreter_unusable() {
    // Each first run leaves queued jobs or a full heap behind.
    for spoil in [
        "Promise.resolve().then(function () {});",
        "var hog = []; for (;;) { hog.push(new Array(100000).fill(1)); }",
    ] {
        // One document, so only the interpreter's state can end the session.
        let doc = Arc::new(document(&[spoil, "score = 'i1 0 1';"]));
        let worker = BlueLiveWorker::start().unwrap();
        let run = |cell: &str| {
            worker
                .submit(
                    doc.clone(),
                    BlueLiveTrigger::Selected(cell.into()),
                    granted(),
                )
                .unwrap()
                .recv()
                .unwrap()
                .map(|batch| batch.notes.len())
        };
        assert!(run("c0").is_err(), "{spoil}");
        assert_eq!(run("c1"), Ok(1), "{spoil}");
    }
}

#[test]
fn lexical_declarations_of_a_cell_are_local_to_each_batch() {
    // The p4 of each batch counts what persisted across batches.
    let cells = [
        "const step = 1; let n = 0; class Tone {} var beats; beats = (beats || 0) + step; score = 'i1 0 1 ' + beats; // done",
        "let score = 'i1 0 1 ' + (typeof seen === 'number' ? ++seen : (seen = 1));",
        "function next() { return 1; } this.total = (this.total || 0) + next(); const score = 'i1 0 1 ' + total",
        "'use strict'; const one = 1; globalThis.strict = (globalThis.strict || 0) + one; score = 'i1 0 1 ' + strict;",
    ];
    let doc = Arc::new(document(&cells));
    let worker = BlueLiveWorker::start().unwrap();
    for batch in 1..=3 {
        let notes = worker
            .submit(doc.clone(), BlueLiveTrigger::Enabled, granted())
            .unwrap()
            .recv()
            .unwrap()
            .unwrap()
            .notes;
        let counts: Vec<_> = notes.iter().map(|note| note.pfields[0].clone()).collect();
        assert_eq!(
            counts,
            vec![BlueLiveField::Number(f64::from(batch)); cells.len()]
        );
    }
    // Unfinished code stays an error.
    for code in [
        "score = 'i1 0 1'; /* open",
        "score = 'i1 0 1'; if (score)",
        "score = `i1 0 1",
    ] {
        assert!(prepare(&document(&[code]), &granted()).is_err(), "{code}");
    }
}

#[test]
#[ignore = "requires BLUE_JAVA_JAR"]
fn a_lasting_java_helper_ignores_an_earlier_batch_cancelled_late() {
    let code = r#"(defonce batches (atom 0)) (def score (str "i1 0 1 " (swap! batches inc)))"#;
    let xml = FIXTURE.replace(
        "</blueData>",
        &format!(
            r#"<liveData><liveObjectBins columns="1" rows="1"><bin><liveObject uniqueId="c0"><enabled>true</enabled><soundObject type="blue.clojure.soundObject.ClojureObject"><name>C</name><timeBehavior>2</timeBehavior><clojureCode>{code}</clojureCode></soundObject></liveObject></bin></liveObjectBins></liveData></blueData>"#
        ),
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "live.blue", "live").ok);
    let doc = Arc::new(doc);
    let directory = std::env::current_dir().unwrap();
    let java = blue_host::JavaConfig {
        jar: std::env::var_os("BLUE_JAVA_JAR")
            .expect("Set BLUE_JAVA_JAR to the standalone helper JAR")
            .into(),
        project_dir: directory,
        user_python_lib: None,
        timeout: Duration::from_secs(60),
        clojure_dependencies: Vec::new(),
    };
    let worker = BlueLiveWorker::start().unwrap();
    let run = || {
        let options = Options {
            java: Some(java.clone()),
            ..Options::default()
        };
        let cancelled = options.cancelled.clone();
        let batch = worker
            .submit(doc.clone(), BlueLiveTrigger::Enabled, options)
            .unwrap()
            .recv()
            .unwrap()
            .unwrap();
        (batch.notes[0].pfields[0].clone(), cancelled)
    };
    let (first, cancelled) = run();
    assert_eq!(first, BlueLiveField::Number(1.));
    cancelled.store(true, Ordering::Release);
    assert_eq!(run().0, BlueLiveField::Number(2.));
    assert_eq!(run().0, BlueLiveField::Number(3.));
}
