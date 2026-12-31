use super::*;
use blue_data::project::ProjectEdit;
use std::fs;

use crate::test_support::SINE;

fn base(session: &ProjectSession) -> ProjectPatch {
    let doc = session.document().unwrap();
    let score = doc.score_targets().remove(0);
    doc.patch(
        Some(score.id),
        ProjectEdit {
            title: Some(doc.project().unwrap().view().title.into()),
            score_text: Some(score.text),
            instrument: None,
        },
    )
}

fn text<'a>(base: &'a ProjectPatch, title: &str) -> Edit<'a> {
    Edit::Text {
        base,
        title: title.into(),
        score: base.edit.score_text.clone().unwrap(),
        instrument: None,
        code: Vec::new(),
        tracks: Vec::new(),
    }
}

fn current_title(base: &ProjectPatch) -> &str {
    base.edit.title.as_deref().unwrap()
}

fn xml(session: &ProjectSession) -> String {
    session.document().unwrap().project().unwrap().save_xml()
}

fn two_tracks(path: &Path) -> ProjectSession {
    use blue_data::project::{LayerEdit, TrackInstrumentKind};
    let start = SINE.find("<score").unwrap();
    let end = SINE.rfind("</score>").unwrap() + "</score>".len();
    let xml = format!(
        r#"{}<score><trackLayerGroup uniqueId="tracks"><tracks>
                <track name="One" uniqueId="one"></track><track name="Two" uniqueId="two"></track>
                </tracks></trackLayerGroup></score>{}"#,
        &SINE[..start],
        &SINE[end..]
    );
    fs::write(path, xml).unwrap();
    let mut session = ProjectSession::open(path.to_owned(), true, None, None);
    let layers = session.document().unwrap().score_layer_targets();
    for layer in &layers {
        let document = session.document().unwrap();
        let instrument = TrackInstrumentKind::Generic;
        let patch = document.layer_patch(layer.id.clone(), LayerEdit::NewInstrument { instrument });
        let operation = ProjectOperation::Layer(patch);
        let edit = Edit::Operation(operation, "New Track Instrument", None);
        session.execute(edit, Some(Save::Existing), || {}).unwrap();
    }
    session
}

fn track_edits(session: &ProjectSession) -> Vec<(InstrumentEdit, InstrumentEdit)> {
    let layers = session.document().unwrap().score_layer_targets();
    let draft = |row: usize, text: &str, comment: &str| {
        let document = session.document().unwrap();
        let now = document.track_instrument_target(&layers[row].id).unwrap();
        let before = InstrumentEdit {
            target: layers[row].id.clone(),
            text: now.text.unwrap(),
            comment: now.comment,
            global_orc: now.global_orc,
            global_sco: now.global_sco,
            ..Default::default()
        };
        let mut next = before.clone();
        (next.text, next.comment) = (text.into(), Some(comment.into()));
        (before, next)
    };
    vec![draft(0, "outs 0, 0", ""), draft(1, "", "a note")]
}

fn track_base(session: &ProjectSession) -> ProjectPatch {
    let document = session.document().unwrap();
    document.patch(
        None,
        ProjectEdit {
            title: Some(document.project().unwrap().view().title.to_owned()),
            ..Default::default()
        },
    )
}

#[test]
fn rejected_linked_group_removal_keeps_the_selection_savepoint_and_redo() {
    use blue_data::project::{EditError, StructureEdit};

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tracks.blue");
    let source = include_str!("../../../../../rust/fixtures/mixer-track-audio-interleaved.blue")
        .replace(
            "</channelListGroups>",
            r#"<channelList listName="Duplicate" association="track-audio"/></channelListGroups>"#,
        );
    fs::write(&path, source).unwrap();
    let mut session = ProjectSession::open(path, true, None, None);
    let initial = base(&session);
    let selected = vec![initial.target.clone().unwrap()];
    assert_eq!(selected[0], session.targets[0].id);
    session.selected = selected.clone();
    let saved = session.history().unwrap().state();
    session
        .execute(text(&initial, "Edited"), None, || {})
        .unwrap();
    let edited = session.history().unwrap().state();
    session.execute(Edit::Undo, None, || {}).unwrap();
    let history = session.history().unwrap();
    assert!(!history.dirty());
    assert_eq!(history.state(), saved);
    assert_eq!(history.redo_label(), Some("Rename project"));
    let position = history.position();
    let doc = history.document();
    let revision = doc.revision();
    let before = xml(&session);
    let group = doc.keyed_score_timeline()[0].key.to_opaque_id();
    let patch = doc.structure_patch(StructureEdit::RemoveGroup { group });
    let edit = Edit::Operation(ProjectOperation::Structure(patch), "Remove Group", None);
    assert!(matches!(
        session.execute(edit, None, || panic!("reconciled a rejected removal")),
        Err(CommandError::Edit(EditError::InvalidMixerGroupAssociation))
    ));
    let history = session.history().unwrap();
    assert!(history.position() == position);
    assert!(!history.dirty());
    assert_eq!(history.state(), saved);
    assert_eq!(history.document().revision(), revision);
    assert_eq!(history.redo_label(), Some("Rename project"));
    assert_eq!(xml(&session), before);
    assert_eq!(session.selected, selected);
    session.execute(Edit::Redo, None, || {}).unwrap();
    assert_eq!(session.history().unwrap().state(), edited);
    assert!(session.history().unwrap().dirty());
    assert_eq!(session.selected, selected);
}

