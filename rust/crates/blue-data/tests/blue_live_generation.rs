//! Generated and scripted Blue Live cells, script grants and batch limits.
use blue_data::project::{
    BlueLiveBatch, BlueLiveField, BlueLiveRun, BlueLiveRuntimes, BlueLiveTrigger, CompileError,
    HostReply, HostRequest, ProjectDocument,
};

const FIXTURE: &str = include_str!("../../../fixtures/scheduled-piano-roll.blue");
const ALL: BlueLiveRuntimes = BlueLiveRuntimes {
    javascript: true,
    java: true,
    external: true,
};
const NONE: BlueLiveRuntimes = BlueLiveRuntimes {
    javascript: false,
    java: false,
    external: false,
};
const PYTHON_PROCESSOR: &str = r#"<noteProcessorChain><noteProcessor type="blue.noteProcessor.PythonProcessor"><code>pass</code></noteProcessor></noteProcessorChain>"#;

fn object(kind: &str, body: &str) -> String {
    format!(
        r#"<soundObject type="blue.soundObject.{kind}"><name>{kind}</name>{body}</soundObject>"#
    )
}

fn score(text: &str) -> String {
    object("GenericScore", &format!("<score>{text}</score>"))
}

// Time behavior 2 is None, which keeps the generated times.
fn javascript(code: &str) -> String {
    object(
        "JavaScriptObject",
        &format!("<timeBehavior>2</timeBehavior><javaScriptCode>{code}</javaScriptCode>"),
    )
}

fn poly(children: &str) -> String {
    object(
        "PolyObject",
        &format!("<soundLayer>{children}</soundLayer>"),
    )
}

/// A project whose enabled cells, in trigger order, hold these objects.
fn document(cells: &[String], library: &str, score_objects: &str) -> ProjectDocument {
    document_from(FIXTURE, cells, library, score_objects)
}

fn document_from(
    project: &str,
    cells: &[String],
    library: &str,
    score_objects: &str,
) -> ProjectDocument {
    let bin: String = cells
        .iter()
        .enumerate()
        .map(|(index, sound)| {
            format!(
                r#"<liveObject uniqueId="c{index}"><enabled>true</enabled>{sound}</liveObject>"#
            )
        })
        .collect();
    let mut xml = project.replace(
        "</blueData>",
        &format!(
            r#"<soundObjectLibrary>{library}</soundObjectLibrary><liveData><tempo>120</tempo><liveObjectBins columns="1" rows="{}"><bin>{bin}</bin></liveObjectBins></liveData></blueData>"#,
            cells.len()
        ),
    );
    if !score_objects.is_empty() {
        xml = xml.replacen("</soundLayer>", &format!("{score_objects}</soundLayer>"), 1);
    }
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "live.blue", "live");
    assert!(report.ok, "{report:?}");
    doc
}

/// Prepare with a host that answers every script with `reply` and records it.
fn prepare(
    doc: &ProjectDocument,
    runtimes: BlueLiveRuntimes,
    reply: &str,
) -> (Result<BlueLiveBatch, CompileError>, Vec<String>) {
    let run = BlueLiveRun {
        runtimes,
        on_load: true,
        ..Default::default()
    };
    prepare_run(doc, &run, reply)
}

fn prepare_run(
    doc: &ProjectDocument,
    run: &BlueLiveRun,
    reply: &str,
) -> (Result<BlueLiveBatch, CompileError>, Vec<String>) {
    let mut calls = Vec::new();
    let mut host = |request| {
        Ok(match request {
            HostRequest::Script {
                language,
                phase,
                code,
                ..
            } => {
                calls.push(format!("{language} {phase} {code}"));
                if code == "cancel" {
                    run.cancelled
                        .store(true, std::sync::atomic::Ordering::Release);
                }
                if code == "fail" {
                    return Err("boom".to_string());
                }
                HostReply::Text { text: reply.into() }
            }
            HostRequest::PythonProcessor { notes, .. } => {
                calls.push("processor".into());
                HostReply::Notes { notes }
            }
            HostRequest::Audio { .. } => {
                calls.push("audio".into());
                return Err("no audio".into());
            }
        })
    };
    let result = doc.prepare_blue_live_trigger_with_host(BlueLiveTrigger::Enabled, run, &mut host);
    (result, calls)
}

