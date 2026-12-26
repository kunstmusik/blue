//! Shared-definition history changes and detached score resource preparation.
use super::super::{
    Content, Group, MAX_REFERENCE_DEPTH, Object, Score,
    nodes::{ScoreNode, ScoreNodeKind},
    placement::{Coordinate, SoundObjectFields, TimeBehavior, edit::checked_end},
    processors::{Processor, Tuning},
    selection::ScoreClipboard,
};
use crate::{
    project::{
        BlueData, EditError,
        editing::identity::IdentityIndex,
        timing::prepare_states,
        xml::{Element, MAX_ELEMENT_DEPTH, Writer},
    },
    time::TimeContext,
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

#[derive(Retained, Clone, Debug)]
pub(in crate::project::score) enum DefinitionHistory {
    Remove {
        id: String,
        slot: usize,
    },
    Insert {
        id: String,
        slot: usize,
        object: Arc<Object>,
    },
    Replace {
        id: String,
        slot: usize,
        object: Arc<Object>,
    },
}

impl DefinitionHistory {
    pub(in crate::project::score) fn replay(&self, score: &mut Score) -> (Self, String) {
        match self {
            Self::Remove { id, slot } => {
                let (removed, object) = score.library.remove(*slot);
                debug_assert_eq!(&removed, id);
                (
                    Self::Insert {
                        id: id.clone(),
                        slot: *slot,
                        object: Arc::new(object),
                    },
                    id.clone(),
                )
            }
            Self::Insert { id, slot, object } => {
                score
                    .library
                    .insert(*slot, (id.clone(), (**object).clone()));
                (
                    Self::Remove {
                        id: id.clone(),
                        slot: *slot,
                    },
                    id.clone(),
                )
            }
            Self::Replace { id, slot, object } => {
                debug_assert_eq!(&score.library[*slot].0, id);
                let old = std::mem::replace(&mut score.library[*slot].1, (**object).clone());
                (
                    Self::Replace {
                        id: id.clone(),
                        slot: *slot,
                        object: Arc::new(old),
                    },
                    id.clone(),
                )
            }
        }
    }
}

pub(in crate::project::score) fn add_definition(
    score: &mut Score,
    index: &IdentityIndex,
    xml: &str,
) -> Result<(DefinitionHistory, String), EditError> {
    let (object, _) = read_object(xml, &score.context)?;
    ensure_detached(&object)?;
    check_library_encoding(&object, &score.context)?;
    let slot = score.library.len();
    // Share the monotonic allocation counter with placement keys. A deletion
    // or a new branch after Undo must not give an old reference a new meaning.
    let id = index.allocate_shared_definition()?;
    score.library.push((id.clone(), object));
    Ok((
        DefinitionHistory::Remove {
            id: id.clone(),
            slot,
        },
        id,
    ))
}

pub(in crate::project::score) fn remove_definition(
    project: &mut BlueData,
    id: &str,
) -> Result<(DefinitionHistory, String), EditError> {
    let slot = definition_slot(&project.score, id)?;
    if project
        .stored_score_roots()
        .any(|node| uses_definition(node, id))
    {
        return Err(EditError::SharedSoundObjectInUse);
    }
    let (id, object) = project.score.library.remove(slot);
    Ok((
        DefinitionHistory::Insert {
            id: id.clone(),
            slot,
            object: Arc::new(object),
        },
        id,
    ))
}

pub(in crate::project::score) fn replace_definition(
    project: &mut BlueData,
    id: &str,
    xml: &str,
) -> Result<Option<(DefinitionHistory, String)>, EditError> {
    let slot = definition_slot(&project.score, id)?;
    let (object, diagnostic) = read_object(xml, &project.score.context)?;
    let previous = &project.score.library[slot].1;
    let previous_xml = object_xml(previous);
    let changed_xml = object_xml(&object);
    if previous_xml == changed_xml {
        return Ok(None);
    }
    if automation_ids(previous) != automation_ids(&object) {
        return Err(EditError::ProjectBoundSoundObject);
    }
    check_library_encoding(&object, &project.score.context)?;
    // Validate a temporarily installed candidate against all its uses. The
    // document has exclusive access here. On rejection put the old value
    // back before returning; no owner sees the candidate or a history entry.
    let original = std::mem::replace(&mut project.score.library[slot].1, object);
    if let Err(error) = validate_project_references(project, id, &diagnostic) {
        project.score.library[slot].1 = original;
        return Err(error);
    }
    let id = id.to_owned();
    Ok(Some((
        DefinitionHistory::Replace {
            id: id.clone(),
            slot,
            object: Arc::new(original),
        },
        id,
    )))
}

impl Score {
    /// Read a clip snapshot that stays in its own project, where an external
    /// tuning still names the same file.
    pub(in crate::project) fn snapshot_sound(&self, node: Element) -> Result<Object, EditError> {
        Ok(decode_object(node, self.time_context())?.0)
    }

    pub(in crate::project) fn clipboard_sound(&self, node: Element) -> Result<Object, EditError> {
        let (object, _) = decode_object(node, self.time_context())?;
        require_embedded_clip_scales(self, &object)?;
        Ok(object)
    }

    /// The forms in which a clip's sound can leave Clips: standalone XML for
    /// Blue Live and libraries, and a Score clipboard. Each is absent when
    /// the sound can't travel that way.
    pub(in crate::project) fn clip_copy_forms(
        &self,
        object: &Object,
        document: &str,
    ) -> (Option<String>, Option<ScoreClipboard>) {
        let mut object = object.clone();
        object.basic.start = Coordinate::beats(0.);
        (
            standalone_xml(&object, self.time_context()).ok(),
            ScoreClipboard::from_object(&object, self.time_context(), document).ok(),
        )
    }

    pub(in crate::project) fn library_clip_xml(&self, node: Element) -> Result<Object, EditError> {
        let (object, _) = decode_object(node, self.time_context())?;
        ensure_detached(&object)?;
        require_embedded_clip_scales(self, &object)?;
        Ok(object)
    }

    pub(in crate::project) fn library_clip_definition(
        &self,
        id: &str,
        linked: bool,
    ) -> Result<Object, EditError> {
        let definition = &self.library[definition_slot(self, id)?].1;
        require_embedded_clip_scales(self, definition)?;
        if linked {
            if id == "null" {
                return Err(EditError::InvalidSharedSoundObjectReference);
            }
            let mut instance = shared_instance(id, definition, 0.);
            instance.basic.duration = definition.basic.duration;
            Ok(instance)
        } else {
            // Preserve intentional project-local references inside an
            // independent copy of the selected definition.
            Ok(definition.clone())
        }
    }

    pub(in crate::project) fn normalize_clip_source(
        &self,
        object: &mut Object,
    ) -> Result<(), EditError> {
        if !object.duration().is_finite() || object.duration() <= 0. {
            return Err(EditError::InvalidClipContent);
        }
        object.basic.start = Coordinate::beats(0.);
        let node = project_element(object, self.time_context())?;
        let ids = definition_indices(self);
        validate_references(self, object, &node, &ids, &mut vec![None; ids.len()], true)?;
        check_track_type(terminal(self, object, None).0)
    }

    pub(in crate::project) fn validate_clip_placement(
        &self,
        object: &Object,
        path: &[usize],
    ) -> Result<(), EditError> {
        validate_placement(self, path, object).map(|_| ())
    }
}

// Library transfer has no filesystem host. Embedded scales are resolved;
// external Scala filename references need the caller to resolve them first.
fn require_embedded_clip_scales<'a>(score: &'a Score, object: &'a Object) -> Result<(), EditError> {
    let definitions = definition_indices(score);
    let mut seen = HashSet::new();
    let mut pending = vec![ScoreNode(ScoreNodeKind::Placement(object))];
    while let Some(node) = pending.pop() {
        let chain = match node.0 {
            ScoreNodeKind::Placement(object) => {
                if let Content::Instance(id) = &object.content
                    && seen.insert(id.as_str())
                    && let Some(&slot) = definitions.get(id.as_str())
                {
                    pending.push(ScoreNode(ScoreNodeKind::Placement(&score.library[slot].1)));
                }
                &object.basic.chain
            }
            ScoreNodeKind::Layer(layer) => &layer.chain,
            _ => {
                pending.extend(node.stored_children());
                continue;
            }
        };
        if chain
            .0
            .iter()
            .any(|processor| matches!(processor, Processor::Tune(_, Tuning::External { .. })))
        {
            return Err(EditError::UnresolvedClipLibraryTuning);
        }
        pending.extend(node.stored_children());
    }
    Ok(())
}