#[test]
fn rejected_or_unchanged_drafts_preserve_redo_and_skip_playback() {
    use blue_data::project::{EditError, ProjectCodeField};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tracks.blue");
    let mut session = two_tracks(&path);
    let first = track_base(&session);
    let edit = |base, title, code, tracks| Edit::Text {
        base,
        title,
        score: String::new(),
        instrument: None,
        code,
        tracks,
    };
    session
        .execute(edit(&first, "seed".into(), vec![], vec![]), None, || {})
        .unwrap();
    session.execute(Edit::Undo, None, || {}).unwrap();
    let base = track_base(&session);
    let original = xml(&session);
    let disk = fs::read(&path).unwrap();
    let position = session.history().unwrap().position();
    let state = session.history().unwrap().state();
    let code = session
        .document()
        .unwrap()
        .project_code_patch(ProjectCodeField::Tables, "f 21 0 1024 10 1".into());
    for invalid in 0..4 {
        let mut title = "new title".to_owned();
        let mut code = code.clone();
        let mut tracks = track_edits(&session);
        match invalid {
            0 => title.push('\0'),
            1 => code.text.push('\0'),
            i => tracks[i - 2].1.text.push('\u{1}'),
        }
        let attempt = edit(&base, title, vec![code], tracks);
        assert!(matches!(
            session.execute_with_playback(attempt, Some(Save::Existing), |_| panic!(
                "reconciled a rejected edit"
            )),
            Err(CommandError::Edit(EditError::InvalidProjectText))
        ));
        assert!(session.history().unwrap().position() == position);
        assert!(session.history().unwrap().state() == state);
        assert_eq!(xml(&session), original);
        assert_eq!(fs::read(&path).unwrap(), disk);
    }
    let mut tracks = track_edits(&session);
    for (before, next) in &mut tracks {
        *next = before.clone();
    }
    let unchanged = edit(&base, current_title(&base).into(), vec![], tracks);
    let result = session
        .execute(unchanged, None, || panic!("reconciled a no-op"))
        .unwrap();
    assert!(result.change.is_none());
    let history = session.history().unwrap();
    assert!(history.position() == position);
    assert!(!history.dirty());
    assert_eq!(history.redo_label(), Some("Rename project"));
    session.execute(Edit::Redo, None, || {}).unwrap();
    assert_eq!(current_title(&track_base(&session)), "seed");
}

/// Compiled Track code followed by a comment still waits for next Play.
#[test]
fn one_apply_of_several_drafts_takes_every_step_saved_or_not() {
    use blue_data::project::LiveEdit;
    let dir = tempfile::tempdir().unwrap();
    for saved in [false, true] {
        let path = dir.path().join(format!("tracks-{saved}.blue"));
        let mut session = two_tracks(&path);
        let original = xml(&session);
        let base = track_base(&session);
        let edit = Edit::Text {
            base: &base,
            title: current_title(&base).into(),
            score: String::new(),
            instrument: None,
            code: Vec::new(),
            tracks: track_edits(&session),
        };
        let mut taken = Vec::new();
        for (index, command) in [edit, Edit::Undo, Edit::Redo].into_iter().enumerate() {
            let save = (saved && index == 0).then_some(Save::Existing);
            let result = session
                .execute_with_playback(command, save, |live| {
                    taken.push(live.map(|(_, kind)| kind));
                })
                .unwrap();
            assert!(result.publication.is_ok());
            assert!(matches!(
                result.change,
                Some(ChangeKind::Text {
                    instrument: true,
                    ..
                })
            ));
            let history = session.history().unwrap();
            assert_eq!(
                history.document().revision(),
                base.revision + index as u32 + 1
            );
            let undone = index == 1;
            assert_eq!(history.dirty(), saved == undone);
            assert_eq!(xml(&session) == original, undone);
            assert_eq!(
                if undone {
                    history.redo_label()
                } else {
                    history.undo_label()
                },
                Some("Edit project drafts")
            );
            if saved && !undone {
                assert_eq!(fs::read_to_string(&path).unwrap(), xml(&session));
            }
        }
        assert_eq!(taken.len(), 3);
        for kind in taken {
            assert!(
                matches!(
                    kind,
                    Some(
                        LiveEdit::Compiled
                            | LiveEdit::Mixed {
                                structural: true,
                                routes: false,
                                effects: false
                            }
                    )
                ),
                "{kind:?}"
            );
        }
    }
}

#[test]
fn project_opcode_history_tracks_the_saved_overload_and_only_invalidates_commits() {
    use blue_data::project::ProjectOpcodePatch;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("opcodes.blue");
    fs::write(
        &path,
        include_str!("../../../../../rust/fixtures/project-udos.blue"),
    )
    .unwrap();
    let mut session = ProjectSession::open(path.clone(), true, None, None);
    let state = |s: &ProjectSession| s.document().unwrap().project_opcode_state().unwrap();
    let before = state(&session);
    let edit = |s: &ProjectSession, code: &str| {
        let snapshot = state(s);
        let patch = ProjectOpcodePatch {
            document: snapshot.document,
            revision: snapshot.revision,
            id: before.opcodes[1].id.clone(),
            code: Some(code.into()),
            comments: None,
        };
        let label = patch.label();
        Edit::Operation(ProjectOperation::ProjectOpcode(patch), label, None)
    };
    let stops = std::cell::Cell::new(0);
    let stop = |live: Option<(&ProjectDocument, blue_data::project::LiveEdit)>| {
        // Never stops a pass: the definition waits for the next Play.
        assert!(matches!(
            live,
            Some((_, blue_data::project::LiveEdit::Compiled))
        ));
        stops.set(stops.get() + 1);
    };
    let original = xml(&session);
    let stale = edit(&session, "xout 0");
    let replacement = "xout kLevel - kOffset";
    let saved = session
        .execute_with_playback(edit(&session, replacement), Some(Save::Existing), stop)
        .unwrap();
    assert_eq!(saved.publication.unwrap(), Publication::Saved);
    assert!(!session.history().unwrap().dirty());
    assert_eq!(
        session.history().unwrap().undo_label(),
        Some("Edit Project UDO")
    );
    let reopened = ProjectSession::open(path.clone(), true, None, None);
    assert_eq!(xml(&reopened), xml(&session));
    assert!(reopened.csd.as_deref().unwrap().contains(replacement));
    assert_eq!(state(&reopened).opcodes[0].code, before.opcodes[0].code);

    session
        .execute_with_playback(Edit::Undo, None, stop)
        .unwrap();
    assert!(session.history().unwrap().dirty());
    assert!(session.execute_with_playback(stale, None, stop).is_err());
    let noop = edit(&session, &before.opcodes[1].code);
    assert!(
        session
            .execute_with_playback(noop, None, stop)
            .unwrap()
            .change
            .is_none()
    );
    assert_eq!(stops.get(), 2);
    assert_eq!(xml(&session), original);
    assert_eq!(
        session.history().unwrap().redo_label(),
        Some("Edit Project UDO")
    );
    session
        .execute_with_playback(Edit::Redo, None, stop)
        .unwrap();
    assert!(!session.history().unwrap().dirty());
    assert_eq!(state(&session).opcodes[1].id, before.opcodes[1].id);
    session
        .execute_with_playback(Edit::Undo, None, stop)
        .unwrap();
    let branch = edit(&session, "xout kLevel");
    fs::write(&path, "external change").unwrap();
    let conflict = session
        .execute_with_playback(branch, Some(Save::Existing), stop)
        .unwrap();
    assert!(conflict.publication.is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "external change");
    assert_eq!(state(&session).opcodes[1].code, "xout kLevel");
    assert!(session.history().unwrap().dirty());
    assert!(session.history().unwrap().redo_label().is_none());
    assert_eq!(stops.get(), 5);
}

