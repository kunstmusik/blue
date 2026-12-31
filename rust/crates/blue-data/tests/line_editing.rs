use blue_data::project::{
    ChangeKind, EditError, NamedScoreLine, ObjectPropertiesKind, ProjectDocument, ProjectOperation,
    ScoreLine, ScoreLinePoint as Point, SoundObjectContent as Content, SoundObjectEdit,
    SoundObjectPatch, StructureChange, StructureEdit, ZakScoreLine,
};
use serde_json::json;

const PROJECT: &str = include_str!("../../../fixtures/targets.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "lines.blue", "lines");
    assert!(report.ok, "{report:?}");
    doc
}

fn xml(doc: &ProjectDocument) -> String {
    doc.project().unwrap().checked_save_xml().unwrap()
}

fn create(doc: &mut ProjectDocument, kind: ObjectPropertiesKind, start: f64) -> String {
    let layer = doc.editable_score_layers()[0].id.clone();
    let edit = match kind {
        ObjectPropertiesKind::LineObject => StructureEdit::CreateLineObject { layer, start },
        ObjectPropertiesKind::ZakLineObject => StructureEdit::CreateZakLineObject { layer, start },
        _ => panic!("expected a line object kind"),
    };
    let change = doc
        .submit(ProjectOperation::Structure(doc.structure_patch(edit)))
        .unwrap()
        .unwrap();
    let ChangeKind::Structure(StructureChange::Added { target }) = change.kind else {
        panic!("expected an added placement");
    };
    assert_eq!(doc.object_properties(&target).unwrap().kind, kind);
    target
}

fn patch(doc: &ProjectDocument, target: &str, content: Content) -> SoundObjectPatch {
    doc.sound_object_patch(target.into(), SoundObjectEdit::SetContent { content })
}

fn line() -> ScoreLine {
    ScoreLine {
        min: 0.,
        max: 1.,
        resolution: "0.010".into(),
        color: 0x20dd00,
        right_bound: true,
        end_points_linked: true,
        points: vec![
            Point { x: 0., y: 0.5 },
            Point { x: 0.25, y: 0.25 },
            Point { x: 0.25, y: 0.75 },
            Point { x: 1., y: 0.5 },
        ],
    }
}

fn named(name: &str, line: ScoreLine) -> Content {
    Content::LineObject {
        lines: vec![NamedScoreLine {
            name: name.into(),
            line,
        }],
    }
}

#[test]
fn creates_both_types_and_round_trips_canonical_lines_with_undo() {
    let initial_line = ScoreLine::authored(36);
    assert_eq!(initial_line.color, 0x68228b);
    assert_eq!(
        initial_line.points,
        [Point { x: 0., y: 0.5 }, Point { x: 1., y: 0.5 }]
    );
    assert!(initial_line.right_bound && !initial_line.end_points_linked);
    assert_eq!(initial_line.resolution, "-1");
    let mut doc = load(PROJECT);
    let id = create(&mut doc, ObjectPropertiesKind::LineObject, 0.5);
    assert_eq!(
        doc.sound_object_content(&id).unwrap(),
        Content::LineObject { lines: vec![] }
    );
    let content = named("curve_0", line());
    let savepoint = doc.history_state();
    let initial_xml = xml(&doc);
    let change = doc
        .submit(ProjectOperation::SoundObject(patch(
            &doc,
            &id,
            content.clone(),
        )))
        .unwrap()
        .unwrap();
    assert_eq!(change.kind, ChangeKind::SoundObject);
    let saved = xml(&doc);
    assert_eq!(doc.sound_object_content(&id).unwrap(), content);
    assert!(saved.contains("bdresolution=\"0.010\""));
    assert!(doc.to_csd().unwrap().contains("gkcurve_0"));
    let undo = doc.replay(&change.inverse).unwrap();
    assert_eq!(doc.history_state(), savepoint);
    assert_eq!(xml(&doc), initial_xml);
    let rev = doc.revision();
    let bad = named("invalid-name", line());
    assert_eq!(
        doc.submit(ProjectOperation::SoundObject(patch(&doc, &id, bad)))
            .unwrap_err(),
        EditError::InvalidScoreLineIdentity
    );
    assert_eq!(doc.revision(), rev);
    doc.replay(&undo.inverse).unwrap();
    assert_eq!(xml(&doc), saved);

    let zak = create(&mut doc, ObjectPropertiesKind::ZakLineObject, 2.);
    assert_eq!(
        doc.sound_object_content(&zak).unwrap(),
        Content::ZakLineObject {
            zak_space: 0,
            lines: vec![]
        }
    );
    let content = Content::ZakLineObject {
        zak_space: 8,
        lines: vec![ZakScoreLine {
            channel: 2,
            line: line(),
        }],
    };
    doc.submit(ProjectOperation::SoundObject(patch(
        &doc,
        &zak,
        content.clone(),
    )))
    .unwrap()
    .unwrap();
    let saved = xml(&doc);
    let mut reopened = load(&saved);
    let target = reopened
        .object_properties_targets()
        .into_iter()
        .find(|target| target.kind == ObjectPropertiesKind::ZakLineObject)
        .unwrap()
        .id;
    assert_eq!(reopened.sound_object_content(&target).unwrap(), content);
    assert_eq!(xml(&reopened), saved);
    let csd = reopened.to_csd().unwrap();
    assert!(csd.contains("zkw kline, 2"));
    assert_eq!(doc.to_csd().unwrap(), csd);

    let remove = reopened.structure_patch(StructureEdit::Delete {
        target: target.clone(),
    });
    let removed = reopened
        .submit(ProjectOperation::Structure(remove))
        .unwrap()
        .unwrap();
    assert_eq!(
        reopened.sound_object_content(&target).unwrap_err(),
        EditError::MissingSoundObjectTarget
    );
    assert!(!reopened.to_csd().unwrap().contains("zkw kline, 2"));
    reopened.replay(&removed.inverse).unwrap();
    assert_eq!(reopened.sound_object_content(&target).unwrap(), content);
    assert_eq!(reopened.to_csd().unwrap(), csd);
}