#[test]
fn ungranted_runtimes_refuse_the_batch_before_any_host_call() {
    let instance = object(
        "Instance",
        r#"<soundObjectReference soundObjectLibraryID="7"/>"#,
    );
    let library = javascript("nested").replacen("type=", "objRefId=\"7\" type=", 1);
    let processed = object(
        "GenericScore",
        &format!("<score>i1 0 1</score>{PYTHON_PROCESSOR}"),
    );
    let clojure = r#"<soundObject type="blue.clojure.soundObject.ClojureObject"><name>Clojure</name><clojureCode>x</clojureCode></soundObject>"#;
    // The JavaScript grant never covers the Java helper, and the reverse.
    let javascript_only = BlueLiveRuntimes {
        javascript: true,
        java: false,
        external: false,
    };
    let java_only = BlueLiveRuntimes {
        javascript: false,
        java: true,
        external: false,
    };
    for (cell, runtimes, needs) in [
        (javascript("direct"), NONE, "JavaScript"),
        (javascript("direct"), java_only, "JavaScript"),
        (poly(&javascript("nested")), java_only, "JavaScript"),
        (instance, java_only, "JavaScript"),
        (processed.clone(), javascript_only, "Python"),
        (poly(&processed), javascript_only, "Python"),
        (clojure.to_string(), javascript_only, "Clojure"),
    ] {
        // A runnable script first: it must not start either.
        let doc = document(&[score("i1 0 1"), cell], &library, "");
        let (result, calls) = prepare(&doc, runtimes, "i1 0 1");
        let message = result.unwrap_err().message;
        assert!(message.contains(&format!("needs {needs}")), "{message}");
        assert!(message.contains("(c1)"), "{message}");
        assert!(calls.is_empty(), "{calls:?}");
    }
    let doc = document(&[javascript("first"), poly(&processed)], "", "");
    assert!(prepare(&doc, javascript_only, "i1 0 1").1.is_empty());
    assert!(
        doc.prepare_blue_live_trigger(BlueLiveTrigger::Enabled)
            .is_err()
    );
}

#[test]
fn on_load_scripts_follow_the_score_path_under_the_same_grants() {
    let marked = |kind: &str, field: &str| {
        format!(
            r#"<soundObject type="blue.soundObject.{kind}" onLoadProcessable="true"><name>Load</name><{field}>load</{field}></soundObject>"#
        )
    };
    let doc = document(
        &[javascript("cell")],
        "",
        &marked("PythonObject", "pythonCode"),
    );
    let javascript_only = BlueLiveRuntimes {
        javascript: true,
        java: false,
        external: false,
    };
    let (result, calls) = prepare(&doc, javascript_only, "i1 0 1");
    assert!(
        result
            .unwrap_err()
            .message
            .contains("On Load script needs Python")
    );
    assert!(calls.is_empty());
    let (result, calls) = prepare(&doc, ALL, "i1 0 1");
    assert_eq!(result.unwrap().notes.len(), 1);
    assert_eq!(calls, ["python onLoad load", "javascript score cell"]);
    // A batch without scripts runs nothing, On Load included.
    let doc = document(
        &[score("i1 0 1")],
        "",
        &marked("PythonObject", "pythonCode"),
    );
    let (result, calls) = prepare(&doc, NONE, "");
    assert_eq!(result.unwrap().notes.len(), 1);
    assert!(calls.is_empty());
}

#[test]
fn granted_scripts_join_the_batch_in_order_or_reject_all_of_it() {
    let doc = document(&[score("i1 0 1 100"), poly(&javascript("make"))], "", "");
    let (result, calls) = prepare(&doc, ALL, "i2 1 -2 200");
    let notes = result.unwrap().notes;
    assert_eq!(calls, ["javascript score make"]);
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[1].instrument, BlueLiveField::Number(2.));
    // Tempo 120 halves both times and the tie survives.
    assert_eq!(notes[1].onset_seconds, 0.5);
    assert_eq!(notes[1].duration_seconds, -1.);

    let doc = document(&[score("i1 0 1"), javascript("fail")], "", "");
    let message = prepare(&doc, ALL, "").0.unwrap_err().message;
    assert!(
        message.contains("boom") && message.contains("(c1)"),
        "{message}"
    );
}