#[test]
fn pattern_timing_changes_wait_for_replay_and_recover_from_conflict() {
    use blue_data::project::{LayerEdit, LiveEdit, PatternCellUpdate};
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("pattern.blue");
    fs::write(
        &file,
        include_str!("../../../../../rust/fixtures/score-layer-context.blue"),
    )
    .unwrap();
    let mut session = ProjectSession::open(file.clone(), true, None, None);
    let original = xml(&session);
    let group = session
        .document()
        .unwrap()
        .keyed_score_timeline()
        .into_iter()
        .find(|g| g.pattern_beats_length.is_some())
        .unwrap();
    let op = |s: &ProjectSession, edit, label| {
        let patch = s
            .document()
            .unwrap()
            .layer_patch(group.key.to_opaque_id(), edit);
        Edit::Operation(ProjectOperation::Layer(patch), label, None)
    };
    let calls = std::cell::Cell::new(0);
    let reconcile = |change: Option<(&blue_data::project::ProjectDocument, LiveEdit)>| {
        assert!(matches!(change, Some((_, LiveEdit::Compiled))));
        calls.set(calls.get() + 1);
    };
    let paint = LayerEdit::SetPatternCells {
        updates: vec![PatternCellUpdate {
            layer: group.layers[0].key.to_opaque_id(),
            index: 16,
            active: true,
        }],
    };
    fs::write(&file, "newer content").unwrap();
    let edit = op(&session, paint, "Edit Pattern Cells");
    let outcome = session
        .execute_with_playback(edit, Some(Save::Existing), reconcile)
        .unwrap();
    assert!(outcome.publication.is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "newer content");
    let painted = xml(&session);
    assert_ne!(painted, original);
    session
        .execute_with_playback(Edit::Undo, None, reconcile)
        .unwrap();
    assert_eq!(xml(&session), original);
    assert!(!session.history().unwrap().dirty());
    session
        .execute_with_playback(Edit::Redo, None, reconcile)
        .unwrap();
    assert_eq!(xml(&session), painted);
    session
        .execute_with_playback(Edit::Undo, None, reconcile)
        .unwrap();
    let length = op(
        &session,
        LayerEdit::SetPatternBeatsLength { length: 3 },
        "Set Pattern Step Length",
    );
    session
        .execute_with_playback(length, None, reconcile)
        .unwrap();
    assert_eq!(session.history().unwrap().redo_label(), None);
    let timed = xml(&session);
    assert_ne!(timed, painted);
    session
        .execute_with_playback(Edit::Undo, None, reconcile)
        .unwrap();
    assert_eq!(xml(&session), original);
    let copy = dir.path().join("copy.blue");
    session
        .execute_with_playback(Edit::Redo, Some(Save::New(&copy)), reconcile)
        .unwrap()
        .publication
        .unwrap();
    assert_eq!(xml(&ProjectSession::open(copy, true, None, None)), timed);
    assert_eq!(calls.get(), 7);
}

#[test]
fn height_batch_is_stored_only_and_survives_a_save_conflict() {
    use blue_data::project::{LayerEdit, LayerHeightUpdate, LiveEdit};
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("layers.blue");
    let copy = dir.path().join("copy.blue");
    fs::write(
        &file,
        include_str!("../../../../../rust/fixtures/score-layer-context.blue"),
    )
    .unwrap();
    let mut session = ProjectSession::open(file.clone(), true, None, None);
    let original = xml(&session);
    let doc = session.document().unwrap();
    let rows = &doc.keyed_score_timeline()[0].layers;
    let updates = rows
        .iter()
        .take(2)
        .enumerate()
        .map(|(i, row)| LayerHeightUpdate {
            target: row.key.to_opaque_id(),
            height: 55 + i as i64,
        })
        .collect::<Vec<_>>();
    assert_eq!(updates.len(), 2);
    let patch = doc.layer_patch(updates[0].target.clone(), LayerEdit::SetHeights { updates });
    let edit = Edit::Operation(ProjectOperation::Layer(patch), "Resize Layers", None);
    fs::write(&file, "newer content").unwrap();
    let calls = std::cell::Cell::new(0);
    let reconcile = |change: Option<(&blue_data::project::ProjectDocument, LiveEdit)>| {
        assert!(matches!(change, Some((_, LiveEdit::Stored))));
        calls.set(calls.get() + 1);
    };
    let result = session
        .execute_with_playback(edit, Some(Save::Existing), reconcile)
        .unwrap();
    assert!(result.publication.is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), "newer content");
    assert!(session.history().unwrap().dirty());
    assert_eq!(
        session.history().unwrap().undo_label(),
        Some("Resize Layers")
    );
    let edited = xml(&session);
    assert_ne!(edited, original);
    session
        .execute_with_playback(Edit::Undo, None, reconcile)
        .unwrap();
    assert_eq!(xml(&session), original);
    assert!(!session.history().unwrap().dirty());
    let saved = session
        .execute_with_playback(Edit::Redo, Some(Save::New(&copy)), reconcile)
        .unwrap();
    assert_eq!(saved.publication.unwrap(), Publication::Retargeted);
    assert!(!session.history().unwrap().dirty());
    assert_eq!(xml(&ProjectSession::open(copy, true, None, None)), edited);
    assert_eq!(calls.get(), 3);
}

