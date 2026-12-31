//! Which stored scripts a permission covers, and which an operation would run.
use blue_data::project::{BlueLiveTrigger, ProjectDocument, ScriptKind, ScriptNeeds};

const MACHINE: &str = r#"<soundObject type="Machine"><outputMode>AUDIO</outputMode><name>Machine</name>
  <instrument type="blue.orchestra.BlueSynthBuilder"><name>Private</name><instrumentText/><graphicInterface/></instrument>
  <scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON"><code>kept-machine</code><noteText/><commandLine/></scoreGeneration>
  <comment/></soundObject>"#;

/// Every place a project keeps a script, each with its own code.
fn project() -> String {
    let processor = |code: &str| {
        format!(
            r#"<noteProcessorChain><noteProcessor type="blue.noteProcessor.PythonProcessor"><code>{code}</code></noteProcessor></noteProcessorChain>"#
        )
    };
    let python = |name: &str, code: &str, extra: &str| {
        format!(
            r#"<soundObject type="blue.soundObject.PythonObject"{extra}><name>{name}</name><pythonCode>{code}</pythonCode></soundObject>"#
        )
    };
    let javascript = |code: &str| {
        format!(
            r#"<soundObject type="blue.soundObject.JavaScriptObject"><name>JS</name><javaScriptCode>{code}</javaScriptCode></soundObject>"#
        )
    };
    let clojure = r#"<soundObject type="blue.clojure.soundObject.ClojureObject"><name>Clj</name><clojureCode>library-clojure</clojureCode></soundObject>"#;
    let instrument = |kind: &str, code: &str| {
        format!(
            r#"<instrument type="blue.orchestra.{kind}" enabled="true"><name>Scripted</name><instrumentText>{code}</instrumentText></instrument>"#
        )
    };
    format!(
        r##"<blueData version="2.10.1">
<arrangement><instrumentAssignment arrangementId="1" isEnabled="false">{}</instrumentAssignment></arrangement>
<noteProcessorChainMap><npc name="kept">{}</npc></noteProcessorChainMap>
<score>
  <polyObject type="blue.soundObject.PolyObject"><soundLayer muted="true">{}
    <soundObject type="blue.soundObject.PolyObject"><name>Nested</name><soundLayer>{}</soundLayer></soundObject>
    <soundObject type="FrozenSoundObject"><name>Frozen</name><frozenWaveFileName>f.wav</frozenWaveFileName>{}</soundObject>
    {MACHINE}{}</soundLayer>{}</polyObject>
  <trackLayerGroup name="Tracks" uniqueId="g"><tracks><track name="T" uniqueId="t">{}{}</track></tracks></trackLayerGroup>
  <patternsLayerGroup name="Patterns"><patternLayers><patternLayer name="row" muted="false" solo="false">{}<patternData>1</patternData></patternLayer></patternLayers>{}</patternsLayerGroup>
  {}
</score>
<soundObjectLibrary>{clojure}</soundObjectLibrary>
<liveData><liveObjectBins columns="1" rows="1"><bin><liveObject uniqueId="cell"><enabled>true</enabled>{}</liveObject></bin></liveObjectBins></liveData>
<clips version="1" launchQuantization="1 bar" launchMode="triggerFromStart"><scene id="s" name="S" color="#abcdef">
  <clip id="c" groupId="g" trackId="t" mode="loop">{}</clip></scene></clips>
</blueData>"##,
        instrument("PythonInstrument", "disabled-instrument"),
        processor("preset-processor"),
        python("Muted", "muted-object", ""),
        javascript("nested-javascript"),
        python("Original", "frozen-original", ""),
        python("Load", "on-load", r#" onLoadProcessable="true""#),
        processor("root-processor"),
        instrument("JavaScriptInstrument", "track-instrument"),
        processor("track-processor"),
        python("Row", "pattern-row", ""),
        processor("pattern-processor"),
        processor("score-processor"),
        javascript("live-cell"),
        python("Clip", "clip-object", ""),
    )
}

const CODES: [&str; 16] = [
    "disabled-instrument",
    "preset-processor",
    "muted-object",
    "nested-javascript",
    "frozen-original",
    "kept-machine",
    "on-load",
    "root-processor",
    "track-instrument",
    "track-processor",
    "pattern-row",
    "pattern-processor",
    "score-processor",
    "library-clojure",
    "live-cell",
    "clip-object",
];

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "scripts.blue", "scripts");
    assert!(report.ok, "{:?}", report.diagnostics);
    document
}

