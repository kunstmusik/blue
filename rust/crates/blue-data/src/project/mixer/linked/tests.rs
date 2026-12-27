//! Inject a real, invalid channel step after all normal steps, including
//! displaced automation. Keep the failure local to a single test thread.
use super::ChannelChange;
use crate::project::{
    ArrangementEdit, EditError, ProjectDocument, ProjectOperation, StructureEdit,
};
use std::cell::Cell;

thread_local! {
    static FAIL_NEXT_PLAN: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn inject_stale_step(mut changes: Vec<ChannelChange>) -> Vec<ChannelChange> {
    if !changes.is_empty() && FAIL_NEXT_PLAN.replace(false) {
        changes.push(ChannelChange::Remove { slot: usize::MAX });
    }
    changes
}

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "linked.blue", "linked");
    assert!(report.ok, "{report:?}");
    doc
}

fn assert_content(doc: &ProjectDocument, before: &ProjectDocument) {
    doc.identities.debug_validate(doc.project().unwrap());
    assert_eq!(
        doc.project().unwrap().save_xml(),
        before.project().unwrap().save_xml()
    );
    assert_eq!(doc.instrument_targets(), before.instrument_targets());
    assert_eq!(doc.keyed_score_timeline(), before.keyed_score_timeline());
    assert_eq!(doc.mixer_snapshot(), before.mixer_snapshot());
    assert_eq!(doc.history_state(), before.history_state());
}

fn unchanged(doc: &ProjectDocument, before: &ProjectDocument) {
    assert_content(doc, before);
    assert_eq!(doc.revision(), before.revision());
    assert_eq!(doc.next_redo, before.next_redo);
}

fn exercise(mut doc: ProjectDocument, operation: ProjectOperation) {
    let before = doc.clone();
    FAIL_NEXT_PLAN.set(true);
    assert_eq!(
        doc.submit(operation.clone()).unwrap_err(),
        EditError::HistoryStateMismatch
    );
    assert!(!FAIL_NEXT_PLAN.get());
    unchanged(&doc, &before);
    let change = doc.submit(operation.clone()).unwrap().unwrap();
    let after = doc.clone();
    assert_ne!(before.history_state(), after.history_state());
    FAIL_NEXT_PLAN.set(true);
    assert_eq!(
        doc.replay(&change.inverse).unwrap_err(),
        EditError::HistoryStateMismatch
    );
    assert!(!FAIL_NEXT_PLAN.get());
    unchanged(&doc, &after);
    let redo = doc.replay(&change.inverse).unwrap();
    assert_content(&doc, &before);
    let pending = doc.clone();
    assert!(pending.next_redo.is_some());
    // A new command at the current revision must reach the linked plan.
    // Rejecting it must leave the original branch available for Redo.
    let fresh = match operation {
        ProjectOperation::Arrangement(patch) => {
            ProjectOperation::Arrangement(doc.arrangement_patch(patch.op))
        }
        ProjectOperation::Structure(patch) => {
            ProjectOperation::Structure(doc.structure_patch(patch.op))
        }
        _ => unreachable!(),
    };
    FAIL_NEXT_PLAN.set(true);
    assert_eq!(
        doc.submit(fresh).unwrap_err(),
        EditError::HistoryStateMismatch
    );
    assert!(!FAIL_NEXT_PLAN.get());
    unchanged(&doc, &pending);
    FAIL_NEXT_PLAN.set(true);
    assert_eq!(
        doc.replay(&redo.inverse).unwrap_err(),
        EditError::HistoryStateMismatch
    );
    assert!(!FAIL_NEXT_PLAN.get());
    unchanged(&doc, &pending);
    doc.replay(&redo.inverse).unwrap();
    assert_content(&doc, &after);
}

#[test]
fn arrangement_order_keys_and_automation_survive_a_late_failure() {
    let xml = include_str!("../../../../../../fixtures/automation-gain.blue")
        .replace("<channel><name>1", r#"<channel association="1"><name>1"#)
        .replace(r#"<soundLayer name="Layer 1">"#, r#"<soundLayer name="Layer 1"><parameterId>source-level</parameterId>"#)
        .replacen("</channel>", r#"<parameter name="Volume" label="dB" uniqueId="source-level" min="-96" max="12" value="0" bdresolution="-1" automationEnabled="true"><line version="2" min="-96" max="12" bdresolution="-1" rightBound="false"><linePoint x="0" y="0"/><linePoint x="2" y="-6"/></line></parameter></channel>"#, 1);
    let doc = load(&xml);
    let target = doc.instrument_targets()[0].id.clone();
    for edit in [
        ArrangementEdit::Remove {
            target: target.clone(),
        },
        ArrangementEdit::Renumber {
            target,
            id: "7".into(),
        },
        ArrangementEdit::Add {},
    ] {
        let operation = ProjectOperation::Arrangement(doc.arrangement_patch(edit));
        exercise(doc.clone(), operation);
    }
}

fn tracks() -> ProjectDocument {
    let xml = include_str!("../../../../../../fixtures/mixer-track-audio-interleaved.blue")
        .replace(r#"listName="Track audio""#, r#"listName="Mixer name""#)
        .replace(
            "</blueData>",
            r##"<clips version="1"><scene id="s" name="Scene" color="#abcdef">
            <stop groupId="track-audio" trackId="mono-track"/>
            <stop groupId="track-audio" trackId="stereo-track"/>
        </scene></clips></blueData>"##,
        );
    load(&xml)
}

#[test]
fn track_cells_placements_and_channel_lists_survive_a_late_failure() {
    let doc = tracks();
    let timeline = doc.keyed_score_timeline();
    let group = &timeline[0];
    for edit in [
        StructureEdit::RemoveLayer {
            layer: group.layers[0].key.to_opaque_id(),
        },
        StructureEdit::RemoveGroup {
            group: group.key.to_opaque_id(),
        },
        StructureEdit::RemoveLayers {
            layers: group
                .layers
                .iter()
                .map(|row| row.key.to_opaque_id())
                .collect(),
            remove_empty_groups: true,
        },
    ] {
        let operation = ProjectOperation::Structure(doc.structure_patch(edit));
        exercise(doc.clone(), operation);
    }
}

#[test]
fn a_missing_mixer_list_blocks_rename_replay_before_either_name_changes() {
    let mut doc = tracks();
    let before = doc.clone();
    let rename = doc.structure_patch(StructureEdit::RenameGroup {
        group: doc.keyed_score_timeline()[0].key.to_opaque_id(),
        name: "New name".into(),
    });
    let change = doc
        .submit(ProjectOperation::Structure(rename))
        .unwrap()
        .unwrap();
    let link = doc.current.as_mut().unwrap().mixer.groups[0]
        .association
        .take();
    let missing = doc.clone();
    assert_eq!(
        doc.replay(&change.inverse).unwrap_err(),
        EditError::InvalidMixerGroupAssociation
    );
    unchanged(&doc, &missing);
    doc.current.as_mut().unwrap().mixer.groups[0].association = link;
    doc.replay(&change.inverse).unwrap();
    assert_content(&doc, &before);
}