#[test]
fn remove_layers_reconciles_playback_and_survives_branch_and_save_conflict() {
    use blue_data::project::StructureEdit;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("layers.blue");
    let copy = dir.path().join("copy.blue");
    fs::write(
        &file,
        include_str!("../../../../../rust/fixtures/score-layer-context.blue"),
    )
    .unwrap();
    let mut session = ProjectSession::open(file.clone(), true, None, None);
    let snapshot = |s: &ProjectSession| s.document().unwrap().keyed_score_timeline();
    let groups = snapshot(&session);
    let original = xml(&session);
    let remove = |s: &ProjectSession, delete: bool| {
        let op = StructureEdit::RemoveLayers {
            layers: groups[0]
                .layers
                .iter()
                .map(|row| row.key.to_opaque_id())
                .collect(),
            remove_empty_groups: delete,
        };
        let patch = s.document().unwrap().structure_patch(op);
        Edit::Operation(ProjectOperation::Structure(patch), "Remove Layers", None)
    };
    let stops = std::cell::Cell::new(0);
    let stop = || stops.set(stops.get() + 1);
    session
        .execute(remove(&session, false), None, stop)
        .unwrap();
    assert!(snapshot(&session)[0].layers.is_empty());
    assert_eq!(
        session.history().unwrap().undo_label(),
        Some("Remove Layers")
    );
    session.execute(Edit::Undo, None, stop).unwrap();
    assert_eq!(snapshot(&session), groups);
    assert_eq!(xml(&session), original);
    assert!(!session.history().unwrap().dirty());
    assert!(session.history().unwrap().redo_label().is_some());

    fs::write(&file, "newer content").unwrap();
    let conflict = session
        .execute(remove(&session, true), Some(Save::Existing), stop)
        .unwrap();
    assert!(conflict.publication.is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), "newer content");
    assert!(session.history().unwrap().redo_label().is_none());
    assert!(session.history().unwrap().dirty());
    assert_eq!(snapshot(&session), groups[1..]);
    let edited = xml(&session);
    session.execute(Edit::Undo, None, stop).unwrap();
    assert_eq!(snapshot(&session), groups);
    let saved = session
        .execute(Edit::Redo, Some(Save::New(&copy)), stop)
        .unwrap();
    assert_eq!(saved.publication.unwrap(), Publication::Retargeted);
    assert!(!session.history().unwrap().dirty());
    assert_eq!(stops.get(), 5);
    assert_eq!(xml(&ProjectSession::open(copy, true, None, None)), edited);
}

#[test]
fn automation_change_survives_save_conflict_and_undo_redo() {
    use blue_data::project::AutomationEdit;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("gain.blue");
    fs::write(
        &file,
        include_str!("../../../../../rust/fixtures/automation-gain.blue"),
    )
    .unwrap();
    let mut session = ProjectSession::open(file.clone(), true, None, None);
    let original = xml(&session);
    let doc = session.document().unwrap();
    let state = doc.automation_snapshot();
    let gain = state
        .parameters
        .iter()
        .find(|p| p.id == "study-gain")
        .unwrap();
    let op = AutomationEdit::Assign {
        owner: gain.owner.clone(),
        id: gain.id.clone(),
        enable: true,
    };
    let label = op.label();
    let patch = doc.automation_patch(state.layers[0].id.clone(), op);
    let edit = Edit::Operation(ProjectOperation::Automation(patch), label, None);
    fs::write(&file, "other").unwrap();
    let stops = std::cell::Cell::new(0);
    let stop = || stops.set(stops.get() + 1);
    let result = session.execute(edit, Some(Save::Existing), stop).unwrap();
    assert!(result.publication.is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "other");
    assert_eq!(stops.get(), 1);
    assert_eq!(session.history().unwrap().undo_label(), Some(label));
    let assigned = xml(&session);
    assert_ne!(assigned, original);
    session.execute(Edit::Undo, None, stop).unwrap();
    assert_eq!(xml(&session), original);
    assert!(!session.history().unwrap().dirty());
    let copy = dir.path().join("copy.blue");
    let result = session
        .execute(Edit::Redo, Some(Save::New(&copy)), stop)
        .unwrap();
    assert_eq!(result.publication.unwrap(), Publication::Retargeted);
    assert_eq!(stops.get(), 3);
    assert_eq!(xml(&ProjectSession::open(copy, true, None, None)), assigned);
    assert!(!session.history().unwrap().dirty());
}

