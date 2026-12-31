use blue_data::project::{AutomationEdit, ProjectDocument, ProjectOperation};

const GAIN: &str = include_str!("../../../fixtures/automation-gain.blue");

// Reconstruct the 0ecaf5ad3 Mixer writer inside a renderable project.
fn source() -> String {
    let mixer = include_str!("../../../fixtures/mixer-precision-0ecaf5ad3.xml");
    let mut xml = GAIN.to_owned();
    xml.replace_range(
        GAIN.find("<mixer>").unwrap()..GAIN.find("</mixer>").unwrap() + 8,
        mixer,
    );
    xml
}

fn load(xml: &str, warnings: usize) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "early.blue", "early");
    assert!(report.ok, "{report:?}");
    assert_eq!(
        report
            .diagnostics
            .iter()
            .filter(|d| d.issue.code == "P-MIXER-PRECISION")
            .count(),
        warnings
    );
    doc
}

fn saved(doc: &ProjectDocument) -> String {
    doc.project().unwrap().save_xml()
}

#[test]
fn reactivation_keeps_dormant_points_and_manual_levels_through_history_and_reload() {
    for xml in [
        source(),
        source()
            .replace("<level>-6", "<level>-9")
            .replace("<level>0.25", "<level>0.5"),
    ] {
        let mut doc = load(&xml, 2);
        let canonical = saved(&doc);
        assert!(!canonical.contains("highPrecision"));
        assert_eq!(saved(&load(&canonical, 0)), canonical);
        for (name, bounds, points) in [
            ("Volume", (-96., 12.), [(0., -6.), (2., -3.)]),
            ("Send Amount", (0., 1.), [(0., 0.25), (2., 0.75)]),
        ] {
            let snapshot = doc.automation_snapshot();
            let p = snapshot
                .parameters
                .iter()
                .find(|p| p.name == name && !p.points.is_empty())
                .unwrap();
            assert_eq!((p.min, p.max), bounds);
            assert_eq!(p.manual, Some(p.fixed));
            assert!(xml.contains(&format!("<level>{}</level>", p.fixed)));
            assert_eq!(p.points, points);
            assert!(!p.enabled);
            let patch = doc.automation_patch(
                snapshot.layers[0].id.clone(),
                AutomationEdit::Assign {
                    owner: p.owner.clone(),
                    id: p.id.clone(),
                    enable: true,
                },
            );
            let edit = doc
                .submit(ProjectOperation::Automation(patch))
                .unwrap()
                .unwrap();
            let active = saved(&doc);
            let reopened = load(&active, 0);
            for disk in [false, true] {
                let render = |d: &ProjectDocument| {
                    d.compile_with_host(disk, &mut |request| panic!("{request:?}"))
                        .unwrap()
                };
                assert_eq!(render(&doc), render(&reopened));
            }
            let lane = reopened
                .automation_snapshot()
                .parameters
                .into_iter()
                .find(|q| q.id == p.id)
                .unwrap();
            assert!(lane.enabled);
            assert_eq!(lane.points, points);
            assert_eq!(lane.manual, p.manual);
            let redo = doc.replay(&edit.inverse).unwrap();
            assert_eq!(saved(&doc), canonical);
            let undo = doc.replay(&redo.inverse).unwrap();
            assert_eq!(saved(&doc), active);
            doc.replay(&undo.inverse).unwrap();
        }
    }
}