fn shared_instance(id: &str, definition: &Object, start: f64) -> Object {
    Object {
        basic: SoundObjectFields {
            name: definition.basic.name.clone(),
            background_color: definition.basic.background_color,
            start: Coordinate::beats(start),
            duration: Coordinate::beats(definition.duration()),
            behavior: TimeBehavior::Scale,
            repeat: None,
            chain: Default::default(),
        },
        content: Content::Instance(id.into()),
    }
}

pub(in crate::project::score) fn prepare_shared_placement(
    score: &Score,
    id: &str,
    path: &[usize],
    start: f64,
    linked: bool,
) -> Result<Object, EditError> {
    let definition = &score.library[definition_slot(score, id)?].1;
    if linked {
        if id == "null" {
            return Err(EditError::InvalidSharedSoundObjectReference);
        }
        let instance = shared_instance(id, definition, start);
        validate_placement_references(score, path, &instance)?;
        Ok(instance)
    } else {
        ensure_detached(definition)?;
        prepare_detached_placement(score, path, start, definition.clone())
    }
}

pub(in crate::project::score) fn validate_placement_references(
    score: &Score,
    layer: &[usize],
    object: &Object,
) -> Result<(), EditError> {
    let node = validate_placement(score, layer, object)?;
    let ids = definition_indices(score);
    let height = validate_references(
        score,
        object,
        &node,
        &ids,
        &mut vec![None; ids.len()],
        false,
    )?;
    // The loader counts the root PolyObject and each containing placement.
    let poly_ancestors = if matches!(score.groups.get(layer[0]), Some(Group::Poly(_))) {
        layer.len() / 2
    } else {
        0
    };
    if poly_ancestors + height > MAX_REFERENCE_DEPTH {
        return Err(EditError::InvalidSharedSoundObjectReference);
    }
    Ok(())
}

