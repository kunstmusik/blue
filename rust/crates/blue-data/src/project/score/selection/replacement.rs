//! Build and validate detached replacements before consuming any placement.
use super::super::{SoundLayer, structure::NewPlacement};
use super::*;
use crate::project::{ClipKey, audio_clip::AudioClip, xml::Element};

// Same detached XML expansion budget as Clips placement. Apply it before
// parsing even once for menu preflight or cloning a destination payload.
const MAX_COPIED_XML_BYTES: usize = 32 * 1024 * 1024;

#[derive(Retained, Clone, Debug)]
pub(super) struct AudioSwap {
    pub(super) layer: NodeId,
    pub(super) slot: usize,
    pub(super) keys: DetachedKeys,
    pub(super) clip: AudioClip,
}

impl ProjectDocument {
    /// Validate the same detached payload and destinations as command submission.
    pub fn can_replace_track_audio(&self, targets: &[String], xml: &str) -> bool {
        self.project().is_some_and(|project| {
            prepare_audio(project, &self.identities, &self.document, targets, xml).is_ok()
        })
    }
}

pub(super) fn prepare_audio(
    project: &crate::project::BlueData,
    index: &IdentityIndex,
    document: &str,
    targets: &[String],
    xml: &str,
) -> Result<Vec<(Source, AudioClip)>, EditError> {
    let score = &project.score;
    let (sources, _) = resolve_targets(
        score,
        index,
        document,
        targets.iter().map(String::as_str),
        true,
    )?;
    if xml.len().saturating_mul(sources.len()) > MAX_COPIED_XML_BYTES {
        return Err(EditError::LayerXmlLimit);
    }
    let nodes = Element::parsed_document(xml)
        .map_err(|_| EditError::InvalidClipContent)?
        .descendants()
        .count();
    if nodes.saturating_mul(sources.len()) > crate::project::xml::MAX_NODES as usize {
        return Err(EditError::LayerXmlLimit);
    }
    let donor = AudioClip::from_buffer(xml)?;
    let playback = project.track_audio_clock();
    donor.track_edit_bounds(&score.context, playback.as_ref())?;
    sources
        .into_iter()
        .map(|source| {
            let destination = score
                .placed_clip(&source.path)
                .ok_or(EditError::InvalidClipTarget)?;
            let (start, duration) =
                destination.track_edit_bounds(&score.context, playback.as_ref())?;
            checked_end(start, duration, &score.context)?;
            let (clip, span) =
                donor.replacement_at(destination, &score.context, playback.as_ref(), duration)?;
            checked_end(start, span, &score.context)?;
            Ok((source, clip))
        })
        .collect()
}

// History restores both the exact detached identities and the authored slot.
// Never remove and append: each clip also owns an interleaving boundary.
pub(super) fn swap_audio(
    score: &mut Score,
    index: &mut IdentityIndex,
    document: &str,
    plan: impl Iterator<Item = AudioSwap>,
) -> (Inverse, SelectionChange) {
    let document = Arc::<str>::from(document);
    let mut inverse = Vec::with_capacity(plan.size_hint().0);
    let mut targets = Vec::with_capacity(plan.size_hint().0);
    for AudioSwap {
        layer,
        slot,
        keys,
        clip,
    } in plan
    {
        let key = index.children(layer)[slot];
        let path = index
            .score_path(key, Kind::Clip)
            .expect("validated Track slot");
        let value = score.placed_clip_mut(&path).expect("validated audio clip");
        let old = std::mem::replace(value, clip);
        targets.push(ClipKey::new(&document, keys.id()).to_opaque_id());
        let previous = index.swap_track_clip(layer, slot, keys);
        inverse.push(AudioSwap {
            layer,
            slot,
            keys: previous,
            clip: old,
        });
    }
    (
        Inverse::Audio(inverse.into()),
        SelectionChange::Added { targets },
    )
}

impl ProjectDocument {
    /// Menu preflight shares the command's target and reference checks.
    /// Revalidate when submitting against the captured document revision.
    pub fn can_replace_score_selection(
        &self,
        targets: &[String],
        clipboard: &ScoreClipboard,
    ) -> bool {
        self.project().is_some_and(|project| {
            prepare_replacements(
                &project.score,
                &self.identities,
                &self.document,
                targets,
                clipboard,
            )
            .is_ok()
        })
    }
}

