use blue_data::project::{EditError, ProjectDocument, ProjectEdit};

const XML: &str = include_str!("../../../fixtures/targets.blue");
fn loaded() -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(XML, "../../../fixtures/targets.blue", "shared");
    assert!(report.ok, "{report:?}");
    doc
}
fn edit() -> ProjectEdit {
    ProjectEdit {
        instrument: None,
        title: Some("Changed".into()),
        score_text: Some("i1 0 2 777 0.2".into()),
    }
}
fn save(doc: &ProjectDocument) -> String {
    doc.project().unwrap().save_xml()
}

#[test]
fn nested_phrases_keep_identity_across_copy_undo_and_redo() {
    let original = loaded();
    let mut doc = original.clone();
    let before = original.score_targets();
    assert_eq!(before.len(), 2);
    assert_eq!(before[0].name, before[1].name);
    assert_ne!(before[0].id, before[1].id);
    let initial = doc.to_csd().unwrap();
    assert!(initial.contains("550"));
    let patch = doc.patch(Some(before[1].id.clone()), edit());
    let undo = doc.apply_patch(patch.clone()).unwrap();
    let after = doc.score_targets();
    assert_eq!(before[0], after[0]);
    assert_eq!(before[1].id, after[1].id);
    assert_eq!(after[1].text, "i1 0 2 777 0.2");
    assert_eq!(original.score_targets(), before);
    let xml = save(&doc);
    let csd = doc.to_csd().unwrap();
    assert!(csd.contains("777") && !csd.contains("550"));
    let redo = doc.apply_patch(undo).unwrap();
    assert!(doc.apply_patch(patch).is_err());
    assert_eq!(doc.score_targets(), before);
    assert_eq!(save(&doc), save(&original));
    assert_eq!(doc.to_csd().unwrap(), initial);
    doc.apply_patch(redo).unwrap();
    assert_eq!(doc.score_targets(), after);
    assert_eq!(save(&doc), xml);
    assert_eq!(doc.to_csd().unwrap(), csd);
    assert!(doc.load_xml(&xml, "saved.blue", "shared").ok);
    assert_eq!(save(&doc), xml);
    assert_ne!(doc.score_targets()[1].id, after[1].id);
    assert_eq!(doc.score_targets()[1].text, after[1].text);
}

#[test]
fn rejected_patches_leave_title_score_and_revision_untouched() {
    let mut doc = loaded();
    let before = save(&doc);
    let id = doc.score_targets()[1].id.clone();
    let other = loaded();
    let foreign = other.score_targets()[1].id.clone();
    let old = doc.patch(Some(id.clone()), edit());
    assert!(
        doc.load_xml(XML, "../../../fixtures/targets.blue", "shared")
            .ok
    );
    let current = doc.score_targets()[1].id.clone();
    let mut invalid = doc.patch(Some(current.clone()), edit());
    invalid.edit.score_text = Some("\0".into());
    for (patch, error) in [
        (old, EditError::WrongDocument),
        (invalid, EditError::InvalidProjectText),
        (
            other.patch(Some(foreign.clone()), edit()),
            EditError::WrongDocument,
        ),
        (
            doc.patch(Some(foreign), edit()),
            EditError::InvalidScoreTarget,
        ),
        (doc.patch(Some(id), edit()), EditError::InvalidScoreTarget),
        (doc.patch(None, edit()), EditError::MissingScoreTarget),
        (
            doc.patch(Some(format!("{current}0")), edit()),
            EditError::MissingScoreTarget,
        ),
    ] {
        assert_eq!(doc.apply_patch(patch).unwrap_err(), error);
        assert_eq!(save(&doc), before);
        assert_eq!(doc.revision(), 0);
    }
    let stale = doc.patch(Some(current), edit());
    doc.edit(edit()).unwrap();
    assert_eq!(
        doc.apply_patch(stale).unwrap_err(),
        EditError::StaleRevision
    );
    assert_eq!(doc.score_targets()[1].text, "i1 0 2 550 0.2");
}