#[test]
fn bypass_uses_one_history_step_and_only_stops_a_changed_project() {
    use blue_data::project::{EditError, MixerEdit};
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("mixer.blue");
    fs::write(
        &file,
        include_str!("../../../../../rust/fixtures/mixer-insert-study.blue"),
    )
    .unwrap();
    let mut session = ProjectSession::open(file.clone(), true, None, None);
    let snapshot = |s: &ProjectSession| s.document().unwrap().mixer_snapshot();
    let master = snapshot(&session).channels.pop().unwrap();
    let original = session.csd.clone().unwrap();
    let edit = |s: &ProjectSession, enabled| {
        let op = MixerEdit::SetEntryEnabled {
            target: master.pre[0].id.clone(),
            enabled,
        };
        let label = op.label();
        Edit::Operation(
            ProjectOperation::Mixer(s.document().unwrap().mixer_patch(op)),
            label,
            None,
        )
    };
    let stale = edit(&session, false);
    let stops = std::cell::Cell::new(0);
    let stop = || stops.set(stops.get() + 1);
    let unchanged = session.execute(edit(&session, true), None, stop).unwrap();
    assert!(unchanged.change.is_none());
    assert_eq!(stops.get(), 0);
    let committed = session
        .execute(edit(&session, false), Some(Save::Existing), stop)
        .unwrap();
    assert_eq!(committed.publication.unwrap(), Publication::Saved);
    assert_ne!(session.csd.as_ref(), Some(&original));
    assert!(!session.history().unwrap().dirty());
    let reopened = ProjectSession::open(file, true, None, None);
    let saved = snapshot(&reopened).channels.pop().unwrap();
    assert!(!saved.pre[0].enabled && saved.post[0].enabled);
    assert_eq!(session.csd, reopened.csd);
    assert!(matches!(
        session.execute(stale, None, stop),
        Err(CommandError::Edit(EditError::StaleRevision))
    ));
    assert_eq!(stops.get(), 1);
    session.execute(Edit::Undo, None, stop).unwrap();
    assert_eq!(session.csd.as_ref(), Some(&original));
    assert!(session.history().unwrap().dirty());
    let restored = snapshot(&session).channels.pop().unwrap();
    assert_eq!(restored.pre[0].id, master.pre[0].id);
    assert!(restored.pre[0].enabled && restored.post[0].enabled);
    session.execute(Edit::Redo, None, stop).unwrap();
    assert_eq!(session.csd, reopened.csd);
    assert!(!session.history().unwrap().dirty());
    assert_eq!(stops.get(), 3);
}

#[test]
fn arrangement_history_restores_the_saved_assignment_and_only_stops_on_change() {
    use blue_data::project::ArrangementEdit;

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("instrument.blue");
    fs::write(&file, SINE).unwrap();
    let mut session = ProjectSession::open(file.clone(), true, None, None);
    let edit = |s: &ProjectSession, op: ArrangementEdit| {
        let label = op.label();
        Edit::Operation(
            ProjectOperation::Arrangement(s.document().unwrap().arrangement_patch(op)),
            label,
            None,
        )
    };
    let first = session.instruments[0].clone();
    let original = session.csd.clone().unwrap();
    let add = edit(&session, ArrangementEdit::Add {});
    let stale = edit(&session, ArrangementEdit::Add {});
    let mut stopped = 0;
    let mut stop = || stopped += 1;
    let outcome = session
        .execute(add, Some(Save::Existing), &mut stop)
        .unwrap();
    assert_eq!(outcome.publication.unwrap(), Publication::Saved);
    let second = session.instruments[1].clone();
    let label = ArrangementEdit::Add {}.label();
    assert_eq!(session.history().unwrap().undo_label(), Some(label));
    assert!(!session.history().unwrap().dirty());
    assert_eq!(
        ProjectSession::open(file, true, None, None)
            .instruments
            .len(),
        2
    );
    assert!(matches!(
        session.execute(stale, None, || panic!("stale edit")),
        Err(CommandError::Edit(
            blue_data::project::EditError::StaleRevision
        ))
    ));
    session.execute(Edit::Undo, None, &mut stop).unwrap();
    assert_eq!(session.instruments, std::slice::from_ref(&first));
    assert!(session.history().unwrap().dirty());
    assert_eq!(session.csd.as_ref(), Some(&original));
    let noop = edit(
        &session,
        ArrangementEdit::SetEnabled {
            target: first.id.clone(),
            enabled: first.enabled,
        },
    );
    assert!(
        session
            .execute(noop, None, || panic!("no change"))
            .unwrap()
            .change
            .is_none()
    );
    assert_eq!(session.history().unwrap().redo_label(), Some(label));
    session.execute(Edit::Redo, None, &mut stop).unwrap();
    assert_eq!(session.instruments, [first, second.clone()]);
    assert!(!session.history().unwrap().dirty());
    session.execute(Edit::Undo, None, &mut stop).unwrap();
    let branch = edit(&session, ArrangementEdit::Add {});
    session.execute(branch, None, &mut stop).unwrap();
    assert_ne!(session.instruments[1].id, second.id);
    assert!(session.history().unwrap().dirty());
    assert_eq!(session.history().unwrap().redo_label(), None);
    assert_eq!(stopped, 5);
}