fn active_legacy() -> String {
    source()
        .replace(
            r#"curve="LINEAR" enabled="false""#,
            r#"curve="STEP" enabled="true""#,
        )
        .replace(r#"<point time="2" value="0.75"/>"#, "")
        .replace(r#"<point time="2" value="-3"/>"#, "")
        .replace("<resolution>-1", "<resolution>0")
        .replace("<level>-6", "<level>-9")
        .replace("<level>0.25", "<level>0.5")
}

#[test]
fn single_point_override_is_distinct_from_the_manual_send_and_channel() {
    let doc = load(&active_legacy(), 2);
    let canonical = saved(&doc);
    let reopened = load(&canonical, 0);
    assert_eq!(saved(&reopened), canonical);
    for csd in [
        doc.to_csd().unwrap(),
        doc.to_disk_csd().unwrap(),
        doc.to_blue_live_csd().unwrap().csd_text,
        reopened.to_blue_live_csd().unwrap().csd_text,
    ] {
        assert!(csd.contains("gk_blue_auto0 init 0.25"));
        assert!(csd.contains("gk_blue_auto1 init -6"));
    }
    let snapshot = reopened.automation_snapshot();
    for (name, manual, fixed) in [("Volume", -9., -6.), ("Send Amount", 0.5, 0.25)] {
        let lane = snapshot
            .parameters
            .iter()
            .find(|p| p.name == name && p.enabled)
            .unwrap();
        assert_eq!(lane.manual, Some(manual));
        assert_eq!(lane.fixed, fixed);
        assert_eq!(lane.points, [(0., fixed)]);
        assert_eq!(lane.curve, "STEP");
        assert_eq!(lane.resolution, "0");
    }
}

#[test]
fn removing_active_overrides_restores_manual_gain_without_moving_the_points() {
    for name in ["Volume", "Send Amount"] {
        for clear in [false, true] {
            let mut doc = load(&active_legacy(), 2);
            let snapshot = doc.automation_snapshot();
            let p = snapshot
                .parameters
                .iter()
                .find(|p| p.enabled && p.name == name)
                .unwrap();
            let layer = snapshot.layers[0].id.clone();
            let assign = doc.automation_patch(
                layer.clone(),
                AutomationEdit::Assign {
                    owner: p.owner.clone(),
                    id: p.id.clone(),
                    enable: true,
                },
            );
            doc.submit(ProjectOperation::Automation(assign))
                .unwrap()
                .unwrap();
            let assigned = saved(&doc);
            let op = if clear {
                AutomationEdit::Clear
            } else {
                AutomationEdit::Remove {
                    owner: p.owner.clone(),
                    id: p.id.clone(),
                }
            };
            let patch = doc.automation_patch(layer, op);
            let edit = doc
                .submit(ProjectOperation::Automation(patch))
                .unwrap()
                .unwrap();
            let disabled = saved(&doc);
            let updated = doc.automation_snapshot();
            let lane = updated.parameters.iter().find(|q| q.id == p.id).unwrap();
            assert!(!lane.enabled);
            assert_eq!(lane.points, p.points);
            // Removal retains the previous fixed value in history. On reload,
            // manual gain owns the dormant control, as in the Electron reader.
            assert_eq!((lane.fixed, lane.manual), (p.fixed, p.manual));
            let reopened = load(&disabled, 0);
            let snapshot = reopened.automation_snapshot();
            let restored = snapshot.parameters.iter().find(|q| q.id == p.id).unwrap();
            assert_eq!(Some(restored.fixed), p.manual);
            assert_eq!(restored.points, p.points);
            assert_eq!(saved(&load(&saved(&reopened), 0)), saved(&reopened));
            if name == "Send Amount" {
                let target = &doc.mixer_snapshot().channels[0].post[0].id;
                let transfer = doc.copy_send(target).unwrap();
                let encoded = serde_json::to_string(&transfer).unwrap();
                let copy: blue_data::project::SendTransfer =
                    serde_json::from_str(&encoded).unwrap();
                assert_eq!(copy.destination(), transfer.destination());
                assert_eq!(saved(&doc), disabled);
            }
            let redo = doc.replay(&edit.inverse).unwrap();
            assert_eq!(saved(&doc), assigned);
            doc.replay(&redo.inverse).unwrap();
            assert_eq!(saved(&doc), disabled);
        }
    }
}

#[test]
fn ordinary_send_points_are_independent_of_early_sibling_precision() {
    let source = source();
    let start = source.find("<resolution>").unwrap();
    let end = source.find("<points>").unwrap();
    let mut ordinary = source.clone();
    ordinary.replace_range(start..end, "");
    let mixed = load(&ordinary, 1);
    assert_eq!(saved(&mixed), saved(&load(&source, 2)));
}

#[test]
fn ambiguous_controls_and_unproven_curves_fail_atomically() {
    let xml = source();
    let mut doc = load(&xml, 2);
    let before = saved(&doc);
    let revision = doc.revision();
    for (old, new) in [
        (r#"<mixer enabled="true">"#, "<mixer>"),
        ("<level>-6</level>", "<level>-6</level><volume>0.5</volume>"),
        ("<level>-6</level>", ""),
        ("<level>-6", "<level>-97"),
        ("<level>0.25", "<level>1.25"),
        ("<enabled>true</enabled>", ""),
        ("<enabled>true", "<enabled>TRUE"),
        (r#"enabled="false""#, r#"enabled="TRUE""#),
        ("<resolution>-1", "<resolution>0.2"),
        ("<resolutionScale>1</resolutionScale>", ""),
        ("<resolutionScale>1", "<resolutionScale>2"),
        ("<highPrecision>false", "<highPrecision>true"),
        (
            "<highPrecision>",
            "<highPrecision>false</highPrecision><highPrecision>",
        ),
        ("<points>", "<line/><points>"),
        (
            r#"enabled="false""#,
            r#"automationEnabled="false" enabled="false""#,
        ),
        (r#"enabled="false""#, r#"bdresolution="-1" enabled="false""#),
        (r#"enabled="false""#, r#"enabled="true""#),
        (r#"enabled="false""#, ""),
        (r#"curve="LINEAR""#, r#"curve="STEP""#),
        (r#"time="2""#, r#"time="0""#),
        (r#"time="2""#, r#"time="-2""#),
        (r#"value="-3""#, r#"value="-97""#),
        (r#"value="0.75""#, r#"value="-0.1""#),
    ] {
        let bad = xml.replace(old, new);
        assert_ne!(xml, bad);
        let report = doc.load_xml(&bad, "bad.blue", "bad");
        assert!(!report.ok, "{old} -> {new}");
        assert!(
            report
                .diagnostics
                .last()
                .unwrap()
                .issue
                .path
                .contains("/channel[1]")
        );
        assert_eq!(doc.revision(), revision);
        assert_eq!(saved(&doc), before);
    }
}

#[test]
fn generated_controls_leave_dangling_layer_references_available_for_cleanup() {
    let xml = source().replace(
        r#"<soundLayer name="Layer 1">"#,
        r#"<soundLayer name="Layer 1"><parameterId>corpus-5</parameterId><parameterId>corpus-10</parameterId><parameterId>corpus-5-0</parameterId>"#,
    );
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "early.blue", "corpus");
    assert!(report.ok, "{report:?}");
    let snapshot = doc.automation_snapshot();
    let layer = &snapshot.layers[0];
    assert_eq!(layer.ids.len(), 3);
    assert!(
        snapshot
            .parameters
            .iter()
            .all(|p| !layer.ids.contains(&p.id))
    );
    for (name, id) in [("Volume", "corpus-5-1"), ("Send Amount", "corpus-10-0")] {
        assert!(
            snapshot
                .parameters
                .iter()
                .any(|p| p.id == id && p.name == name && p.points.len() == 2)
        );
    }
    let before = saved(&doc);
    let reopened = load(&before, 0);
    assert_eq!(saved(&reopened), before);
    assert_eq!(reopened.automation_snapshot().layers[0].ids, layer.ids);
    let patch = doc.automation_patch(layer.id.clone(), AutomationEdit::Cleanup);
    let edit = doc
        .submit(ProjectOperation::Automation(patch))
        .unwrap()
        .unwrap();
    assert!(doc.automation_snapshot().layers[0].ids.is_empty());
    let after = saved(&doc);
    let redo = doc.replay(&edit.inverse).unwrap();
    assert_eq!(saved(&doc), before);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(saved(&doc), after);
}

#[test]
fn generated_controls_do_not_displace_an_explicit_id_or_hide_duplicates() {
    // An earlier missing slot must skip an ID explicitly used later in the mixer.
    let xml = GAIN.replace("study-gain", "early-1").replace(
        r#"<soundLayer name="Layer 1">"#,
        r#"<soundLayer name="Layer 1"><parameterId>early-1</parameterId>"#,
    );
    let mut doc = load(&xml, 0);
    let snapshot = doc.automation_snapshot();
    assert_eq!(snapshot.layers[0].ids, ["early-1"]);
    assert!(
        snapshot
            .parameters
            .iter()
            .any(|p| p.id == "early-1" && p.name == "Volume")
    );
    let before = saved(&doc);
    assert!(before.contains(r#"uniqueId="early-1-0""#));
    let duplicate = before.replace(r#"uniqueId="early-1-0""#, r#"uniqueId="early-1""#);
    assert!(!doc.load_xml(&duplicate, "bad.blue", "early").ok);
    assert_eq!(saved(&doc), before);
}