#[test]
fn only_history_inverses_are_refreshed_for_chained_replay() {
    let mut doc = loaded();
    let original = save(&doc);
    let targets = doc.score_targets();
    let first = doc.patch(Some(targets[0].id.clone()), edit());
    let stale = first.clone();
    let mut undo_first = doc.apply_patch(first).unwrap();
    let second = doc.patch(Some(targets[1].id.clone()), edit());
    let undo_second = doc.apply_patch(second).unwrap();
    let final_xml = save(&doc);
    let mut redo_second = doc.apply_patch(undo_second).unwrap();
    assert!(doc.apply_patch(undo_first.clone()).is_err());
    undo_first.revision = doc.revision();
    let redo_first = doc.apply_patch(undo_first).unwrap();
    assert_eq!(save(&doc), original);
    assert_eq!(
        doc.apply_patch(stale).unwrap_err(),
        EditError::StaleRevision
    );
    doc.apply_patch(redo_first).unwrap();
    redo_second.revision = doc.revision();
    doc.apply_patch(redo_second).unwrap();
    assert_eq!(save(&doc), final_xml);
    assert_eq!(doc.revision(), 6);
}

#[test]
fn transport_is_atomic_and_reversible() {
    use blue_data::project::RenderRange;
    let mut doc = loaded();
    let before = save(&doc);
    let csd = doc.to_csd().unwrap();
    let view = doc.transport().unwrap();
    assert_eq!(view.snap_beat(1.2), 1.2);
    assert_eq!(view.next_marker(), Some(4.));
    assert_eq!(view.previous_marker(), None);
    let mut patch = view.patch;
    assert!(loaded().apply_transport(patch.clone()).is_err());
    for (start, end) in [
        (2., 1.),
        (-1., 2.),
        (f64::NAN, -1.),
        (0., f64::INFINITY),
        (0., -2.),
    ] {
        patch.range = RenderRange {
            start,
            end,
            looping: true,
        };
        assert!(doc.apply_transport(patch.clone()).is_err());
        assert_eq!(save(&doc), before);
    }
    patch.range = RenderRange {
        start: 1.,
        end: 3.,
        looping: true,
    };
    let undo = doc.apply_transport(patch.clone()).unwrap();
    assert!(doc.apply_transport(patch).is_err());
    let edited = save(&doc);
    assert_ne!(csd, doc.to_csd().unwrap());
    assert_eq!(doc.transport().unwrap().previous_marker(), Some(0.));
    let redo = doc.apply_transport(undo).unwrap();
    assert_eq!(save(&doc), before);
    assert_eq!(doc.to_csd().unwrap(), csd);
    doc.apply_transport(redo).unwrap();
    assert_eq!(save(&doc), edited);
    let mut copy = loaded();
    assert!(copy.load_xml(&edited, "edited", "reload").ok);
    assert_eq!(save(&copy), edited);
}

#[test]
fn transport_uses_project_clock_and_markers() {
    let xml=XML.replacen("<score>",r#"<markersList><marker name="B" time="3"/><marker name="A" time="1"/></markersList><renderStartTime>2</renderStartTime><score><timeState><snapEnabled>true</snapEnabled><snapValue>ONE_SECOND</snapValue></timeState><timeContext><tempoMap><enabled>true</enabled><beatTempoPair beat="0" tempo="120"/></tempoMap></timeContext>"#,1);
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "clock", "clock");
    assert!(report.ok, "{report:?}");
    let view = doc.transport().unwrap();
    assert_eq!(view.seconds_at(4.), 2.);
    assert_eq!(view.beat_at(2.), 4.);
    assert_eq!(view.snap_beat(3.), 4.);
    assert_eq!(view.previous_marker(), Some(1.));
    assert_eq!(view.next_marker(), Some(3.));
}

fn with_timing(global: &str, timing: &str) -> ProjectDocument {
    let xml = XML.replacen("<score>", &format!("{global}<score>{timing}"), 1);
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(&xml, "timing.blue", "timing");
    assert!(report.ok, "{report:?}");
    doc
}