#[test]
fn oversized_duplicate_cannot_overwrite_the_last_reopenable_file() {
    use blue_data::project::StructureEdit;
    // One valid chain grows past the canonical XML node limit on duplication.
    let chain = r#"<noteProcessor type="blue.noteProcessor.RetrogradeProcessor"/>"#.repeat(90_000);
    let source = SINE
        .replace(
            "<score>i1",
            &format!("<noteProcessorChain>{chain}</noteProcessorChain><score>i1"),
        )
        .replace(
            r#"<soundLayer name="Layer 1">"#,
            r#"<soundLayer name="Layer 1" muted="true">"#,
        );
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("large.blue");
    fs::write(&file, &source).unwrap();
    let mut session = ProjectSession::open(file.clone(), true, None, None);
    let doc = session.document().unwrap();
    assert!(doc.project().unwrap().checked_save_xml().is_ok());
    let target = doc.score_targets()[0].id.clone();
    let operation =
        ProjectOperation::Structure(doc.structure_patch(StructureEdit::Duplicate { target }));
    let outcome = session
        .execute(
            Edit::Operation(operation, "Duplicate GenericScore", None),
            Some(Save::Existing),
            || {},
        )
        .unwrap();
    assert_eq!(
        outcome.publication.unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    assert!(session.history().unwrap().dirty());
    assert_eq!(fs::read_to_string(&file).unwrap(), source);
    let Project::Editable(history) = &mut session.project else {
        panic!()
    };
    history.set_test_action_limit(1);
    let attempted = base(&session);
    assert!(matches!(
        session.execute(text(&attempted, "Would evict"), None, || {}),
        Err(CommandError::Unsaveable)
    ));
    assert_eq!(session.history().unwrap().position().len, 1);
    session.execute(Edit::Undo, None, || {}).unwrap();
    assert!(!session.history().unwrap().dirty());
    assert_eq!(session.targets.len(), 1);

    // A one-action limit can leave the only repair on the redo side.
    session.execute(Edit::Redo, None, || {}).unwrap();
    let doc = session.document().unwrap();
    let target = doc.score_targets()[1].id.clone();
    let repair = ProjectOperation::Structure(doc.structure_patch(StructureEdit::Delete { target }));
    session
        .execute(
            Edit::Operation(repair, "Delete GenericScore", None),
            None,
            || {},
        )
        .unwrap();
    let rejected = session
        .execute(Edit::Undo, Some(Save::Existing), || {})
        .unwrap();
    assert_eq!(
        rejected.publication.unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
    let before = base(&session);
    assert!(matches!(
        session.execute(text(&before, "Would discard the only repair"), None, || {}),
        Err(CommandError::Unsaveable)
    ));
    assert_eq!(base(&session), before);
    assert_eq!(fs::read_to_string(&file).unwrap(), source);
    session
        .execute(Edit::Redo, Some(Save::Existing), || {})
        .unwrap()
        .publication
        .unwrap();
    assert!(!session.history().unwrap().dirty());
    assert_eq!(session.targets.len(), 1);
}

#[test]
fn save_recovery_after_another_writer_replaces_the_staged_destination() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("shared.blue");
    let recovered = dir.path().join("recovered.blue");
    fs::write(&file, SINE).unwrap();
    let mut session = ProjectSession::open(file.clone(), true, None, None);
    let initial = base(&session);
    let before = xml(&session);
    session.file.after_stage = Some(|path, staged| {
        assert_eq!(staged.parent(), path.parent());
        assert_ne!(path, staged);
        assert_eq!(fs::read_to_string(path).unwrap(), SINE);
        assert!(fs::read_to_string(staged).unwrap().contains("Local title"));
        fs::write(
            path,
            SINE.replace("<author>Blue</author>", "<author>Other</author>"),
        )
        .unwrap();
    });
    let outcome = session
        .execute(text(&initial, "Local title"), Some(Save::Existing), || {})
        .unwrap();
    assert_eq!(
        outcome.publication.unwrap_err().kind(),
        io::ErrorKind::ResourceBusy
    );
    let competing = SINE.replace("<author>Blue</author>", "<author>Other</author>");
    assert_ne!(competing, SINE);
    assert_eq!(fs::read_to_string(&file).unwrap(), competing);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    assert_eq!(session.path(), Some(file.as_path()));
    let committed = xml(&session);
    let history = session.history().unwrap();
    assert!(history.dirty());
    assert_eq!(history.document().revision(), initial.revision + 1);
    let state = history.state();
    session.execute(Edit::Undo, None, || {}).unwrap();
    assert_eq!(xml(&session), before);
    assert!(!session.history().unwrap().dirty());
    session.execute(Edit::Redo, None, || {}).unwrap();
    assert_eq!(xml(&session), committed);
    assert!(session.history().unwrap().dirty());
    let after_redo = base(&session);
    let recovery = session
        .execute(
            text(&after_redo, "Local title"),
            Some(Save::New(&recovered)),
            || {},
        )
        .unwrap();
    assert_eq!(recovery.publication.unwrap(), Publication::Retargeted);
    assert_eq!(session.path(), Some(recovered.as_path()));
    assert_eq!(fs::read_to_string(&recovered).unwrap(), committed);
    assert_eq!(fs::read_to_string(&file).unwrap(), competing);
    assert_eq!(session.history().unwrap().state(), state);
    assert!(!session.history().unwrap().dirty());
}

#[test]
fn save_recovery_after_failed_staging_retries_the_committed_state() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("project");
    let moved = dir.path().join("moved");
    fs::create_dir(&folder).unwrap();
    let file = folder.join("song.blue");
    fs::write(&file, SINE).unwrap();
    let mut session = ProjectSession::open(file.clone(), true, None, None);
    let original = base(&session);
    // The parent disappears before the sibling can be created. This
    // fails deterministically even with elevated write permissions.
    fs::rename(&folder, &moved).unwrap();
    let outcome = session
        .execute(text(&original, "Retry title"), Some(Save::Existing), || {})
        .unwrap();
    assert!(outcome.publication.is_err());
    assert!(!folder.exists());
    assert_eq!(fs::read_to_string(moved.join("song.blue")).unwrap(), SINE);
    assert!(session.history().unwrap().dirty());
    let committed = base(&session);
    assert_eq!(current_title(&committed), "Retry title");
    fs::rename(&moved, &folder).unwrap();
    let retry = session
        .execute(text(&committed, "Retry title"), Some(Save::Existing), || {})
        .unwrap();
    assert!(retry.change.is_none());
    assert_eq!(retry.publication.unwrap(), Publication::Saved);
    assert_eq!(base(&session).revision, committed.revision);
    assert!(!session.history().unwrap().dirty());
    assert_eq!(fs::read_to_string(&file).unwrap(), xml(&session));
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
}