fn sources(document: &ProjectDocument) -> [Vec<u8>; 3] {
    ScriptKind::ALL.map(|kind| document.script_source(kind))
}

#[test]
fn historical_rhino_types_preserve_the_same_javascript_permission_scope() {
    let current = project();
    let historical = current
        .replace(
            "blue.orchestra.JavaScriptInstrument",
            "blue.orchestra.RhinoInstrument",
        )
        .replace(
            "blue.soundObject.JavaScriptObject",
            "blue.soundObject.RhinoObject",
        );
    assert_eq!(historical.matches("Rhino").count(), 3);
    let expected = load(&current);
    let migrated = load(&historical);
    let xml = |d: &ProjectDocument| d.project().unwrap().checked_save_xml().unwrap();
    assert_eq!(xml(&migrated), xml(&expected));
    assert_eq!(sources(&migrated), sources(&expected));
    assert_eq!(migrated.stored_scripts(), expected.stored_scripts());
    assert!(migrated.stored_scripts().javascript.is_some());
    assert_eq!(
        migrated.render_script_needs(false),
        expected.render_script_needs(false)
    );
    assert_eq!(xml(&load(&xml(&migrated))), xml(&expected));
}

#[test]
fn a_change_to_a_script_anywhere_changes_the_source_of_its_kind_only() {
    let xml = project();
    let before = sources(&load(&xml));
    assert_eq!(before, sources(&load(&xml)));
    for code in CODES {
        assert_eq!(xml.matches(&format!(">{code}<")).count(), 1, "{code}");
        let after = sources(&load(&xml.replace(&format!(">{code}<"), ">changed<")));
        let javascript = ["nested-javascript", "track-instrument", "live-cell"].contains(&code);
        assert_eq!(after[0] != before[0], javascript, "{code}");
        assert_eq!(after[1] != before[1], !javascript, "{code}");
    }
    // The same code in another place, or run on load, is another set.
    let unmarked = load(&xml.replace(r#" onLoadProcessable="true""#, ""));
    assert_ne!(sources(&unmarked)[1], before[1]);
}

#[test]
fn a_changed_machine_command_line_changes_the_source() {
    let xml = project();
    let changed = xml.replace("<commandLine/>", "<commandLine>python -u</commandLine>");
    assert_ne!(xml, changed);
    let (before, after) = (sources(&load(&xml)), sources(&load(&changed)));
    assert_eq!(after[0], before[0]);
    assert_ne!(after[1], before[1]);
}

#[test]
fn a_render_names_only_what_it_would_run() {
    let empty = load(r#"<blueData version="2.10.1"><score/></blueData>"#);
    assert_eq!(empty.stored_scripts(), ScriptNeeds::default());
    assert_eq!(empty.render_script_needs(false), ScriptNeeds::default());

    let xml = project();
    let document = load(&xml);
    let stored = document.stored_scripts();
    assert!(stored.java.is_some() && stored.javascript.is_some());

    // A disabled instrument, a muted layer and a library entry are stored but
    // do not run.
    let quiet = load(
        r#"<blueData version="2.10.1">
<arrangement><instrumentAssignment arrangementId="1" isEnabled="false"><instrument type="blue.orchestra.PythonInstrument" enabled="true"><name>Off</name><instrumentText>x</instrumentText></instrument></instrumentAssignment></arrangement>
<score><polyObject type="blue.soundObject.PolyObject"><soundLayer><soundObject type="blue.soundObject.JavaScriptObject"><name>Melody</name><javaScriptCode>score = ""</javaScriptCode></soundObject></soundLayer></polyObject></score>
</blueData>"#,
    );
    assert_eq!(
        quiet.render_script_needs(false),
        ScriptNeeds {
            javascript: Some("object \"Melody\"".into()),
            java: None,
            external: None,
            clojure: None,
        }
    );
    assert!(quiet.stored_scripts().java.is_some());
    assert_eq!(
        quiet.blue_live_script_needs(&BlueLiveTrigger::Enabled),
        ScriptNeeds::default()
    );
    let live = document.blue_live_script_needs(&BlueLiveTrigger::Enabled);
    assert!(live.javascript.is_some());
    // On Load runs ahead of a scripted cell.
    assert!(live.java.is_some());
}

#[test]
fn clojure_dependencies_and_source_distinguish_every_change() {
    let with_deps = |entries: &[(&str, &str)]| {
        let items: String = entries
            .iter()
            .map(|(c, v)| {
                format!(
                    "<clojureLibraryEntry><coordinates>{c}</coordinates><version>{v}</version></clojureLibraryEntry>"
                )
            })
            .collect();
        load(&format!(
            r#"<blueData version="2.10.1"><score/><pluginData><blueDataObject bdoType="blue.clojure.project.ClojureProjectData">{items}</blueDataObject></pluginData></blueData>"#
        ))
    };
    let empty = load(r#"<blueData version="2.10.1"><score/></blueData>"#);
    let empty_plugin = with_deps(&[]);
    let one = with_deps(&[("org.clojure/data.json", "2.5.1")]);
    let changed_ver = with_deps(&[("org.clojure/data.json", "2.5.0")]);
    let changed_coords = with_deps(&[("org.clojure/core.async", "2.5.1")]);
    let two = with_deps(&[
        ("org.clojure/data.json", "2.5.1"),
        ("org.clojure/core.async", "1.6.681"),
    ]);
    let reordered = with_deps(&[
        ("org.clojure/core.async", "1.6.681"),
        ("org.clojure/data.json", "2.5.1"),
    ]);

    assert!(empty.clojure_dependencies().is_empty());
    assert!(empty_plugin.clojure_dependencies().is_empty());
    assert_eq!(
        empty.clojure_dependencies_source(),
        empty_plugin.clojure_dependencies_source()
    );
    assert_eq!(one.clojure_dependencies().len(), 1);
    assert_eq!(
        one.clojure_dependencies()[0].coordinates,
        "org.clojure/data.json"
    );
    assert_eq!(one.clojure_dependencies()[0].version, "2.5.1");

    let sources = [
        empty.clojure_dependencies_source(),
        one.clojure_dependencies_source(),
        changed_ver.clojure_dependencies_source(),
        changed_coords.clojure_dependencies_source(),
        two.clojure_dependencies_source(),
        reordered.clojure_dependencies_source(),
    ];
    for i in 0..sources.len() {
        for j in (i + 1)..sources.len() {
            assert_ne!(sources[i], sources[j], "pair ({i}, {j}) must differ");
        }
    }
}

#[test]
fn script_needs_distinguish_clojure_python_and_javascript() {
    let clj = load(
        r#"<blueData version="2.10.1"><score><polyObject type="blue.soundObject.PolyObject"><soundLayer>
<soundObject type="blue.clojure.soundObject.ClojureObject"><name>Clj</name><clojureCode>(str "i1 0 1")</clojureCode></soundObject>
</soundLayer></polyObject></score></blueData>"#,
    );
    let clj_needs = clj.stored_scripts();
    assert_eq!(clj_needs.javascript, None);
    assert!(clj_needs.java.is_some());
    assert_eq!(clj_needs.clojure, clj_needs.java);
    assert!(!clj_needs.is_empty());

    let py = load(
        r#"<blueData version="2.10.1"><score><polyObject type="blue.soundObject.PolyObject"><soundLayer>
<soundObject type="blue.soundObject.PythonObject"><name>Py</name><pythonCode>score = ""</pythonCode></soundObject>
</soundLayer></polyObject></score></blueData>"#,
    );
    let py_needs = py.stored_scripts();
    assert_eq!(py_needs.javascript, None);
    assert!(py_needs.java.is_some());
    assert_eq!(py_needs.clojure, None);

    let js = load(
        r#"<blueData version="2.10.1"><score><polyObject type="blue.soundObject.PolyObject"><soundLayer>
<soundObject type="blue.soundObject.JavaScriptObject"><name>Js</name><javaScriptCode>score = ""</javaScriptCode></soundObject>
</soundLayer></polyObject></score></blueData>"#,
    );
    let js_needs = js.stored_scripts();
    assert!(js_needs.javascript.is_some());
    assert_eq!(js_needs.java, None);
    assert_eq!(js_needs.clojure, None);

    let only_clojure = ScriptNeeds {
        clojure: Some("object \"Clj\"".into()),
        ..Default::default()
    };
    assert!(!only_clojure.is_empty());
    let merged = ScriptNeeds::default().or(only_clojure.clone());
    assert_eq!(merged, only_clojure);
}

#[test]
fn external_and_machine_external_needs_sources_and_commands() {
    use blue_data::project::{HostReply, HostRequest};

    let xml = r##"<blueData version="2.10.1">
<score>
  <polyObject type="blue.soundObject.PolyObject">
    <soundLayer>
      <soundObject type="blue.soundObject.External"><name>ExtA</name><commandLine>  python3 gen.py $infile  </commandLine><text>i1 0 1</text></soundObject>
      <soundObject type="blue.soundObject.External"><name>ExtEmpty</name><commandLine>   </commandLine><text>   </text></soundObject>
      <soundObject type="Machine"><outputMode>SCORE</outputMode><name>MachExt</name>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>T</name><instrumentText/>
          <graphicInterface><bsbObject type="blue.orchestra.blueSynthBuilder.BSBLabel"><objectName>freq</objectName><label>freq</label></bsbObject></graphicInterface>
        </instrument>
        <scoreGeneration mode="SCRIPT" languageType="EXTERNAL"><code>echo &lt;freq&gt;</code><noteText/><commandLine>python3 gen.py $infile</commandLine></scoreGeneration>
        <comment/></soundObject>
      <soundObject type="Machine"><outputMode>SCORE</outputMode><name>MachExt2</name>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>T</name><instrumentText/><graphicInterface/></instrument>
        <scoreGeneration mode="SCRIPT" languageType="EXTERNAL"><code>body</code><noteText/><commandLine>cat $infile</commandLine></scoreGeneration>
        <comment/></soundObject>
    </soundLayer>
  </polyObject>
  <trackLayerGroup name="G" uniqueId="g"><tracks><track name="T" uniqueId="t"/></tracks></trackLayerGroup>
</score>
<soundObjectLibrary>
  <soundObject type="blue.soundObject.External"><name>LibExt</name><commandLine>awk '{print}'</commandLine><text>lib</text></soundObject>
</soundObjectLibrary>
<liveData><liveObjectBins columns="1" rows="1"><bin><liveObject uniqueId="ext-cell"><enabled>true</enabled>
  <soundObject type="blue.soundObject.External"><name>LiveExt</name><commandLine>sed '' $infile</commandLine><text>i1 0 1</text></soundObject>
</liveObject></bin></liveObjectBins></liveData>
<clips version="1" launchQuantization="1 bar" launchMode="triggerFromStart"><scene id="s" name="S" color="#abcdef">
  <clip id="c" groupId="g" trackId="t" mode="loop">
    <soundObject type="blue.soundObject.External"><name>ClipExt</name><commandLine>cat $infile</commandLine><text>i1 0 1</text></soundObject>
  </clip></scene></clips>
</blueData>"##;
    let doc = load(xml);
    let stored = doc.stored_scripts();
    assert!(stored.external.is_some());
    assert!(stored.java.is_none());
    assert!(stored.javascript.is_none());

    let render = doc.render_script_needs(false);
    assert!(render.external.is_some());

    let live = doc.blue_live_script_needs(&BlueLiveTrigger::Enabled);
    assert!(live.external.is_some());

    // Unique trimmed command lines in stable order; empty placeholders skipped.
    assert_eq!(
        doc.external_commands(),
        vec![
            "python3 gen.py $infile",
            "cat $infile",
            "awk '{print}'",
            "sed '' $infile",
        ]
    );

    // Changing either commandLine OR text changes only ScriptKind::External source.
    let base = sources(&doc);
    let cmd_changed = sources(&load(&xml.replace("cat $infile", "tac $infile")));
    assert_eq!(cmd_changed[0], base[0]);
    assert_eq!(cmd_changed[1], base[1]);
    assert_ne!(cmd_changed[2], base[2]);

    let text_changed = sources(&load(&xml.replace("<text>lib</text>", "<text>lib2</text>")));
    assert_eq!(text_changed[0], base[0]);
    assert_eq!(text_changed[1], base[1]);
    assert_ne!(text_changed[2], base[2]);

    let mach_code_changed = sources(&load(
        &xml.replace("<code>body</code>", "<code>body2</code>"),
    ));
    assert_eq!(mach_code_changed[0], base[0]);
    assert_eq!(mach_code_changed[1], base[1]);
    assert_ne!(mach_code_changed[2], base[2]);

    // Host-free Score Object Test refuses both External and Machine(EXTERNAL).
    let objects = &doc.keyed_score_timeline()[0].layers[0].objects;
    let ext_id = objects
        .iter()
        .find(|o| o.name == "ExtA")
        .unwrap()
        .key
        .to_opaque_id();
    let mach_id = objects
        .iter()
        .find(|o| o.name == "MachExt2")
        .unwrap()
        .key
        .to_opaque_id();
    assert!(
        doc.test_score_object(&ext_id)
            .unwrap_err()
            .message
            .contains("External commands are unavailable")
    );
    assert!(
        doc.test_score_object(&mach_id)
            .unwrap_err()
            .message
            .contains("EXTERNAL")
    );

    // Host-backed External Score Object Test runs External and Machine(EXTERNAL).
    let mut seen = Vec::new();
    let out = doc
        .test_external_score_object_with_host(&ext_id, &mut |req| {
            if let HostRequest::Script {
                language,
                command,
                code,
                ..
            } = req
            {
                seen.push((language, command, code));
            }
            Ok(HostReply::Text {
                text: "i1 0 1 440 0.2".into(),
            })
        })
        .unwrap();
    assert!(
        out.contains("i1\t0.0\t") && out.contains("\t440\t0.2"),
        "{out}"
    );
    assert_eq!(seen[0].0, "external");
    assert_eq!(seen[0].1.as_deref(), Some("  python3 gen.py $infile  "));
    assert_eq!(seen[0].2, "i1 0 1");

    let mach_out = doc
        .test_external_score_object_with_host(&mach_id, &mut |req| {
            if let HostRequest::Script {
                language,
                command,
                code,
                ..
            } = req
            {
                seen.push((language, command, code));
            }
            Ok(HostReply::Text {
                text: "i1 0 2 880 0.1".into(),
            })
        })
        .unwrap();
    assert!(
        mach_out.contains("i1\t0.0\t") && mach_out.contains("\t880\t0.1"),
        "{mach_out}"
    );
    assert_eq!(seen[1].0, "external");
    assert_eq!(seen[1].1.as_deref(), Some("cat $infile"));
    assert_eq!(seen[1].2, "body");
}

#[test]
fn external_clip_needs_and_live_refresh_refusal_without_execution() {
    use blue_data::project::ClipHost;
    use std::collections::{BTreeMap, BTreeSet};

    let xml = r##"<blueData version="3.0.0">
  <projectProperties><sampleRate>48000</sampleRate><ksmps>64</ksmps></projectProperties>
  <arrangement><instrumentAssignment arrangementId="1" isEnabled="true">
    <instrument type="blue.orchestra.GenericInstrument" enabled="true"><name>S</name><instrumentText>out oscili 0.1, p4</instrumentText></instrument>
  </instrumentAssignment></arrangement>
  <score><trackLayerGroup name="G" uniqueId="g"><tracks><track name="T" uniqueId="t"/></tracks></trackLayerGroup></score>
  <clips version="1" launchQuantization="1 bar" launchMode="triggerFromStart"><scene id="s" name="S" color="#abcdef">
    <clip id="c" groupId="g" trackId="t" mode="loop">
      <soundObject type="blue.soundObject.External"><name>ExtClip</name><subjectiveDuration>2</subjectiveDuration><commandLine>cat $infile</commandLine><text>i1 0 1 440</text></soundObject>
    </clip>
  </scene></clips>
</blueData>"##;
    let doc = load(xml);
    assert!(doc.clip_script_needs().external.is_some());
    // Refused when ClipHost.external is false.
    let err = doc.prepare_clips(false, ClipHost::default()).unwrap_err();
    assert!(err.message.contains("external"), "{}", err.message);
    assert!(err.message.contains("Allow scripts"), "{}", err.message);

    // Initial compile works with explicit ClipHost.external = true, and live
    // refresh refuses the clip WITHOUT invoking any external command.
    let (prepared, _) = doc
        .prepare_clips(
            false,
            ClipHost {
                external: true,
                callback: Some(&mut |_| {
                    Ok(blue_data::project::HostReply::Text {
                        text: "i1 0 1 440".into(),
                    })
                }),
                ..Default::default()
            },
        )
        .unwrap();
    let graph = prepared.compiled_graph.unwrap();
    let changed_xml = xml.replace("i1 0 1 440", "i1 0 1 880");
    let mut changed_doc = ProjectDocument::default();
    assert!(
        changed_doc
            .load_xml(&changed_xml, "clips.blue", "refresh")
            .ok
    );
    // Keep same document id by editing isn't needed if we test via prepare_clip_updates_incremental
    // with empty known_fingerprints on the original doc.
    let batch = doc
        .prepare_clip_updates_incremental(
            &graph,
            Some(&BTreeSet::from(["c".to_owned()])),
            &BTreeMap::new(),
            &BTreeMap::new(),
        )
        .unwrap();
    assert!(batch.updates.is_empty());
    assert_eq!(batch.refusals.len(), 1);
    assert!(batch.refusals[0].reason.contains("external"));
    assert!(batch.refusals[0].reason.contains("Stop and play again"));
}

#[test]
fn empty_machine_external_needs_no_grant_and_returns_empty_score() {
    let xml = r##"<blueData version="2.10.1">
<score><polyObject type="blue.soundObject.PolyObject"><soundLayer>
  <soundObject type="Machine"><outputMode>SCORE</outputMode><name>EmptyMachExt</name><subjectiveDuration>2</subjectiveDuration>
    <instrument type="blue.orchestra.BlueSynthBuilder"><name>T</name><instrumentText/><graphicInterface/></instrument>
    <scoreGeneration mode="SCRIPT" languageType="EXTERNAL"><code>   </code><noteText/><commandLine>   </commandLine></scoreGeneration>
    <comment/></soundObject>
</soundLayer></polyObject></score></blueData>"##;
    let doc = load(xml);
    assert_eq!(doc.stored_scripts(), ScriptNeeds::default());
    assert_eq!(doc.render_script_needs(false), ScriptNeeds::default());
    assert!(doc.external_commands().is_empty());
    // Compiles without a host and produces no notes.
    let csd = doc.to_csd().unwrap();
    assert!(!csd.contains("EXTERNAL"), "{csd}");
}