fn prepare_replacements(
    score: &Score,
    index: &IdentityIndex,
    document: &str,
    targets: &[String],
    clipboard: &ScoreClipboard,
) -> Result<(Vec<Source>, Object), EditError> {
    let [entry] = clipboard.entries.as_slice() else {
        return Err(EditError::InvalidScoreClipboard);
    };
    if entry.layer_offset != 0 || entry.start_offset != 0. {
        return Err(EditError::InvalidScoreClipboard);
    }
    let (sources, _) =
        resolve_selection(score, index, document, targets.iter().map(String::as_str))?;
    if entry.xml.len().saturating_mul(sources.len()) > MAX_COPIED_XML_BYTES {
        return Err(EditError::LayerXmlLimit);
    }
    let mut replacement = entry.phrase(
        score,
        0.,
        clipboard.linked_document.as_deref() == Some(document),
    )?;
    // A replacement can expand a single clipboard resource into many
    // branches. Bound the fan-out before cloning any payload.
    let nodes = crate::project::xml::Element::parsed_document(&entry.xml)
        .map_err(|_| EditError::InvalidScoreClipboard)?
        .descendants()
        .count();
    if nodes.saturating_mul(sources.len()) > crate::project::xml::MAX_NODES as usize {
        return Err(EditError::LayerXmlLimit);
    }
    let mut validated_layers = HashSet::new();
    for source in &sources {
        let original = selection_object(score, &source.path)?;
        require_removable(original)?;
        replacement.basic.start = original.basic.start;
        replacement.basic.duration = original.basic.duration;
        // Geometry comes from the existing placement. The destination
        // depth, Track restrictions and reference graph are shared per layer.
        checked_end(replacement.start(), replacement.duration(), &score.context)?;
        if validated_layers.insert(source.layer) {
            library::validate_placement_references(
                score,
                &layer_path(index, source.layer)?,
                &replacement,
            )?;
        }
    }
    Ok((sources, replacement))
}

pub(super) fn replace_selection(
    score: &mut Score,
    index: &mut IdentityIndex,
    document: &str,
    targets: &[String],
    clipboard: &ScoreClipboard,
) -> Result<(Inverse, SelectionChange), EditError> {
    let (sources, replacement) = prepare_replacements(score, index, document, targets, clipboard)?;
    let copies = sources
        .iter()
        .map(|source| {
            let original = selection_object(score, &source.path)?;
            let mut object = replacement.clone();
            object.basic.start = original.basic.start;
            object.basic.duration = original.basic.duration;
            Ok(object)
        })
        .collect::<Result<Vec<_>, EditError>>()?;
    let branches = index.allocate_score_branches(
        copies
            .iter()
            .map(|object| ScoreNode(ScoreNodeKind::Placement(object))),
    )?;
    let mut restore = sources
        .iter()
        .rev()
        .map(|source| detach(score, index, source.key))
        .collect::<Vec<_>>();
    restore.reverse();
    let mut remove = Vec::with_capacity(sources.len());
    let mut targets = Vec::with_capacity(sources.len());
    for ((original, object), keys) in restore.iter().zip(copies).zip(branches) {
        let layer = original.layer;
        let position = original.position;
        remove.push(keys.id());
        targets.push(placement_target_id(document, keys.id(), &object));
        attach(
            score,
            index,
            Detached {
                keys,
                object,
                layer,
                position,
            },
        );
    }
    Ok((
        Inverse::Replace {
            remove: remove.into(),
            restore: restore.into(),
        },
        SelectionChange::Added { targets },
    ))
}

pub(super) fn paste_group(
    score: &mut Score,
    index: &mut IdentityIndex,
    document: &str,
    layer: &str,
    start: f64,
    clipboard: &ScoreClipboard,
) -> Result<(Inverse, SelectionChange), EditError> {
    let layer = parse_layer(document, layer)?;
    let path = layer_path(index, layer)?;
    score.check_new_placement(&path, NewPlacement::PolyObject)?;
    if !start.is_finite() || start < 0. {
        return Err(EditError::InvalidPlacementBounds);
    }
    if clipboard
        .entries
        .first()
        .is_none_or(|entry| entry.layer_offset != 0)
        || !clipboard
            .entries
            .iter()
            .any(|entry| entry.start_offset == 0.)
    {
        return Err(EditError::InvalidScoreClipboard);
    }
    let mut object = NewPlacement::PolyObject.object(start, -12566464);
    let Content::Poly(poly) = &mut object.content else {
        unreachable!()
    };
    poly.layers.clear();
    let mut duration = 0.0f64;
    let mut previous = 0;
    for entry in &clipboard.entries {
        // Row offsets come from an untrusted wire payload. Every output
        // layer requires at least one XML node, including intervening gaps.
        if entry.layer_offset < previous || entry.layer_offset >= crate::project::xml::MAX_NODES {
            return Err(EditError::InvalidScoreClipboard);
        }
        previous = entry.layer_offset;
        let mut child = entry.phrase(
            score,
            0.,
            clipboard.linked_document.as_deref() == Some(document),
        )?;
        child.basic.start = Coordinate::beats(entry.start_offset);
        duration = duration.max(checked_end(
            child.start(),
            child.duration(),
            &score.context,
        )?);
        let row = entry.layer_offset as usize;
        poly.layers
            .resize_with(row + 1, || SoundLayer::authored(None, 0));
        poly.layers[row].objects.push(child);
    }
    object.basic.duration = Coordinate::beats(duration);
    library::validate_placement_references(score, &path, &object)?;
    append_object(score, index, document, layer, object)
}
