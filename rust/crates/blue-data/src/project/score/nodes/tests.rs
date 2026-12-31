use super::{Kind, NodeId, ScoreNode, ScoreNodeKind, ScoreNodeMut};
use crate::project::{
    ProjectDocument, ProjectEdit, editing::identity::DetachedKeys, score::Object,
};

const XML: &str = include_str!("../../../../../../fixtures/targets.blue");

fn loaded() -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(XML, "targets.blue", "same:seed");
    assert!(report.ok, "{report:?}");
    doc
}

fn objects(doc: &mut ProjectDocument, layer: NodeId) -> &mut Vec<Object> {
    let path = doc.identities.score_path(layer, Kind::Layer).unwrap();
    let Some(ScoreNodeMut::Layer(layer)) = doc.current.as_mut().unwrap().score.node_mut(&path)
    else {
        panic!("the structural fixture requires a sound layer");
    };
    assert!(layer.audio.is_empty());
    &mut layer.objects
}

fn take(doc: &mut ProjectDocument, layer: NodeId, slot: usize) -> (Object, DetachedKeys) {
    let key = doc.identities.children(layer)[slot];
    let placement = objects(doc, layer).remove(slot);
    let keys = doc.identities.remove(key).unwrap();
    doc.identities.debug_validate(doc.project().unwrap());
    (placement, keys)
}

fn put(doc: &mut ProjectDocument, layer: NodeId, slot: usize, entry: (Object, DetachedKeys)) {
    let (placement, keys) = entry;
    objects(doc, layer).insert(slot, placement);
    doc.identities.insert(Some(layer), slot, keys);
    doc.identities.debug_validate(doc.project().unwrap());
}

fn duplicate(doc: &mut ProjectDocument, layer: NodeId, from: usize, to: usize) {
    let object = objects(doc, layer)[from].clone();
    let keys = doc
        .identities
        .allocate_score_branch(ScoreNode(ScoreNodeKind::Placement(&object)))
        .unwrap();
    put(doc, layer, to, (object, keys));
}

#[test]
fn reordered_equal_siblings_keep_their_original_text_targets() {
    let mut doc = loaded();
    let layer = doc.identities.children(doc.identities.groups()[0])[0];
    duplicate(&mut doc, layer, 0, 1);

    let before = doc.score_targets();
    assert_eq!(before[0].name, before[1].name);
    assert_eq!(before[0].text, before[1].text);
    assert_ne!(before[0].id, before[1].id);

    let timeline = doc.keyed_score_timeline();
    let first = &timeline[0].layers[0].objects[0];
    let second = &timeline[0].layers[0].objects[1];
    assert_ne!(first.key, second.key);
    assert_eq!(first.target.as_ref(), Some(&before[0].id));
    assert_eq!(second.target.as_ref(), Some(&before[1].id));

    let moved = take(&mut doc, layer, 1);
    put(&mut doc, layer, 0, moved);
    let reordered = doc.keyed_score_timeline();
    assert_eq!(
        reordered[0].layers[0].objects,
        [
            second.clone(),
            first.clone(),
            timeline[0].layers[0].objects[2].clone()
        ]
    );
    let mut expected = vec![before[1].clone(), before[0].clone(), before[2].clone()];
    assert_eq!(doc.score_targets(), expected);

    let text = "i1 0 2 660 0.2";
    let patch = doc.patch(
        Some(before[1].id.clone()),
        ProjectEdit {
            score_text: Some(text.into()),
            ..Default::default()
        },
    );
    doc.apply_patch(patch).unwrap();
    expected[0].text = text.into();
    assert_eq!(doc.score_targets(), expected);
    assert_eq!(doc.keyed_score_timeline(), reordered);
}