#[test]
fn validates_bounds_resolution_endpoints_and_unique_identities_atomically() {
    let mut doc = load(PROJECT);
    let id = create(&mut doc, ObjectPropertiesKind::LineObject, 0.);
    let content = named("line0", line());
    doc.submit(ProjectOperation::SoundObject(patch(
        &doc,
        &id,
        content.clone(),
    )))
    .unwrap()
    .unwrap();
    let rev = doc.revision();
    let saved = xml(&doc);
    let mut same = line();
    same.resolution = "+0.010".into();
    assert!(
        doc.submit(ProjectOperation::SoundObject(patch(
            &doc,
            &id,
            named("line0", same)
        )))
        .unwrap()
        .is_none()
    );

    for (make, failure) in [
        (
            |line: &mut ScoreLine| line.max = 0.,
            EditError::InvalidScoreLineBounds,
        ),
        (
            |line| line.resolution = "NaN".into(),
            EditError::InvalidScoreLineResolution,
        ),
        (
            |line| line.resolution = "-2".into(),
            EditError::InvalidScoreLineResolution,
        ),
        (
            |line| line.points[1].y = f64::NAN,
            EditError::InvalidScoreLinePoints,
        ),
        (
            |line| line.points.swap(0, 1),
            EditError::InvalidScoreLinePoints,
        ),
        (
            |line| line.points[1].y = 1.1,
            EditError::InvalidScoreLinePoints,
        ),
        (
            |line| line.points[0].x = 0.1,
            EditError::InvalidScoreLineEndpoints,
        ),
        (
            |line| line.points[3].x = 0.9,
            EditError::InvalidScoreLineEndpoints,
        ),
        (
            |line| line.points[3].y = 0.55,
            EditError::InvalidScoreLineEndpoints,
        ),
        (
            |line| line.points.clear(),
            EditError::InvalidScoreLineEndpoints,
        ),
        (
            |line| {
                line.max = 0.6;
                line.points.insert(2, line.points[2]);
            },
            EditError::InvalidScoreLinePoints,
        ),
    ] as [(fn(&mut ScoreLine), EditError); 11]
    {
        let mut candidate = line();
        make(&mut candidate);
        let change = patch(&doc, &id, named("line0", candidate));
        assert_eq!(
            doc.submit(ProjectOperation::SoundObject(change))
                .unwrap_err(),
            failure
        );
        assert_eq!(doc.revision(), rev);
        assert_eq!(xml(&doc), saved);
    }
    let Content::LineObject { mut lines } = content else {
        unreachable!()
    };
    lines.push(lines[0].clone());
    let op = patch(&doc, &id, Content::LineObject { lines });
    assert_eq!(
        doc.submit(ProjectOperation::SoundObject(op)).unwrap_err(),
        EditError::InvalidScoreLineIdentity
    );

    let id = create(&mut doc, ObjectPropertiesKind::ZakLineObject, 0.);
    let row = ZakScoreLine {
        channel: 0,
        line: line(),
    };
    for (zak_space, lines, error) in [
        (-1, vec![row.clone()], EditError::InvalidZakSpace),
        (
            2,
            vec![row.clone(), row],
            EditError::InvalidScoreLineIdentity,
        ),
        (
            2,
            vec![ZakScoreLine {
                channel: i64::from(i32::MAX) + 1,
                line: line(),
            }],
            EditError::InvalidScoreLineIdentity,
        ),
    ] {
        let op = patch(&doc, &id, Content::ZakLineObject { zak_space, lines });
        assert_eq!(
            doc.submit(ProjectOperation::SoundObject(op)).unwrap_err(),
            error
        );
    }
}