#[test]
fn objects_without_a_live_runtime_are_refused_by_name_without_a_host_call() {
    let external = object("External", "<text>x</text><commandLine>sh</commandLine>");
    let embedded = object("CSDSoundObject", "<csdText>inert</csdText>");
    let audio = object("AudioFile", "<soundFileName>a.wav</soundFileName>");
    let machine = {
        use blue_data::project::{BlueLiveEdit, BlueLiveSlot, BlueLiveSoundType, ProjectOperation};
        let mut doc = document(&[score("i1 0 1")], "", "");
        let patch = doc.blue_live_patch(BlueLiveEdit::CreateSoundObject {
            slot: BlueLiveSlot { column: 0, row: 0 },
            object_type: BlueLiveSoundType::Machine,
            expected_id: Some("c0".into()),
        });
        doc.submit(ProjectOperation::BlueLive(patch)).unwrap();
        let id = doc.blue_live().unwrap().cells[0].id.clone();
        doc.blue_live_object_xml(&id).unwrap()
    };
    for (cell, reason) in [
        (audio, "audio files"),
        (poly(&embedded), "CSDSoundObject"),
        (machine.clone(), "Machine"),
        (poly(&machine), "Machine"),
    ] {
        let doc = document(&[javascript("first"), cell], "", "");
        let (result, calls) = prepare(&doc, ALL, "i1 0 1");
        let message = result.unwrap_err().message;
        assert!(message.contains(reason), "{message}");
        assert!(message.contains("(c1)"), "{message}");
        assert!(calls.is_empty(), "{calls:?}");
    }
    // External objects require an explicit external grant (never covered by JS/Java).
    let js_and_java = BlueLiveRuntimes {
        javascript: true,
        java: true,
        external: false,
    };
    for cell in [external.clone(), poly(&external)] {
        let doc = document(&[javascript("first"), cell], "", "");
        let (result, calls) = prepare(&doc, js_and_java, "i1 0 1");
        let message = result.unwrap_err().message;
        assert!(message.contains("External commands"), "{message}");
        assert!(message.contains("(c1)"), "{message}");
        assert!(calls.is_empty(), "{calls:?}");
        let (allowed, calls) = prepare(&doc, ALL, "i1 0 1");
        assert_eq!(allowed.unwrap().notes.len(), 2);
        assert!(calls.iter().any(|c| c.starts_with("external ")));
    }
    // A muted layer is not generated, so it asks for nothing.
    let muted = object(
        "PolyObject",
        &format!(
            r#"<soundLayer muted="true">{external}{embedded}{}</soundLayer><soundLayer>{}</soundLayer>"#,
            javascript("muted"),
            score("i1 0 1")
        ),
    );
    let (result, calls) = prepare(&document(&[muted], "", ""), NONE, "");
    assert_eq!(result.unwrap().notes.len(), 1);
    assert!(calls.is_empty());
}

#[test]
fn batch_note_field_and_instrument_limits_name_the_cell() {
    let many = |count| score(&"i1 0 1\n".repeat(count));
    let doc = document(&[many(60), many(4)], "", "");
    assert_eq!(prepare(&doc, NONE, "").0.unwrap().notes.len(), 64);
    let fields = |count| score(&format!("i1 0 1{}", " 2".repeat(count)));
    let doc = document(&[fields(64)], "", "");
    assert_eq!(
        prepare(&doc, NONE, "").0.unwrap().notes[0].pfields.len(),
        64
    );
    let text = |bytes| score(&format!("i1 0 1 \"{}\"", "a".repeat(bytes)));
    assert!(
        prepare(&document(&[text(1024)], "", ""), NONE, "")
            .0
            .is_ok()
    );

    for (cell, reason) in [
        (many(5), "exceeds 64 notes"),
        (fields(65), "more than 67 p-fields"),
        (text(1025), "p4 must be"),
        (score("i1 0 1 $AMP."), "p4 must be"),
        (score("i-1 0 1"), "p1 must"),
        (score("i1 -1 1"), "before the trigger"),
    ] {
        let doc = document(&[many(60), cell], "", "");
        let message = doc
            .prepare_blue_live_trigger(BlueLiveTrigger::Enabled)
            .unwrap_err()
            .message;
        assert!(message.contains(reason), "{reason}: {message}");
        assert!(message.contains("(c1)"), "{message}");
    }
}