#[test]
fn reorder_resolves_nested_text_by_key_and_detach_restores_exact_keys() {
    let mut doc = loaded();
    let initial = doc.keyed_score_timeline();
    let layer = doc.identities.children(doc.identities.groups()[0])[0];
    let before = doc.score_targets();
    let outer = &initial[0].layers[0].objects[0];
    let nested = &initial[0].layers[0].objects[1];
    assert_eq!(outer.name, nested.layers[0].objects[0].name);

    let moved = take(&mut doc, layer, 0);
    put(&mut doc, layer, 1, moved);
    let after_move = doc.keyed_score_timeline();
    assert_eq!(after_move[0].key, initial[0].key);
    assert_eq!(after_move[0].layers[0].key, initial[0].layers[0].key);
    assert_eq!(
        after_move[0].layers[0].objects,
        [nested.clone(), outer.clone()]
    );
    assert_eq!(doc.score_targets(), [before[1].clone(), before[0].clone()]);

    let edit = ProjectEdit {
        score_text: Some("i1 0 2 660 0.2".into()),
        ..Default::default()
    };
    let undo = doc
        .apply_patch(doc.patch(Some(before[1].id.clone()), edit.clone()))
        .unwrap();
    assert_eq!(
        doc.score_targets()[0].text,
        edit.score_text.as_deref().unwrap()
    );
    assert_eq!(doc.score_targets()[1], before[0]);
    let canonical = doc.project().unwrap().save_xml();
    let csd = doc.to_csd().unwrap();

    let detached = take(&mut doc, layer, 0);
    let rejected = doc.patch(
        Some(before[1].id.clone()),
        ProjectEdit {
            title: Some("should not apply".into()),
            ..Default::default()
        },
    );
    let detached_xml = doc.project().unwrap().save_xml();
    assert!(doc.apply_patch(rejected).is_err());
    assert_eq!(doc.project().unwrap().save_xml(), detached_xml);
    assert_eq!(doc.score_targets(), [before[0].clone()]);
    put(&mut doc, layer, 0, detached);
    assert_eq!(doc.keyed_score_timeline(), after_move);
    assert_eq!(doc.project().unwrap().save_xml(), canonical);
    assert_eq!(doc.to_csd().unwrap(), csd);
    doc.apply_patch(undo).unwrap();
    assert_eq!(doc.score_targets(), [before[1].clone(), before[0].clone()]);

    // The convenience edit follows the current first phrase after reordering.
    doc.edit(edit).unwrap();
    assert_eq!(doc.score_targets()[0].id, before[1].id);
    assert!(doc.score_targets()[0].text.contains("660"));
    assert_eq!(doc.score_targets()[1], before[0]);
}

#[test]
fn duplicated_subtree_gets_fresh_keys_even_after_its_inverse_is_discarded() {
    let mut doc = loaded();
    let canonical = doc.project().unwrap().save_xml();
    let layer = doc.identities.children(doc.identities.groups()[0])[0];
    let initial = doc.keyed_score_timeline();
    let source = &initial[0].layers[0].objects[1];
    duplicate(&mut doc, layer, 1, 2);
    let first = doc.keyed_score_timeline();
    let copy = &first[0].layers[0].objects[2];
    assert_eq!(&first[0].layers[0].objects[1], source);
    assert_ne!(copy.key, source.key);
    assert_ne!(copy.layers[0].key, source.layers[0].key);
    assert_ne!(
        copy.layers[0].objects[0].key,
        source.layers[0].objects[0].key
    );
    assert_ne!(
        copy.layers[0].objects[0].target,
        source.layers[0].objects[0].target
    );
    assert_eq!(doc.score_targets()[2].text, doc.score_targets()[1].text);

    let removed = take(&mut doc, layer, 2);
    assert_eq!(doc.keyed_score_timeline(), initial);
    assert_eq!(doc.project().unwrap().save_xml(), canonical);
    put(&mut doc, layer, 2, removed);
    assert_eq!(doc.keyed_score_timeline(), first);
    drop(take(&mut doc, layer, 2));

    duplicate(&mut doc, layer, 1, 2);
    let now = doc.keyed_score_timeline();
    let new_copy = &now[0].layers[0].objects[2];
    assert_ne!(new_copy.key, copy.key);
    assert_ne!(new_copy.layers[0].key, copy.layers[0].key);
    assert_ne!(
        new_copy.layers[0].objects[0].key,
        copy.layers[0].objects[0].key
    );
    assert_ne!(
        new_copy.layers[0].objects[0].target,
        copy.layers[0].objects[0].target
    );
}