#[test]
fn editing_one_line_preserves_legacy_fields_and_rejects_unrelated_targets() {
    let old = r#"<soundObject type="blue.soundObject.LineObject">
        <line name="legacy name" min="0" max="1" bdresolution="-2"
              rightBound="true" endPointsLinked="true">
          <points>0.2,0 0.2,1 0.9,0.75</points>
        </line>
      </soundObject>"#;
    let mut doc = load(&PROJECT.replace(
        "      </soundLayer>\n    </soundObject>",
        &format!("{old}</soundLayer>\n    </soundObject>"),
    ));
    let target = doc
        .object_properties_targets()
        .into_iter()
        .find(|target| target.kind == ObjectPropertiesKind::LineObject)
        .unwrap()
        .id;
    let before = xml(&doc);
    let initial = doc.sound_object_content(&target).unwrap();
    let Content::LineObject { mut lines } = initial.clone() else {
        unreachable!()
    };
    let legacy = lines[0].line.clone();
    lines[0].name = "renamed".into();
    lines.push(NamedScoreLine {
        name: "new_line".into(),
        line: line(),
    });
    let op = patch(&doc, &target, Content::LineObject { lines });
    let result = doc
        .submit(ProjectOperation::SoundObject(op))
        .unwrap()
        .unwrap();
    let Content::LineObject { lines } = doc.sound_object_content(&target).unwrap() else {
        unreachable!()
    };
    assert_eq!(lines[0].line, legacy);
    assert_eq!(lines[0].name, "renamed");
    doc.replay(&result.inverse).unwrap();
    assert_eq!(doc.sound_object_content(&target).unwrap(), initial);
    assert_eq!(xml(&doc), before);

    let comment_or_phrase = doc.object_properties_targets()[0].id.clone();
    let op = patch(&doc, &comment_or_phrase, named("other", line()));
    assert_eq!(
        doc.submit(ProjectOperation::SoundObject(op)).unwrap_err(),
        EditError::UnsupportedSoundObjectContent
    );
}

#[test]
fn wire_requires_named_lines_values_and_points() {
    let mut doc = load(PROJECT);
    let target = create(&mut doc, ObjectPropertiesKind::LineObject, 0.);
    let wire = serde_json::to_value(patch(&doc, &target, named("line0", line()))).unwrap();
    assert!(serde_json::from_value::<SoundObjectPatch>(wire.clone()).is_ok());
    for (pointer, bad) in [
        ("/op/content/lines/0/line/points/0", json!([0, 0.5])),
        (
            "/op/content/lines/0/line",
            json!([0, 1, "0.1", 0, true, true, []]),
        ),
        ("/op/content/lines/0", json!(["line0", {}])),
        (
            "/op/content/lines/0/line/points/1",
            json!({"x": 0, "y": 0.5, "z": 1}),
        ),
    ] {
        let mut invalid = wire.clone();
        *invalid.pointer_mut(pointer).unwrap() = bad;
        assert!(
            serde_json::from_value::<SoundObjectPatch>(invalid).is_err(),
            "{pointer}"
        );
    }
}
