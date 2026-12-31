use blue_data::project::{
    ProjectDocument, ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml,
};

const SINE: &str = include_str!("../../../fixtures/sine.blue");

#[test]
fn missing_presets_reserve_later_ids_and_cannot_repair_selections() {
    let source = ResourceSource {
        kind: ResourceKind::Preset,
        origin: ResourceOrigin::Library,
        label: "presets".into(),
        id_prefix: "test".into(),
    };
    let xml = r#"<presetGroup currentPresetUniqueId="preset-1"><preset/><presetGroup><preset/><preset uniqueId="preset-1"/></presetGroup></presetGroup>"#;
    let result = read_resource_xml(xml, &source);
    assert!(result.report.ok, "{:?}", result.report);
    let saved = result.value.unwrap().clone().save_xml();
    let ids: Vec<_> = saved
        .split(" uniqueId=\"")
        .skip(1)
        .map(|text| text.split('"').next().unwrap())
        .collect();
    assert_eq!(ids, ["preset-2", "preset-3", "preset-1"]);
    assert!(saved.contains(r#"currentPresetUniqueId="preset-1""#));
    assert_eq!(
        read_resource_xml(&saved, &source).value.unwrap().save_xml(),
        saved
    );
    for bad in [
        xml.replacen("preset-1", "preset-2", 1),
        xml.replacen("<preset/>", r#"<preset uniqueId="preset-1"/>"#, 1),
        xml.replace("<preset/>", r#"<preset uniqueId=" "/>"#),
    ] {
        assert!(read_resource_xml(&bad, &source).value.is_none());
    }
}

#[test]
fn missing_live_ids_skip_authored_and_stale_set_ids() {
    let live = r#"<liveData><liveObject/><liveObject uniqueId="live-1"/><liveObject/><liveObjectSetList><liveObjectSet><liveObjectRef>live-2</liveObjectRef><liveObjectRef>live-1</liveObjectRef></liveObjectSet></liveObjectSetList></liveData>"#;
    let xml = SINE.replace("</blueData>", &format!("{live}</blueData>"));
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "legacy", "test");
    assert!(report.ok, "{report:?}");
    assert_eq!(report.diagnostics[0].issue.code, "P-LIVE-UNRESOLVED-REF");
    let saved = doc.clone().project().unwrap().save_xml();
    let ids: Vec<_> = saved
        .split("<liveObject uniqueId=\"")
        .skip(1)
        .map(|text| text.split('"').next().unwrap())
        .collect();
    assert_eq!(ids, ["live-3", "live-1", "live-4"]);
    assert!(saved.contains("<liveObjectRef>live-2</liveObjectRef>"));
    let reloaded = doc.load_xml(&saved, "current", "other");
    assert!(reloaded.ok);
    assert_eq!(reloaded.diagnostics[0].issue.code, "P-LIVE-UNRESOLVED-REF");
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    for bad in [xml.replace("<liveObject/>",r#"<liveObject uniqueId="live-1"/>"#),xml.replace("live-1"," "),xml.replace("<liveData>",r#"<liveData><liveObjectBins columns="1" rows="1"><bin><liveObject/></bin></liveObjectBins>"#)] {
        assert!(!doc.load_xml(&bad,"bad","test").ok);
        assert_eq!(doc.project().unwrap().save_xml(),saved);
    }
}

const ANONYMOUS: &str = r#"<soundObject type="GenericScore"><name>B</name></soundObject>"#;

fn linked(definitions: &str, id: &str) -> String {
    format!(
        r#"<blueData><soundObjectLibrary>{definitions}</soundObjectLibrary>
    <score><soundObject type="PolyObject"><soundLayer>
        <soundObject type="Instance"><soundObjectReference soundObjectLibraryID="{id}"/></soundObject>
    </soundLayer></soundObject></score></blueData>"#
    )
}

fn canonical(source: &str) -> String {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(source, "linked.blue", "test");
    assert!(report.ok, "{report:?}");
    let saved = doc.project().unwrap().checked_save_xml().unwrap();
    assert!(doc.load_xml(&saved, "reopened.blue", "reload").ok);
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    saved
}

fn rejected_reference(source: &str, path: &str, id: &str) {
    let mut doc = ProjectDocument::default();
    assert!(doc.load_xml(SINE, "before.blue", "before").ok);
    let before = doc.project().unwrap().save_xml();
    let state = doc.history_state();
    let report = doc.load_xml(source, "bad.blue", "bad");
    assert!(!report.ok, "{source}");
    let issue = &report.diagnostics.last().unwrap().issue;
    assert_eq!(issue.code, "reference");
    assert_eq!(issue.value.as_deref(), Some(id));
    assert_eq!(
        issue.path,
        format!("/blueData/{path}/soundObjectReference[1]/@soundObjectLibraryID")
    );
    assert_eq!(doc.history_state(), state);
    assert_eq!(doc.project().unwrap().save_xml(), before);
}

const SCORE_PATH: &str = "score[1]/soundObject[1]/soundLayer[1]/soundObject[1]";

#[test]
fn generated_ids_cannot_repair_unresolved_instances() {
    for stale in ["lib_0", "LIB_0", "00"] {
        rejected_reference(&linked(ANONYMOUS, stale), SCORE_PATH, stale);
    }
    let saved = canonical(&linked(ANONYMOUS, "0"));
    assert!(saved.contains(r#"objRefId="lib_0""#));
    assert!(saved.contains(r#"soundObjectLibraryID="lib_0""#));
    let later = format!(r#"{ANONYMOUS}<soundObject type="GenericScore" objRefId="lib_0"/>"#);
    assert!(canonical(&linked(&later, "lib_0")).contains(r#"soundObjectLibraryID="lib_0""#));
    assert!(canonical(&linked(&later, "0")).contains(r#"soundObjectLibraryID="lib_1""#));
    rejected_reference(&linked(&later, "lib_1"), SCORE_PATH, "lib_1");
    for bad in [
        linked(ANONYMOUS, "0").replace("soundObjectLibraryID", "soundObjectLibraryId"),
        linked(ANONYMOUS, "lib_0").replace("GenericScore\"", r#"GenericScore" objRefID="lib_0""#),
    ] {
        assert!(!ProjectDocument::default().load_xml(&bad, "bad", "test").ok);
    }
}

#[test]
fn original_targets_apply_to_every_stored_placement() {
    let item = r#"<soundObject type="blue.soundObject.Instance"><soundObjectReference soundObjectLibraryID="lib_0"/></soundObject>"#;
    let library = format!("<soundObjectLibrary>{ANONYMOUS}</soundObjectLibrary>");
    let nested = format!(
        r#"<blueData><soundObjectLibrary>{ANONYMOUS}
      <soundObject type="PolyObject" objRefId="outer"><soundLayer>{item}</soundLayer></soundObject>
      </soundObjectLibrary><score/></blueData>"#
    );
    let live = format!(
        r#"<blueData>{library}<liveData><liveObjectBins columns="1" rows="1"><bin>
        <liveObject uniqueId="cell">{item}</liveObject></bin></liveObjectBins></liveData><score/></blueData>"#
    );
    let clips = format!(
        r##"<blueData>{library}<score><trackLayerGroup uniqueId="group"><tracks>
      <track uniqueId="one"/></tracks></trackLayerGroup></score>
      <clips version="1"><scene id="scene" name="Scene" color="#abcdef">
      <clip id="a" groupId="group" trackId="one" mode="loop">{item}</clip></scene></clips></blueData>"##
    );
    let frozen = format!(
        r#"<blueData>{library}<score><soundObject type="PolyObject"><soundLayer>
        <soundObject type="FrozenSoundObject"><frozenWaveFileName>f.wav</frozenWaveFileName>
        {item}</soundObject></soundLayer></soundObject></score></blueData>"#
    );
    let track = format!(
        r#"<blueData>{library}<score><trackLayerGroup uniqueId="group"><tracks>
        <track uniqueId="one">{item}</track></tracks></trackLayerGroup></score></blueData>"#
    );
    let pattern = format!(
        r#"<blueData>{library}<score><patternsLayerGroup><patternLayers>
        <patternLayer>{item}<patternData>1</patternData></patternLayer>
        </patternLayers></patternsLayerGroup></score></blueData>"#
    );
    for (input, path) in [
        (
            frozen,
            "score[1]/soundObject[1]/soundLayer[1]/soundObject[1]/soundObject[1]",
        ),
        (
            track,
            "score[1]/trackLayerGroup[1]/tracks[1]/track[1]/soundObject[1]",
        ),
        (
            pattern,
            "score[1]/patternsLayerGroup[1]/patternLayers[1]/patternLayer[1]/soundObject[1]",
        ),
        (
            nested,
            "soundObjectLibrary[1]/soundObject[2]/soundLayer[1]/soundObject[1]",
        ),
        (
            live,
            "liveData[1]/liveObjectBins[1]/bin[1]/liveObject[1]/soundObject[1]",
        ),
        (clips, "clips[1]/scene[1]/clip[1]/soundObject[1]"),
    ] {
        rejected_reference(&input, path, "lib_0");
        for valid in [
            input.replace("lib_0", "0"),
            input.replace("GenericScore\"", r#"GenericScore" objRefId="lib_0""#),
        ] {
            assert!(canonical(&valid).contains(r#"soundObjectLibraryID="lib_0""#));
        }
    }
}

#[test]
fn mixed_ordinals_resolve_only_when_the_two_readers_cannot_disagree() {
    let first = r#"<soundObject type="GenericScore" objRefId="first"/>"#;
    let pair = format!("{first}{ANONYMOUS}");
    // Java uses 0, Electron uses 1. Both identify B.
    assert_eq!(
        canonical(&linked(&pair, "0")),
        canonical(&linked(&pair, "1"))
    );
    let triple = format!(r#"{pair}<soundObject type="GenericScore"><name>C</name></soundObject>"#);
    // Java's 1 now identifies C, while Electron's 1 still identifies B.
    rejected_reference(&linked(&triple, "1"), SCORE_PATH, "1");
    for (source, target) in [("first", "first"), ("0", "lib_0"), ("2", "lib_1")] {
        assert!(
            canonical(&linked(&triple, source))
                .contains(&format!(r#"soundObjectLibraryID="{target}""#))
        );
    }
    let overwritten = pair.replace("first", "0");
    rejected_reference(&linked(&overwritten, "0"), SCORE_PATH, "0");
    assert!(canonical(&linked(&overwritten, "1")).contains(r#"soundObjectLibraryID="lib_0""#));
    // Java skips a qualified Instance but advances its counter.
    let skipped = format!(
        r#"{first}<soundObject type="blue.soundObject.Instance" objRefId="alias">
        <soundObjectReference soundObjectLibraryID="first"/></soundObject>{ANONYMOUS}"#
    );
    assert_eq!(
        canonical(&linked(&skipped, "1")),
        canonical(&linked(&skipped, "2"))
    );
}

#[test]
fn later_numeric_id_does_not_rebind_a_nested_instance() {
    let first = r#"<soundObject type="blue.soundObject.GenericScore" objRefId="A"/>"#;
    let nested = r#"<soundObject type="blue.soundObject.PolyObject" objRefId="P"><soundLayer>
        <soundObject type="blue.soundObject.Instance"><soundObjectReference soundObjectLibraryID="0"/></soundObject>
    </soundLayer></soundObject>"#;
    let last = r#"<soundObject type="blue.soundObject.GenericScore" objRefId="0"><name>C</name></soundObject>"#;
    let prefix = format!(
        "{first}{}",
        ANONYMOUS.replace("GenericScore", "blue.soundObject.GenericScore")
    );
    let conflict = linked(&format!("{prefix}{nested}{last}"), "0");
    rejected_reference(
        &conflict,
        "soundObjectLibrary[1]/soundObject[3]/soundLayer[1]/soundObject[1]",
        "0",
    );
    // With the explicit definition already registered there is no ambiguity.
    let saved = canonical(&linked(&format!("{prefix}{last}{nested}"), "0"));
    assert_eq!(saved.matches(r#"soundObjectLibraryID="0""#).count(), 2);
    let saved = canonical(&linked(&format!("{prefix}{last}"), "0"));
    assert!(saved.contains(r#"soundObjectLibraryID="0""#));
}