#[test]
fn conflicting_save_commits_once_and_stops_before_publication() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("one.blue");
    fs::write(&file, SINE).unwrap();
    let mut session = ProjectSession::open(file.clone(), true, None, None);
    let original = base(&session);
    let initial_xml = xml(&session);
    session.selected = vec![original.target.clone().unwrap()];
    let selected = session.selected.clone();
    let draft = Edit::Text {
        base: &original,
        title: "New".into(),
        score: "i1 0 2 660 0.25".into(),
        instrument: None,
        code: vec![session.document().unwrap().project_code_patch(
            blue_data::project::ProjectCodeField::Tables,
            "f 21 0 1024 10 1".into(),
        )],
        tracks: vec![],
    };
    let mut stops = 0;
    // A replacement observed before publication must survive, even when
    // it arrives after the draft was opened and the edit was accepted.
    let outcome = session
        .execute(draft, Some(Save::Existing), || {
            stops += 1;
            fs::write(&file, "external").unwrap();
        })
        .unwrap();
    assert!(matches!(
        outcome.change,
        Some(ChangeKind::Text {
            title: true,
            score: true,
            ..
        })
    ));
    assert_eq!(
        outcome.publication.unwrap_err().kind(),
        io::ErrorKind::ResourceBusy
    );
    assert_eq!(stops, 1);
    assert_eq!(fs::read_to_string(&file).unwrap(), "external");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    assert_eq!(session.path(), Some(file.as_path()));
    let after_commit = base(&session);
    assert_eq!(current_title(&after_commit), "New");
    let committed_xml = xml(&session);
    assert_eq!(session.selected, selected);
    assert_eq!(after_commit.revision, original.revision + 1);
    assert_eq!(session.targets[0].text, "i1 0 2 660 0.25");
    let history = session.history().unwrap();
    assert!(history.dirty());
    assert_eq!(history.undo_label(), Some("Edit project drafts"));

    fs::write(&file, SINE).unwrap();
    let outcome = session
        .execute(text(&after_commit, "New"), Some(Save::Existing), || {
            panic!("unchanged edit")
        })
        .unwrap();
    assert!(outcome.change.is_none());
    assert_eq!(outcome.publication.unwrap(), Publication::Saved);
    assert_eq!(fs::read_to_string(&file).unwrap(), xml(&session));
    assert!(!session.history().unwrap().dirty());
    assert_eq!(base(&session).revision, after_commit.revision);

    assert!(
        session
            .execute(Edit::Undo, None, || {})
            .unwrap()
            .change
            .is_some()
    );
    assert_eq!(current_title(&base(&session)), current_title(&original));
    assert_eq!(xml(&session), initial_xml);
    assert_eq!(session.selected, selected);
    assert_eq!(
        session.targets[0].text,
        original.edit.score_text.as_deref().unwrap()
    );
    assert!(session.history().unwrap().dirty());
    assert!(
        session
            .execute(Edit::Redo, None, || {})
            .unwrap()
            .change
            .is_some()
    );
    assert!(!session.history().unwrap().dirty());
    assert_eq!(base(&session).target, original.target);
    assert_eq!(xml(&session), committed_xml);
    assert_eq!(session.selected, selected);
    assert_eq!(session.targets[0].text, "i1 0 2 660 0.25");
}

#[test]
fn first_save_writes_a_clean_document_and_tracks_the_new_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("new.blue");
    let mut session = ProjectSession::untitled(crate::test_support::UNTITLED);
    let original = base(&session);
    let mut stops = 0;
    let result = session
        .execute(
            text(&original, current_title(&original)),
            Some(Save::New(&file)),
            || stops += 1,
        )
        .unwrap();
    assert_eq!(result.publication.unwrap(), Publication::Retargeted);
    assert!(result.change.is_none());
    assert_eq!(stops, 1);
    assert_eq!(fs::read_to_string(&file).unwrap(), xml(&session));
    assert_eq!(session.path(), Some(file.as_path()));
    assert!(!session.history().unwrap().dirty());

    fs::write(&file, "external").unwrap();
    let result = session
        .execute(
            text(&original, current_title(&original)),
            Some(Save::Existing),
            || panic!("clean Save must not stop playback"),
        )
        .unwrap();
    assert_eq!(result.publication.unwrap(), Publication::Skipped);
    assert_eq!(fs::read_to_string(&file).unwrap(), "external");
}

#[test]
fn the_launch_helper_outlives_its_permission() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("one.blue");
    fs::write(&file, SINE).unwrap();
    let jar = dir.path().join("java.jar");
    let mut session = ProjectSession::open(file, true, Some(jar.clone()), None);
    session.withdraw(ScriptKind::Java);
    assert_eq!(session.launch_jar(), Some(jar.as_path()));
    assert!(session.grant(ScriptKind::Java).is_none() && !session.java_enabled());
    let original = base(&session);
    let copy = dir.path().join("copy.blue");
    session
        .execute(text(&original, "Copy"), Some(Save::New(&copy)), || {})
        .unwrap();
    assert_eq!(session.launch_jar(), Some(jar.as_path()));
    assert!(session.grant(ScriptKind::Java).is_none() && !session.java_enabled());
}