#[test]
fn score_grid_uses_initial_bpm_but_playback_integrates_beat_duration() {
    let mut doc = with_timing(
        "",
        r#"
        <timeState><snapEnabled>true</snapEnabled><snapValue>ONE_SECOND</snapValue></timeState>
        <timeContext><tempoMap><enabled>true</enabled>
            <tempoPoint beat="0" tempo="60" curve="LINEAR"/>
            <tempoPoint beat="4" tempo="120"/>
        </tempoMap></timeContext>"#,
    );
    let t = doc.transport().unwrap();
    // ScorePanel passes the first BPM to both the marker and ruler rows.
    // Interpolating the BPM at the cursor would put this at 1.5 beats.
    assert_eq!(t.snap_beat(2.), 2.);
    assert_eq!(t.snap_beat_at_scale(2.4, 100.), 2.);
    assert_eq!(t.seconds_at(2.), 1.75);
    assert_eq!(t.playhead(1.75), 2.);
    let mut patch = t.patch;
    patch.range.start = 1.;
    patch.range.end = 1.;
    doc.apply_transport(patch).unwrap();
    let equal = doc.to_csd().unwrap();
    let mut patch = doc.transport().unwrap().patch;
    patch.range.end = -1.;
    doc.apply_transport(patch).unwrap();
    assert_eq!(equal, doc.to_csd().unwrap());
}

#[test]
fn score_grid_keeps_the_authored_first_tempo_when_playback_ignores_the_map() {
    let doc = with_timing(
        "",
        r#"<timeState><snapEnabled>true</snapEnabled><snapValue>ONE_SECOND</snapValue></timeState>
    <timeContext><tempoMap><enabled>false</enabled><tempoPoint beat="0" tempo="120"/></tempoMap></timeContext>"#,
    );
    let transport = doc.transport().unwrap();
    assert_eq!(transport.snap_beat(1.), 2.);
    assert_eq!(transport.seconds_at(1.), 1.);
}

#[test]
fn playhead_accounts_for_late_first_tempo_and_global_score() {
    let late = with_timing(
        "",
        r#"<timeContext><tempoMap><enabled>true</enabled>
        <tempoPoint beat="2" tempo="120" curve="LINEAR"/>
        <tempoPoint beat="6" tempo="60"/>
        </tempoMap></timeContext>"#,
    );
    let t = late.transport().unwrap();
    assert_eq!(t.seconds_at(0.), 0.);
    assert_eq!(t.playhead(1.), 2.);
    let global = with_timing(
        "<globalOrcSco><globalSco>t 0 120</globalSco></globalOrcSco>",
        "",
    );
    assert!(global.to_csd().unwrap().contains("t 0 120"));
    assert_eq!(global.transport().unwrap().playhead(1.), 2.);
    let ramp = with_timing(
        "<globalOrcSco><globalSco>t 0 60 4 120</globalSco></globalOrcSco><renderStartTime>1</renderStartTime>",
        "",
    );
    assert_eq!(ramp.transport().unwrap().playhead(1.75), 3.);
}

#[test]
fn transport_patch_requires_named_fields_at_both_levels() {
    use blue_data::project::TransportPatch;
    for invalid in [
        r#"["id",0,{"start":1,"end":2,"looping":true}]"#,
        r#"{"document":"id","revision":0,"range":[1,2,true]}"#,
        r#"{"document":"id","revision":0,"range":{"start":1,"end":2,"end":3,"looping":true}}"#,
    ] {
        assert!(serde_json::from_str::<TransportPatch>(invalid).is_err());
    }
}

#[test]
fn text_edits_and_patch_envelopes_require_named_fields() {
    use blue_data::project::ProjectPatch;
    for invalid in [
        r#"["Title",null,null]"#,
        r#"{"score_text":"bad"}"#,
        r#"{"unknown":null}"#,
    ] {
        assert!(
            serde_json::from_str::<ProjectEdit>(invalid).is_err(),
            "{invalid}"
        );
    }
    for invalid in [
        r#"["doc",0,null,{"title":"Title"}]"#,
        r#"{"document":"doc","revision":0,"edit":["Title",null,null]}"#,
        r#"{"document":"doc","revision":0,"edit":{},"other":1}"#,
    ] {
        assert!(
            serde_json::from_str::<ProjectPatch>(invalid).is_err(),
            "{invalid}"
        );
    }
    let patch: ProjectPatch =
        serde_json::from_str(r#"{"document":"doc","revision":0,"edit":{"scoreText":"i1 0 1"}}"#)
            .unwrap();
    assert_eq!(patch.edit.score_text.as_deref(), Some("i1 0 1"));
    assert_eq!(patch.target, None);
    assert_eq!(
        serde_json::from_str::<ProjectEdit>("{}").unwrap(),
        ProjectEdit::default()
    );
}
