use super::{
    Entity, FIRST, ProjectDocument, ProjectEditor, VisualTestContext, click, drag, keys, point, px,
    read, shortcut,
};

pub(super) fn author(view: &mut VisualTestContext, project: &Entity<ProjectEditor>) {
    let xml = |doc: &ProjectDocument| doc.project().unwrap().save_xml();
    let original = read(view, project, xml);
    click(view, "timeline-automation-0-0");
    // The two generic instruments have no controls. Mixer lists Channels, then Master.
    for key in ["down", "down", "right"] {
        keys(view, key);
    }
    click(view, "timeline-automation-item-dB");
    read(view, project, |doc| check_points(doc, &[(0., 0.)]));
    shortcut(view, "z");
    assert_eq!(read(view, project, xml), original);
    view.read(|cx| assert!(!project.read(cx).history().unwrap().dirty()));
    shortcut(view, "shift-z");
    read(view, project, |doc| check_points(doc, &[(0., 0.)]));

    let beat = view.debug_bounds(FIRST).unwrap().size.width / 4.;
    click(view, "score-mode-single-line");
    let lane = view.debug_bounds("timeline-lane-0-0").unwrap();
    // The Master fader runs from +12 to -96 dB inside the five-unit point margins.
    for (time, db) in [(2., -6.), (3., 0.)] {
        let x = lane.left() + beat * time;
        let y = lane.top() + px(5.) + (lane.size.height - px(10.)) * ((12. - db) / 108.);
        let at = point(x, y);
        drag(view, at, at, false);
        view.read(|cx| {
            assert_eq!(
                project.read(cx).history().unwrap().undo_label(),
                Some("Add Automation Point")
            );
        });
    }
    read(view, project, |doc| check(doc, false));
    let edited = read(view, project, xml);
    shortcut(view, "z");
    read(view, project, |doc| {
        check_points(doc, &[(0., 0.), (2., -6.)])
    });
    shortcut(view, "shift-z");
    assert_eq!(read(view, project, xml), edited);
    click(view, "score-mode-score");
}

pub(super) fn check(doc: &ProjectDocument, edited: bool) {
    let db = if edited { -3. } else { -6. };
    check_points(doc, &[(0., 0.), (2., db), (3., 0.)]);
}

fn check_points(doc: &ProjectDocument, expected: &[(f64, f64)]) {
    let groups = doc.keyed_score_timeline();
    let rhythm = &groups[0].layers[0];
    assert_eq!(rhythm.objects[0].name, "PatternObject");
    let snapshot = doc.automation_snapshot();
    let row = snapshot
        .layers
        .iter()
        .find(|layer| layer.id == rhythm.key.to_opaque_id())
        .unwrap();
    let [id] = row.ids.as_slice() else {
        panic!("expected one automation lane on the Pattern layer")
    };
    assert_eq!(row.selected, 0);
    let gain = snapshot.parameters.iter().find(|p| &p.id == id).unwrap();
    assert_eq!(gain.path, ["Mixer", "Master"]);
    assert_eq!(gain.name, "Volume");
    assert!(gain.enabled);
    assert_eq!(gain.curve, "LINEAR");
    assert_eq!(gain.points.len(), expected.len(), "{:?}", gain.points);
    for (&(time, db), &(beat, value)) in gain.points.iter().zip(expected) {
        assert_eq!(time, beat);
        // Allow subpixel rounding from the pointer's single-precision window position.
        assert!((db - value).abs() < 0.001, "{db} dB at beat {time}");
    }
}