#[test]
fn nested_times_in_seconds_follow_the_project_tempo() {
    let child = object(
        "GenericScore",
        r#"<startTime type="SECONDS"><totalSeconds>2</totalSeconds></startTime><subjectiveDuration type="SECONDS"><totalSeconds>1</totalSeconds></subjectiveDuration><timeBehavior>0</timeBehavior><score>i1 0 1</score>"#,
    );
    let xml = FIXTURE.replacen(
        "<score>",
        r#"<score><timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="120"/></tempoMap></timeContext>"#,
        1,
    );
    let xml = xml.replace(
        "</blueData>",
        &format!(
            r#"<liveData><tempo>60</tempo><liveObjectBins columns="1" rows="1"><bin><liveObject uniqueId="c0">{}</liveObject></bin></liveObjectBins></liveData></blueData>"#,
            poly(&child)
        ),
    );
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(&xml, "live.blue", "live").ok);
    let notes = doc
        .prepare_blue_live_trigger(BlueLiveTrigger::Selected("c0".into()))
        .unwrap()
        .notes;
    // Two seconds are four beats here, and one second is two.
    assert_eq!(notes[0].onset_seconds, 4.);
    assert_eq!(notes[0].duration_seconds, 2.);
}

const RANDOM_PROCESSOR: &str = r#"<noteProcessorChain><noteProcessor type="blue.noteProcessor.RandomAddProcessor"><pfield>4</pfield><min>0</min><max>100</max><seedUsed>false</seedUsed><seed>1</seed></noteProcessor></noteProcessorChain>"#;

fn pfields(batch: &BlueLiveBatch) -> Vec<BlueLiveField> {
    batch
        .notes
        .iter()
        .flat_map(|note| note.pfields.clone())
        .collect()
}