pub(in crate::project::score) fn prepare_standalone_placement(
    score: &Score,
    xml: &str,
    path: &[usize],
    start: f64,
) -> Result<Object, EditError> {
    let (object, _) = read_object(xml, &score.context)?;
    ensure_detached(&object)?;
    prepare_detached_placement(score, path, start, object)
}

fn prepare_detached_placement(
    score: &Score,
    path: &[usize],
    start: f64,
    mut object: Object,
) -> Result<Object, EditError> {
    // Match Electron's transferSoundObjectTiming for the moved wrapper.
    // Authored coordinates inside an independent PolyObject stay intact.
    object.basic.start = Coordinate::beats(start);
    object.basic.duration = Coordinate::beats(object.duration());
    validate_placement(score, path, &object)?;
    Ok(object)
}

pub(in crate::project::score) fn validate_placement(
    score: &Score,
    path: &[usize],
    object: &Object,
) -> Result<Element, EditError> {
    if score.in_pattern_group(path) {
        return Err(EditError::PatternPlacement);
    }
    let node = project_element(object, &score.context)?;
    if !score.accepts_phrase_depth(path, depth(&node)) {
        return Err(EditError::LayerXmlLimit);
    }
    checked_end(object.start(), object.duration(), &score.context)?;
    if let &[group, _] = path
        && matches!(score.groups.get(group), Some(Group::Tracks { .. }))
    {
        check_track_type(terminal(score, object, None).0)?;
    }
    Ok(node)
}

fn definition_slot(score: &Score, id: &str) -> Result<usize, EditError> {
    score
        .library
        .iter()
        .position(|(key, _)| key == id)
        .ok_or(EditError::MissingSharedSoundObject)
}

fn definition_indices(score: &Score) -> HashMap<&str, usize> {
    score
        .library
        .iter()
        .enumerate()
        .map(|(slot, (id, _))| (id.as_str(), slot))
        .collect()
}

/// Track acceptance follows the Instance's definition just as Electron's
/// propagated Track descriptor does. Frozen originals are dependences, not
/// replacements for the playback type of their own wrapper.
fn terminal<'a>(
    score: &'a Score,
    mut object: &'a Object,
    changed: Option<&str>,
) -> (&'a Object, bool) {
    let mut affected = false;
    for _ in 0..64 {
        let Content::Instance(id) = &object.content else {
            break;
        };
        let Ok(slot) = definition_slot(score, id) else {
            break;
        };
        affected |= changed == Some(id);
        object = &score.library[slot].1;
    }
    (object, affected)
}

fn check_track_type(object: &Object) -> Result<(), EditError> {
    match object.content {
        Content::Poly(_) => Err(EditError::TrackPolyObject),
        Content::Audio { .. } => Err(EditError::TrackAudioFile),
        _ => Ok(()),
    }
}

