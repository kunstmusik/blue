use blue_data::project::{
    ChangeKind, EditError, InstrumentEdit, ProjectDocument, ProjectEdit, ProjectOperation,
};

fn opened() -> ProjectDocument {
    let mut d = ProjectDocument::default();
    assert!(
        d.load_xml(
            include_str!("../../../fixtures/targets.blue"),
            "edit",
            "fresh"
        )
        .ok
    );
    d
}

fn text(d: &ProjectDocument, title: &str) -> ProjectOperation {
    ProjectOperation::Text(d.patch(
        None,
        ProjectEdit {
            title: Some(title.to_owned()),
            score_text: None,
            instrument: None,
        },
    ))
}
fn original(d: &ProjectDocument) -> String {
    d.project().unwrap().save_xml()
}

#[test]
fn travel_revisits_history_state_without_accepting_old_revisions() {
    let mut d = opened();
    let initial = d.history_state();
    let xml = original(&d);
    let renamed = d.submit(text(&d, "A")).unwrap().unwrap();
    let checkpoint = d.history_state();
    let stale = text(&d, "A");
    let mut cue = d.transport().unwrap().patch;
    cue.range.start = 1.;
    let moved = d.submit(ProjectOperation::Transport(cue)).unwrap().unwrap();
    assert_eq!(moved.kind, ChangeKind::Transport);
    assert_eq!(
        d.replay(&renamed.inverse).unwrap_err(),
        EditError::HistoryStateMismatch
    );
    let redo = d.replay(&moved.inverse).unwrap();
    assert_eq!(d.history_state(), checkpoint);
    assert_eq!(d.revision(), 3);
    assert_eq!(d.submit(stale).unwrap_err(), EditError::StaleRevision);
    assert!(d.submit(text(&d, "A")).unwrap().is_none());
    assert_eq!(d.revision(), 3);
    let undo = d.replay(&redo.inverse).unwrap();
    d.replay(&undo.inverse).unwrap();
    d.replay(&renamed.inverse).unwrap();
    assert_eq!(d.history_state(), initial);
    assert_eq!(original(&d), xml);
    d.submit(text(&d, "A")).unwrap();
    assert_ne!(d.history_state(), checkpoint);
    assert!(d.replay(&redo.inverse).is_err());
}

#[test]
fn identical_fields_still_validate_and_legacy_patches_keep_their_revision_contract() {
    let mut d = opened();
    let mut p = d.transport().unwrap().patch;
    assert!(
        d.submit(ProjectOperation::Transport(p.clone()))
            .unwrap()
            .is_none()
    );
    assert_eq!(d.revision(), 0);
    p = d.apply_transport(p).unwrap();
    assert_eq!(p.revision, 1);
    let ProjectOperation::Text(mut title) = text(&d, "Two phrases") else {
        unreachable!()
    };
    let state = d.history_state();
    assert!(
        d.submit(ProjectOperation::Text(title.clone()))
            .unwrap()
            .is_none()
    );
    assert_eq!(state, d.history_state());
    title.target = Some("missing".into());
    assert_eq!(
        d.submit(ProjectOperation::Text(title.clone())).unwrap_err(),
        EditError::InvalidScoreTarget
    );
    assert_eq!(state, d.history_state());
    title.target = None;
    let inverse = d.apply_patch(title).unwrap();
    assert_eq!(inverse.revision, 2);
    assert_ne!(state, d.history_state());
}

#[test]
fn combined_changes_are_atomic_and_only_replay_at_their_own_successor() {
    let mut d = opened();
    let mut branch = d.clone();
    let score = d.score_targets().remove(1);
    let voice = d.instrument_targets().remove(0);
    let xml = original(&d);
    let mut patch = d.patch(
        Some(score.id),
        ProjectEdit {
            title: Some("A".into()),
            score_text: Some("i1 0 1 440 0.3".into()),
            instrument: Some(InstrumentEdit {
                target: voice.id,
                text: "bad\0".into(),
                ..Default::default()
            }),
        },
    );
    assert_eq!(
        d.submit(ProjectOperation::Text(patch.clone())).unwrap_err(),
        EditError::InvalidProjectText
    );
    assert_eq!(xml, original(&d));
    assert_eq!(d.revision(), 0);
    patch.edit.instrument.as_mut().unwrap().text = voice.text.unwrap();
    let applied = d.submit(ProjectOperation::Text(patch)).unwrap().unwrap();
    assert_eq!(
        applied.kind,
        ChangeKind::Text {
            title: true,
            score: true,
            instrument: false
        }
    );
    branch.submit(text(&branch, "A")).unwrap();
    assert!(branch.replay(&applied.inverse).is_err());
    d.replay(&applied.inverse).unwrap();
    assert_eq!(xml, original(&d));
}

#[test]
fn redo_cannot_switch_to_a_discarded_branch_at_the_same_checkpoint() {
    let mut d = opened();
    let a = d.submit(text(&d, "A")).unwrap().unwrap();
    let checkpoint = d.history_state();
    let b = d.submit(text(&d, "B")).unwrap().unwrap();
    let redo_b = d.replay(&b.inverse).unwrap();
    let old_a = d.replay(&a.inverse).unwrap();
    let undo_a = d.replay(&old_a.inverse).unwrap();
    let c = d.submit(text(&d, "C")).unwrap().unwrap();
    let redo_c = d.replay(&c.inverse).unwrap();
    assert_eq!(d.history_state(), checkpoint);
    let revision = d.revision();
    assert_eq!(
        d.replay(&redo_b.inverse).unwrap_err(),
        EditError::RedoUnavailable
    );
    assert_eq!(d.revision(), revision);
    let redo_a = d.replay(&undo_a.inverse).unwrap();
    assert!(d.replay(&old_a.inverse).is_err());
    d.replay(&redo_a.inverse).unwrap();
    d.replay(&redo_c.inverse).unwrap();
    assert_eq!(d.project().unwrap().view().title, "C");
}

#[test]
fn raw_transport_swaps_even_equivalent_signed_zeros() {
    let mut d = opened();
    let mut patch = d.transport().unwrap().patch;
    assert_eq!(patch.range.start.to_bits(), 0);
    patch.range.start = -0.;
    assert!(
        d.submit(ProjectOperation::Transport(patch.clone()))
            .unwrap()
            .is_none()
    );
    let inverse = d.apply_transport(patch).unwrap();
    assert_eq!(inverse.range.start.to_bits(), 0);
    assert_eq!(
        d.transport().unwrap().patch.range.start.to_bits(),
        (-0_f64).to_bits()
    );
}

#[test]
fn foreign_history_is_distinct_from_stale_local_history() {
    let mut first = opened();
    let mut other = opened();
    let undo = first
        .submit(text(&first, "First"))
        .unwrap()
        .unwrap()
        .inverse;
    let before = original(&other);
    let revision = other.revision();
    assert_eq!(other.replay(&undo).unwrap_err(), EditError::WrongDocument);
    assert_eq!(other.revision(), revision);
    assert_eq!(original(&other), before);
    first.replay(&undo).unwrap();
    assert_eq!(
        first.replay(&undo).unwrap_err(),
        EditError::HistoryStateMismatch
    );
}