#[test]
fn save_as_collision_and_retry_keep_history_and_scope_java() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("one.blue");
    let taken = dir.path().join("taken.blue");
    let copy = dir.path().join("copy.blue");
    fs::write(&file, SINE).unwrap();
    fs::write(&taken, "other").unwrap();
    let mut session =
        ProjectSession::open(file.clone(), true, Some(dir.path().join("java.jar")), None);
    session.authorize_javascript();
    let original = base(&session);
    session
        .execute(text(&original, "First"), None, || {})
        .unwrap();
    let first = base(&session);
    session
        .execute(text(&first, "Second"), None, || {})
        .unwrap();
    session.execute(Edit::Undo, None, || {}).unwrap();
    let first = base(&session);
    session.generated(Some(Ok("latest Java CSD")));
    let result = session
        .execute(text(&first, "First"), Some(Save::New(&taken)), || {
            panic!("failed path-only change must not invalidate playback");
        })
        .unwrap();
    assert!(result.change.is_none());
    assert_eq!(
        result.publication.unwrap_err().kind(),
        io::ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read_to_string(&taken).unwrap(), "other");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    assert_eq!(session.path(), Some(file.as_path()));
    assert_eq!(session.csd.as_deref(), Some("latest Java CSD"));
    assert!(session.java_enabled());
    assert!(session.javascript_enabled());
    assert!(session.history().unwrap().dirty());

    let mut stops = 0;
    let result = session
        .execute(text(&first, "First"), Some(Save::New(&copy)), || {
            stops += 1;
            assert!(copy.is_file());
        })
        .unwrap();
    assert!(result.change.is_none());
    assert_eq!(result.publication.unwrap(), Publication::Retargeted);
    assert_eq!(stops, 1);
    assert_eq!(session.path(), Some(copy.as_path()));
    assert_eq!(fs::read_to_string(&copy).unwrap(), xml(&session));
    assert!(!session.java_enabled());
    assert!(!session.javascript_enabled());
    assert_ne!(session.csd.as_deref(), Some("latest Java CSD"));
    assert!(!session.history().unwrap().dirty());
    assert_eq!(base(&session).revision, first.revision);
    for (away, back) in [(Edit::Undo, Edit::Redo), (Edit::Redo, Edit::Undo)] {
        assert!(session.execute(away, None, || {}).unwrap().change.is_some());
        assert!(session.history().unwrap().dirty());
        assert!(session.execute(back, None, || {}).unwrap().change.is_some());
        assert!(!session.history().unwrap().dirty());
        let restored = base(&session);
        assert_eq!(restored.document, first.document);
        assert_eq!(restored.target, first.target);
        assert_eq!(restored.edit.title, first.edit.title);
    }
}

const MIXER: &str = include_str!("../../../../../rust/fixtures/mixer-insert-study.blue");

#[test]
fn explicit_play_requests_meters_only_for_enabled_supported_projects() {
    let open = |xml: String| {
        ProjectSession::from_xml(ProjectFile::default(), Ok(xml), true, None, None, None)
    };
    let enabled = MIXER.replace("<mixer>", "<mixer><enableMeters>true</enableMeters>");
    for xml in [
        SINE.to_owned(),
        MIXER.to_owned(),
        MIXER.replace("<mixer>", "<mixer><enableMeters>false</enableMeters>"),
        enabled.replacen("<enabled>true", "<enabled>false", 1),
    ] {
        let session = open(xml);
        assert!(session.csd.is_some(), "{:?}", session.diagnostics);
        let snapshot = session.playback_snapshot().unwrap();
        assert!(!snapshot.has_host());
        assert!(!snapshot.emit_metering);
    }

    let sources: String = (1..=16)
        .map(|i| format!("<channel><name>{i}</name></channel>"))
        .collect();
    let oversized = SINE.replace("<channels>2", "<channels>256").replace(
        "</blueData>",
        &format!(
            r#"<mixer><enableMeters>true</enableMeters>
                   <channelList list="channels">{sources}</channelList>
                   </mixer></blueData>"#
        ),
    );
    let session = open(oversized);
    assert_eq!(
        session.document().unwrap().realtime_meter_dimensions(),
        Some((17, 256))
    );
    assert!(session.csd.is_some(), "{:?}", session.diagnostics);
    assert!(!session.playback_snapshot().unwrap().emit_metering);

    let longest = "Shared meter prefix".repeat(4);
    let upstream = format!("{longest} Upstream");
    let downstream = format!("{longest} Downstream");
    let xml = enabled
            .replace("<name>Bus</name><outChannel>Master</outChannel>",
                     &format!("<name>{downstream}</name><outChannel>Master</outChannel>"))
            .replace(
                "</channelList>
    <channel>",
                &format!("<channel><name>{upstream}</name><outChannel>{downstream}</outChannel></channel></channelList>
    <channel>"),
            )
            .replace("</blueData>", "<loopRendering>true</loopRendering></blueData>");
    let session = open(xml);
    let preview = session.csd.clone().unwrap();
    assert!(!preview.contains("bm_meter_"));
    let snapshot = session.playback_snapshot().unwrap();
    assert!(!snapshot.has_host());
    let expected = session.document().unwrap().mixer_snapshot().channels;
    let completion = snapshot.compile(Arc::default(), Arc::default());
    let layout = completion.meter_layout.unwrap();
    assert_eq!(layout.nchnls(), 2);
    assert_eq!(layout.document(), completion.scope.transport.document);
    assert_eq!(layout.revision(), completion.scope.transport.revision);
    assert!(completion.scope.looping());
    let plan = completion.result.unwrap();
    let csd = &plan.playback.csd_text;
    for (strip, expected) in layout.strips().iter().zip(&expected) {
        assert_eq!(strip.strip_id, expected.id);
        assert!(csd.contains(&format!("bm_meter_rms_{}_1", strip.csd_key)));
    }
    assert_eq!(layout.strips().len(), 4);
    assert_ne!(layout.strips()[1].csd_key, layout.strips()[2].csd_key);
    assert!(completion.host_channels.is_none());
    assert_eq!(session.csd.as_deref(), Some(preview.as_ref()));
}

#[test]
fn read_only_java_session_can_snapshot_but_never_edit_or_publish() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("one.blue");
    let copy = dir.path().join("copy.blue");
    fs::write(&file, SINE).unwrap();
    let mut session = ProjectSession::open(file, false, Some(dir.path().join("java.jar")), None);
    assert!(session.history().is_none());
    assert!(session.csd.is_none());
    assert!(session.host_snapshot().is_some());
    let base = base(&session);
    assert!(matches!(
        session.execute(text(&base, "No"), Some(Save::New(&copy)), || {
            panic!("rejected edit must not stop playback");
        }),
        Err(CommandError::ReadOnly)
    ));
    assert!(!copy.exists());
}
