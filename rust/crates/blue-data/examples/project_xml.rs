//! Batch test host. Identical load/edit/reload operations run against the JS bindings.
use blue_data::project::{ProjectDocument, ProjectEdit};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Compile {
    Both,
    InvalidEdit,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    xml: String,
    prefix: String,
    edit: ProjectEdit,
    compile: Option<Compile>,
    #[serde(default)]
    playback: bool,
    #[serde(default)]
    runtime: bool,
    #[serde(default, rename = "requiresHost")]
    requires_host: bool,
}

fn assert_blocked(doc: &ProjectDocument) {
    assert!(doc.to_csd().is_err());
    assert!(doc.to_disk_csd().is_err());
    assert!(doc.to_blue_live_csd().is_err());
    assert!(doc.to_realtime_playback_csd().is_err());
    assert!(doc.to_runtime_score_csd(false).is_err());
    assert!(doc.to_runtime_score_csd(true).is_err());
}

fn compile_pair(doc: &ProjectDocument, reject: bool, playback: bool, runtime: bool) -> Value {
    let xml = doc.project().unwrap().save_xml();
    let compile = || {
        let realtime = doc.to_csd();
        assert_eq!(doc.project().unwrap().save_xml(), xml);
        let disk = doc.to_disk_csd();
        assert_eq!(doc.project().unwrap().save_xml(), xml);
        if reject {
            assert!(realtime.is_err() && disk.is_err(), "accepted invalid note");
            json!({})
        } else {
            let mut out = json!({"toCSD":realtime.unwrap(),"toDiskCSD":disk.unwrap()});
            if playback {
                out["realtimePlayback"] = json!(doc.to_realtime_playback_csd().unwrap());
                out["blueLive"] = json!(doc.to_blue_live_csd().unwrap());
            }
            if runtime {
                out["scheduled"] = json!(doc.to_runtime_score_csd(false).unwrap());
                out["shared"] = json!(doc.to_runtime_score_csd(true).unwrap());
            }
            assert_eq!(doc.project().unwrap().save_xml(), xml);
            out
        }
    };
    let outputs = compile();
    assert_eq!(compile(), outputs, "unstable CSD");
    outputs
}

fn reload(doc: &mut ProjectDocument, xml: &str, name: &str) {
    let reload = doc.load_xml(xml, "saved.blue", "reload");
    assert!(
        reload.ok && reload.diagnostics.is_empty(),
        "{}: {reload:?}",
        name
    );
    let project = doc.project().unwrap();
    assert_eq!(xml, project.save_xml(), "unstable save for {}", name);
}

fn run(doc: &mut ProjectDocument, case: Case) -> Value {
    let previous = doc.project().map(|p| p.save_xml());
    let report = doc.load_xml(&case.xml, &case.name, &case.prefix);
    if !report.ok {
        assert_blocked(doc);
        assert_eq!(
            previous,
            doc.project().map(|p| p.save_xml()),
            "failed load changed {}",
            case.name
        );
        return json!({"report":report});
    }
    let project = doc.project().unwrap();
    let before = project.save_xml();
    let tables = project.table_numbers().take(4).collect::<Vec<_>>();
    if case.requires_host {
        assert!(doc.to_csd().is_err());
        assert!(doc.to_disk_csd().is_err());
        assert!(doc.to_realtime_playback_csd().is_err());
        assert_eq!(doc.project().unwrap().save_xml(), before);
    }
    let mut csd = Vec::new();
    let reject = matches!(case.compile, Some(Compile::InvalidEdit));
    if case.compile.is_some() {
        csd.push(compile_pair(doc, false, case.playback, case.runtime));
        reload(doc, &before, &case.name);
        csd.push(compile_pair(doc, false, case.playback, case.runtime));
    }
    let copy = doc.clone();
    let inverse = doc.edit(case.edit).unwrap();
    assert_eq!(
        copy.project().unwrap().save_xml(),
        before,
        "independent clone"
    );
    let edited = doc.project().unwrap().save_xml();
    if case.compile.is_some() {
        csd.push(compile_pair(doc, reject, case.playback, case.runtime));
    }
    let redo = doc.edit(inverse).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), before, "undo");
    doc.edit(redo).unwrap();
    assert_eq!(doc.project().unwrap().save_xml(), edited, "redo");
    reload(doc, &edited, &case.name);
    if case.compile.is_some() {
        csd.push(compile_pair(doc, reject, case.playback, case.runtime));
    }
    let reloaded = doc.project().unwrap();
    assert!(reloaded.table_numbers().take(4).eq(tables.iter().copied()));
    json!({
        "report": report, "csd": csd, "before": before, "edited": edited,
        "view": reloaded.view(), "tables": tables
    })
}

fn main() -> Result<(), serde_json::Error> {
    let cases: Vec<Case> = serde_json::from_reader(std::io::stdin().lock())?;
    let mut doc = ProjectDocument::default();
    assert_blocked(&doc);
    assert!(!doc.load_xml("<broken>", "bad.blue", "bad").ok);
    assert_blocked(&doc);
    let results: Vec<_> = cases.into_iter().map(|case| run(&mut doc, case)).collect();
    serde_json::to_writer(std::io::stdout().lock(), &results)
}