fn validate_project_references(
    project: &BlueData,
    changed: &str,
    diagnostic: &Element,
) -> Result<(), EditError> {
    let score = &project.score;
    let ids = definition_indices(score);
    let mut heights = vec![None; ids.len()];
    for object in score
        .groups
        .iter()
        .flat_map(Group::objects)
        .chain(score.library.iter().map(|(_, object)| object))
        .chain(project.live.sounds())
    {
        validate_references(score, object, diagnostic, &ids, &mut heights, false)?;
    }
    let mut clip_heights = vec![None; ids.len()];
    for clip in project
        .clips
        .iter()
        .flat_map(crate::project::clips::Clips::sounds)
    {
        validate_references(score, clip, diagnostic, &ids, &mut clip_heights, true)?;
        let (object, affected) = terminal(score, clip, Some(changed));
        if affected {
            check_track_type(object)?;
        }
    }
    for group in &score.groups {
        if let Group::Tracks { layers, .. } = group {
            for placement in layers.iter().flat_map(|layer| &layer.objects) {
                let (object, affected) = terminal(score, placement, Some(changed));
                if affected {
                    check_track_type(object)?;
                }
            }
        }
    }
    Ok(())
}

fn validate_references(
    score: &Score,
    object: &Object,
    diagnostic: &Element,
    ids: &HashMap<&str, usize>,
    heights: &mut [Option<usize>],
    require_bound: bool,
) -> Result<usize, EditError> {
    object
        .validate_refs(diagnostic, &score.library, ids, heights, 0, require_bound)
        .map_err(|_| EditError::InvalidSharedSoundObjectReference)
}

fn uses_definition(node: ScoreNode<'_>, id: &str) -> bool {
    if id == "null" {
        return false;
    }
    matches!(node.0, ScoreNodeKind::Placement(Object { content: Content::Instance(target), .. }) if target == id)
        || node
            .stored_children()
            .any(|child| uses_definition(child, id))
}

fn automation_ids(object: &Object) -> Vec<&str> {
    fn collect<'a>(node: ScoreNode<'a>, ids: &mut Vec<&'a str>) {
        if let ScoreNodeKind::Layer(layer) = node.0 {
            ids.extend(layer.automation_ids.iter().map(String::as_str));
        }
        for child in node.stored_children() {
            collect(child, ids);
        }
    }
    let mut ids = Vec::new();
    collect(ScoreNode(ScoreNodeKind::Placement(object)), &mut ids);
    ids
}

pub(in crate::project::score) fn has_instance(node: ScoreNode<'_>) -> bool {
    matches!(
        node.0,
        ScoreNodeKind::Placement(Object {
            content: Content::Instance(_),
            ..
        })
    ) || node.stored_children().any(has_instance)
}

pub(in crate::project::score) fn ensure_detached(object: &Object) -> Result<(), EditError> {
    if has_instance(ScoreNode(ScoreNodeKind::Placement(object)))
        || !automation_ids(object).is_empty()
    {
        return Err(EditError::ProjectBoundSoundObject);
    }
    Ok(())
}

pub(in crate::project::score) fn standalone_xml(
    object: &Object,
    context: &TimeContext,
) -> Result<String, EditError> {
    ensure_detached(object)?;
    let mut writer = Writer::for_effect_transfer();
    object.write(&mut writer, None);
    let xml = writer.finish();
    read_object(&xml, context)?;
    Ok(xml)
}

fn object_xml(object: &Object) -> String {
    let mut writer = Writer::default();
    object.write(&mut writer, None);
    writer.finish()
}

fn read_object(xml: &str, context: &TimeContext) -> Result<(Object, Element), EditError> {
    let node = Element::parse(xml).map_err(|_| EditError::InvalidSoundObjectXml)?;
    decode_object(node, context)
}

pub(in crate::project::score) fn decode_object(
    mut node: Element,
    context: &TimeContext,
) -> Result<(Object, Element), EditError> {
    if node.name != "soundObject" {
        return Err(EditError::InvalidSoundObjectXml);
    }
    let mut warnings = vec![];
    prepare_states(&mut node, &mut warnings).map_err(|_| EditError::InvalidSoundObjectXml)?;
    let object = Object::read(&node, false, false, context, &mut warnings)
        .map_err(|_| EditError::InvalidSoundObjectXml)?;
    Ok((object, node))
}

fn project_element(object: &Object, context: &TimeContext) -> Result<Element, EditError> {
    let node = Element::parse(&object_xml(object)).map_err(|_| EditError::LayerXmlLimit)?;
    let (_, node) = decode_object(node, context)?;
    Ok(node)
}

fn depth(node: &Element) -> usize {
    node.children
        .iter()
        .map(|child| 1 + depth(child))
        .max()
        .unwrap_or(0)
}

fn check_library_encoding(object: &Object, context: &TimeContext) -> Result<(), EditError> {
    // The root resource acquires the <blueData>/<soundObjectLibrary> parents.
    if 2 + depth(&project_element(object, context)?) > MAX_ELEMENT_DEPTH as usize {
        return Err(EditError::LayerXmlLimit);
    }
    Ok(())
}
