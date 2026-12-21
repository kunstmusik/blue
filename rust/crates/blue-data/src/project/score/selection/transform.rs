//! ScoreTimeCanvas transforms operate on beat positions. Retain authored
//! coordinate units and atomically validate every destination before mutation.
use super::super::{SoundLayer, structure::NewPlacement};
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum SelectionTransform {
    #[serde(deserialize_with = "super::super::object_properties::empty_edit")]
    AlignLeft,
    #[serde(deserialize_with = "super::super::object_properties::empty_edit")]
    AlignCenter,
    #[serde(deserialize_with = "super::super::object_properties::empty_edit")]
    AlignRight,
    #[serde(deserialize_with = "super::super::object_properties::empty_edit")]
    FollowTheLeader,
    #[serde(deserialize_with = "super::super::object_properties::empty_edit")]
    Reverse,
    Shift {
        beats: f64,
    },
}

impl SelectionTransform {
    pub fn label(self) -> &'static str {
        match self {
            Self::AlignLeft => "Align Left",
            Self::AlignCenter => "Align Center",
            Self::AlignRight => "Align Right",
            Self::FollowTheLeader => "Follow the Leader",
            Self::Reverse => "Reverse Score Objects",
            Self::Shift { .. } => "Shift Score Objects",
        }
    }

    pub(super) fn plan(
        self,
        score: &Score,
        sources: &[Source],
    ) -> Result<Vec<Relocation>, EditError> {
        if sources.len() < 2 && !matches!(self, Self::Shift { .. }) {
            return Err(EditError::EmptyScoreSelection);
        }
        let mut entries = Vec::with_capacity(sources.len());
        let mut first = f64::INFINITY;
        let mut end = 0.0f64;
        let mut min_center = f64::INFINITY;
        let mut max_center = 0.0f64;
        for source in sources {
            let fields = score.generic_placement(&source.path)?;
            let start = fields.start.beats;
            let duration = fields.duration.beats;
            first = first.min(start);
            end = end.max(checked_end(start, duration, &score.context)?);
            let center = start + duration / 2.;
            min_center = min_center.min(center);
            max_center = max_center.max(center);
            entries.push((source, fields.start, duration));
        }
        // Stable ties follow the visible row and authored slot order.
        let mut ordered: Vec<_> = (0..entries.len()).collect();
        ordered.sort_by(|&a, &b| {
            entries[a]
                .1
                .beats
                .partial_cmp(&entries[b].1.beats)
                .expect("validated beats")
        });
        let mut targets = vec![0.; entries.len()];
        let mut cursor = first;
        for (i, &slot) in ordered.iter().enumerate() {
            let (_, start, duration) = entries[slot];
            targets[slot] = match self {
                Self::AlignLeft => first,
                Self::AlignCenter => (min_center.midpoint(max_center) - duration / 2.).max(0.),
                Self::AlignRight => (end - duration).max(0.),
                Self::FollowTheLeader => {
                    let value = cursor;
                    cursor += duration;
                    value
                }
                Self::Reverse => entries[ordered[ordered.len() - 1 - i]].1.beats,
                Self::Shift { beats } => start.beats + beats,
            };
        }
        let mut changed = false;
        let mut plan = Vec::with_capacity(sources.len());
        for ((source, original, duration), beat) in entries.into_iter().zip(targets) {
            let start = coordinate_at(original, beat, false, &score.context)?;
            checked_end(start.beats, duration, &score.context)?;
            changed |= start != original;
            plan.push(Relocation {
                key: source.key,
                layer: source.layer,
                start,
                position: None,
            });
        }
        if !changed {
            plan.clear();
        }
        Ok(plan)
    }
}

pub(super) fn group(
    score: &mut Score,
    index: &mut IdentityIndex,
    document: &str,
    targets: &[String],
    destination: &str,
) -> Result<(Inverse, SelectionChange), EditError> {
    let (sources, surface) =
        resolve_selection(score, index, document, targets.iter().map(String::as_str))?;
    let layer = parse_layer(document, destination)?;
    let path = layer_path(index, layer)?;
    surface.row(layer)?;
    score.check_new_placement(&path, NewPlacement::PolyObject)?;
    let mut start = f64::INFINITY;
    let mut rows = std::collections::BTreeMap::new();
    for source in &sources {
        let object = score.generic_object(&source.path)?;
        start = start.min(object.start());
        checked_end(object.start(), object.duration(), &score.context)?;
        let row = rows
            .entry(surface.row(source.layer)?)
            .or_insert_with(|| SoundLayer::authored(None, 0));
        row.objects.push(object.clone());
    }
    let mut object = NewPlacement::PolyObject.object(start, -12566464);
    let Content::Poly(poly) = &mut object.content else {
        unreachable!()
    };
    // Keep every intervening row, including rows with no selected placements.
    let first = *rows.first_key_value().expect("validated selection").0;
    let last = *rows.last_key_value().expect("validated selection").0;
    poly.layers = (first..=last)
        .map(|row| {
            rows.remove(&row)
                .unwrap_or_else(|| SoundLayer::authored(None, 0))
        })
        .collect();
    let mut duration = 0.0f64;
    for row in &mut poly.layers {
        for child in &mut row.objects {
            // Electron normalizes child starts to beats. Re-encoding an offset
            // in frames, ticks or clock fields would round it on the new origin.
            child.basic.start = Coordinate::beats(child.start() - start);
            duration = duration.max(checked_end(
                child.start(),
                child.duration(),
                &score.context,
            )?);
        }
    }
    object.basic.duration = Coordinate::beats(duration);
    library::validate_placement(score, &path, &object)?;
    let keys = index.allocate_score_branch(ScoreNode(ScoreNodeKind::Placement(&object)))?;
    let mut original = sources
        .iter()
        .rev()
        .map(|s| detach(score, index, s.key))
        .collect::<Vec<_>>();
    original.reverse();
    let position = current_layer(score, index, layer).append_position();
    let id = keys.id();
    let target = placement_target_id(document, id, &object);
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
    Ok((
        Inverse::Replace {
            remove: Arc::from([id]),
            restore: original.into(),
        },
        SelectionChange::Added {
            targets: vec![target],
        },
    ))
}

pub(super) fn replace(
    score: &mut Score,
    index: &mut IdentityIndex,
    document: &str,
    remove: &[NodeId],
    restore: &[Detached],
) -> (Inverse, SelectionChange) {
    let mut old = remove
        .iter()
        .rev()
        .map(|key| detach(score, index, *key))
        .collect::<Vec<_>>();
    old.reverse();
    let mut targets = Vec::with_capacity(restore.len());
    let mut keys = Vec::with_capacity(restore.len());
    for item in restore {
        let id = item.keys.id();
        targets.push(placement_target_id(document, id, &item.object));
        keys.push(id);
        attach(score, index, item.clone());
    }
    (
        Inverse::Replace {
            remove: keys.into(),
            restore: old.into(),
        },
        SelectionChange::Added { targets },
    )
}