#[test]
fn unseeded_random_draws_follow_the_seed_of_the_batch() {
    // An unseeded JMask whose p4 is uniformly random.
    let parameter = |name: &str, generator: &str| {
        format!(r#"<parameter name="{name}" visible="true">{generator}</parameter>"#)
    };
    let constant =
        |value: &str| format!(r#"<generator type="Constant"><value>{value}</value></generator>"#);
    let jmask = object(
        "JMask",
        &format!(
            "<timeBehavior>2</timeBehavior><seedUsed>false</seedUsed><seed>0</seed><field>{}{}{}{}</field>",
            parameter("Instrument ID", &constant("1")),
            parameter("Start", &constant("1")),
            parameter("Duration", &constant("1")),
            parameter(
                "p4",
                r#"<generator type="Random"><min>0</min><max>1</max></generator>"#
            ),
        ),
    );
    let processed = object(
        "GenericScore",
        &format!("<score>i1 0 1 0\ni1 1 1 0</score>{RANDOM_PROCESSOR}"),
    );
    for cell in [processed, jmask] {
        let doc = document(&[cell], "", "");
        let seeded = |seed| {
            let run = BlueLiveRun {
                seed: Some(seed),
                ..Default::default()
            };
            prepare_run(&doc, &run, "").0.map(|batch| pfields(&batch))
        };
        assert_eq!(seeded(7).unwrap(), seeded(7).unwrap());
        assert_ne!(seeded(7).unwrap(), seeded(8).unwrap());
        let message = doc
            .prepare_blue_live_trigger(BlueLiveTrigger::Enabled)
            .unwrap_err()
            .message;
        assert!(message.contains("requires"), "{message}");
    }
}

#[test]
fn arrangement_processors_do_not_block_scripted_cells() {
    let marked = r#"<soundObject type="blue.soundObject.JavaScriptObject" onLoadProcessable="true"><name>Load</name><javaScriptCode>load</javaScriptCode></soundObject>"#;
    let javascript_only = BlueLiveRuntimes {
        javascript: true,
        java: false,
        external: false,
    };
    for chain in [PYTHON_PROCESSOR, RANDOM_PROCESSOR] {
        for on_load in ["", marked] {
            // The Score's own chain follows its layer groups.
            let at = FIXTURE.rfind("</score>").unwrap();
            let project = format!("{}{chain}{}", &FIXTURE[..at], &FIXTURE[at..]);
            let doc = document_from(&project, &[javascript("cell")], "", on_load);
            let (result, calls) = prepare(&doc, javascript_only, "i1 0 1");
            assert_eq!(result.unwrap().notes.len(), 1, "{chain}{on_load}");
            assert_eq!(calls.len(), 1 + usize::from(!on_load.is_empty()));
        }
    }
}

#[test]
fn a_script_session_runs_on_load_once_and_a_failure_names_it() {
    let marked = |code: &str| {
        format!(
            r#"<soundObject type="blue.soundObject.JavaScriptObject" onLoadProcessable="true"><name>Load</name><javaScriptCode>{code}</javaScriptCode></soundObject>"#
        )
    };
    let doc = document(&[javascript("cell")], "", &marked("load"));
    let loaded = doc.blue_live_on_load().unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!((&*loaded[0].0, &*loaded[0].1), ("javascript", "load"));
    let run = BlueLiveRun {
        runtimes: ALL,
        ..Default::default()
    };
    assert_eq!(
        prepare_run(&doc, &run, "i1 0 1").1,
        ["javascript score cell"]
    );
    let doc = document(&[javascript("cell")], "", &marked("fail"));
    let message = prepare(&doc, ALL, "i1 0 1").0.unwrap_err().message;
    assert_eq!(message, "An On Load script failed: javascript onLoad: boom");
}

#[test]
fn cancellation_stops_a_batch_between_cells() {
    let doc = document(&[javascript("cancel"), javascript("next")], "", "");
    let run = BlueLiveRun {
        runtimes: ALL,
        ..Default::default()
    };
    let (result, calls) = prepare_run(&doc, &run, "i1 0 1");
    assert!(result.unwrap_err().message.contains("cancelled"));
    assert_eq!(calls, ["javascript score cancel"]);
}

#[test]
fn external_tunings_and_a_failing_cell_are_named_exactly() {
    let tuned = object(
        "GenericScore",
        r#"<score>i1 0 1 8.00</score><noteProcessorChain><noteProcessor type="blue.noteProcessor.TuningProcessor"><pfield>4</pfield><scale>a.scl</scale></noteProcessor></noteProcessorChain>"#,
    );
    let doc = document(&[score("i1 0 1"), score("i0 0 1")], "", "");
    assert_eq!(
        doc.prepare_blue_live_trigger(BlueLiveTrigger::Enabled)
            .unwrap_err()
            .message,
        r#"Live cell "GenericScore" (c1): Expected an i event with a nonzero numeric instrument, start, duration and supported p-fields on line 1."#
    );
    let message = document(&[tuned], "", "")
        .prepare_blue_live_trigger(BlueLiveTrigger::Enabled)
        .unwrap_err()
        .message;
    assert!(message.contains("external Scala tuning files"), "{message}");
}

fn literal_machine(notes: &str) -> String {
    object(
        "Machine",
        &format!(
            r#"<startTime>2</startTime><subjectiveDuration>12</subjectiveDuration><timeBehavior>1</timeBehavior>
        <outputMode>SCORE</outputMode>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>Unused</name></instrument>
        <scoreGeneration mode="CSOUND_SCORE" languageType="EXTERNAL">
        <code>inactive</code><noteText>{notes}</noteText><commandLine>inactive</commandLine>
        </scoreGeneration><comment/>"#
        ),
    )
}

#[test]
fn literal_machine_uses_live_time_and_never_calls_a_host() {
    let marked = r#"<soundObject type="blue.soundObject.JavaScriptObject" onLoadProcessable="true"><name>Load</name><javaScriptCode>load</javaScriptCode></soundObject>"#;
    let doc = document(
        &[score("i1 0 1"), literal_machine("i1.25 1 2 330 0.1")],
        "",
        marked,
    );
    let xml = doc.project().unwrap().save_xml();
    let selected = BlueLiveTrigger::Selected("c1".into());
    assert!(doc.blue_live_script_needs(&selected).is_empty());
    let batch = doc.prepare_blue_live_trigger(selected).unwrap();
    assert_eq!(batch.notes.len(), 1);
    let note = &batch.notes[0];
    assert_eq!(note.instrument, BlueLiveField::Number(1.25));
    assert_eq!((note.onset_seconds, note.duration_seconds), (1.5, 1.));
    let (result, calls) = prepare(&doc, ALL, "");
    assert!(calls.is_empty());
    let enabled = result.unwrap();
    assert_eq!(enabled.notes.len(), 2);
    assert_eq!(enabled.notes[1], *note);
    assert_eq!(enabled.revision, doc.revision());
    assert_eq!(doc.project().unwrap().save_xml(), xml);

    let mut restored = ProjectDocument::default();
    assert!(restored.load_xml(&xml, "live.blue", "live").ok);
    assert_eq!(
        restored
            .prepare_blue_live_trigger(BlueLiveTrigger::Enabled)
            .unwrap()
            .notes,
        enabled.notes
    );
}

#[test]
fn literal_machine_rejects_invalid_batches_without_script_or_private_voice_access() {
    let machine = literal_machine("i1 0 1 440 0.1");
    for cell in [
        machine.replace(">SCORE<", ">AUDIO<"),
        machine.replace(">SCORE<", ">BOTH<"),
        machine.replace("CSOUND_SCORE", "SCRIPT"),
        poly(&machine),
        machine.replace(
            "</name><startTime>",
            &format!("</name>{PYTHON_PROCESSOR}<startTime>"),
        ),
        literal_machine("i&lt;MACHINE_ID&gt; 0 1"),
        literal_machine("i2.25 0 1"),
        literal_machine("i0 0 1"),
        literal_machine(&"i1 0 1\n".repeat(64)),
    ] {
        let doc = document(&[score("i1 0 1"), cell], "", "");
        let (result, calls) = prepare(&doc, ALL, "");
        let message = result.unwrap_err().message;
        assert!(message.contains("(c1)"), "{message}");
        assert!(calls.is_empty(), "{calls:?}");
    }

    for cells in [
        [javascript("first"), machine.clone()],
        [machine, javascript("last")],
    ] {
        let doc = document(&cells, "", "");
        assert!(
            doc.blue_live_script_needs(&BlueLiveTrigger::Enabled)
                .is_empty()
        );
        assert!(!doc.blue_live_is_scripted(&BlueLiveTrigger::Enabled));
        for grants in [NONE, ALL] {
            let (result, calls) = prepare(&doc, grants, "i1 0 1");
            assert!(result.unwrap_err().message.contains("cannot share"));
            assert!(calls.is_empty());
        }
    }
}

#[test]
fn live_media_refusal_precedes_script_grants_in_either_order() {
    let audio = object("AudioFile", "<soundFileName>a.wav</soundFileName>");
    for cells in [
        [javascript("first"), audio.clone()],
        [poly(&audio), javascript("second")],
    ] {
        let doc = document(&cells, "", "");
        assert!(
            doc.blue_live_script_needs(&BlueLiveTrigger::Enabled)
                .is_empty()
        );
        for grants in [NONE, ALL] {
            let (result, calls) = prepare(&doc, grants, "i1 0 1");
            assert!(calls.is_empty());
            assert!(result.unwrap_err().message.contains("audio files"));
        }
    }
    let doc = document(&[audio, score("i1 0 1")], "", "");
    let select = |id: &str| doc.prepare_blue_live_trigger(BlueLiveTrigger::Selected(id.into()));
    assert!(select("c0").unwrap_err().message.contains("audio files"));
    assert_eq!(select("c1").unwrap().notes.len(), 1);
}

#[test]
fn live_media_refusal_precedes_machine_script_conflicts_in_every_order() {
    let js = javascript("first");
    let machine = literal_machine("i1 0 1 440 0.1");
    let audio = object("AudioFile", "<soundFileName>a.wav</soundFileName>");
    for pair in [[js.clone(), machine.clone()], [machine, js]] {
        for index in 0..=2 {
            let mut cells = pair.to_vec();
            cells.insert(index, audio.clone());
            let doc = document(&cells, "", "");
            assert!(
                doc.blue_live_script_needs(&BlueLiveTrigger::Enabled)
                    .is_empty()
            );
            for grants in [NONE, ALL] {
                let (result, calls) = prepare(&doc, grants, "i1 0 1");
                assert!(calls.is_empty(), "{calls:?}");
                let message = result.unwrap_err().message;
                assert!(message.contains(&format!("(c{index})")), "{message}");
                assert!(message.contains("audio files as SoundObjects"), "{message}");
                assert!(message.contains("audio bin in Clips"), "{message}");
            }
        }
    }
}

#[test]
fn literal_machine_preserves_quoted_fields_and_checks_processed_targets() {
    let target = |p1: &str, to: &str| {
        let chain = format!(
            r#"<noteProcessorChain><noteProcessor type="blue.noteProcessor.EqualsProcessor"><pfield>1</pfield><value>{to}</value></noteProcessor></noteProcessorChain>"#
        );
        literal_machine(&format!(r#"i{p1} 0 1 "hello world" "semi; // literal""#))
            .replace("<outputMode>", &format!("{chain}<outputMode>"))
    };
    let project = |id: &str, body: &str| {
        FIXTURE.replace("</arrangement>", &format!(r#"<instrumentAssignment arrangementId="{id}" isEnabled="true">
        <instrument type="blue.orchestra.GenericInstrument" enabled="true"><name>Other</name><instrumentText>{body}</instrumentText></instrument>
        </instrumentAssignment></arrangement>"#))
    };
    for (id, body, p1, to, accepted) in [
        ("2", "", "1", "2.25", false),
        ("2", "a1 init 0", "1", "2.25", true),
        ("32767", "a1 init 0", "1", "32767.25", true),
        ("32768", "a1 init 0", "1", "32768", false),
        ("2", "a1 init 0", "\"Lead\"", "1", false),
        ("2", "a1 init 0", "-1", "1", false),
    ] {
        let doc = document_from(&project(id, body), &[target(p1, to)], "", "");
        let result = doc.prepare_blue_live_trigger(BlueLiveTrigger::Enabled);
        assert_eq!(result.is_ok(), accepted, "{p1} to {to}: {result:?}");
        if let Ok(batch) = result {
            assert_eq!(
                batch.notes[0].instrument,
                BlueLiveField::Number(to.parse().unwrap())
            );
            assert_eq!(
                batch.notes[0].pfields,
                [
                    BlueLiveField::Text("hello world".into()),
                    BlueLiveField::Text("semi; // literal".into()),
                ]
            );
        }
    }
}

#[test]
fn unsupported_machine_siblings_suppress_grant_requests_in_either_order() {
    let machine = literal_machine("i1 0 1");
    let external = object(
        "External",
        "<text>x</text><commandLine>inactive</commandLine>",
    );
    for invalid in [
        poly(&machine),
        machine.replace(">SCORE<", ">AUDIO<"),
        machine.replace("CSOUND_SCORE", "SCRIPT"),
    ] {
        for valid in [javascript("first"), external.clone()] {
            for cells in [[valid.clone(), invalid.clone()], [invalid.clone(), valid]] {
                let doc = document(&cells, "", "");
                assert!(
                    doc.blue_live_script_needs(&BlueLiveTrigger::Enabled)
                        .is_empty()
                );
                for grants in [NONE, ALL] {
                    let (result, calls) = prepare(&doc, grants, "i1 0 1");
                    assert!(
                        result
                            .unwrap_err()
                            .message
                            .contains("cannot trigger this Machine")
                    );
                    assert!(calls.is_empty());
                }
            }
        }
    }
}
