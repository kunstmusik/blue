//! Attach direct PianoRoll note identity before sorting the detached schedule.
use super::{
    Content, FieldBudget, Group, InstrumentSyntax, MAX_REPEAT_EVENTS, Score, TimeBehavior,
};
use crate::project::{
    CompileError, MAX_SCHEDULED_PFIELDS, PianoNoteKey, PlacementKey, ScheduledScoreEvent,
    editing::identity::IdentityIndex, format::blue_number,
};
use std::sync::Arc;

const PATH: &str = "/blueData/score";

impl Score {
    pub(in crate::project) fn scheduled_piano_events(
        &self,
        document: &Arc<str>,
        identities: &IdentityIndex,
        target: u32,
        required_fields: usize,
        track_window: Option<std::ops::Range<f64>>,
    ) -> Result<Vec<ScheduledScoreEvent>, CompileError> {
        let invalid = |reason| CompileError::new(PATH, reason);
        let track = track_window.is_some();
        let (layers, offset) = match (self.groups.as_slice(), track) {
            ([Group::Tracks { layers, .. }], true) => (layers.as_slice(), 0.),
            ([Group::Poly(root)], false)
                if root.basic.chain.0.is_empty()
                    && root.basic.behavior == TimeBehavior::None
                    && [root.basic.start, root.basic.duration].iter().all(|point| {
                        matches!(point.authored, crate::time::TimeValue::Beats(_))
                    }) =>
            {
                let Content::Poly(poly) = &root.content else {
                    return Err(invalid(
                        "Scheduled Score requires an ordinary SoundObject layer group.",
                    ));
                };
                (poly.layers.as_slice(), root.basic.start.beats)
            }
            _ => {
                return Err(invalid(
                    "Scheduled Score requires one direct PianoRoll without group transforms.",
                ));
            }
        };
        let [layer] = layers else {
            return Err(invalid(
                "Scheduled Score requires one unprocessed PianoRoll layer.",
            ));
        };
        let [object] = layer.objects.as_slice() else {
            return Err(invalid(
                "Scheduled Score requires exactly one directly placed PianoRoll.",
            ));
        };
        let Content::Piano(piano) = &object.content else {
            return Err(invalid(
                "Scheduled Score does not admit nested, scripted, or non-PianoRoll objects.",
            ));
        };
        if !self.chain.0.is_empty()
            || !layer.chain.0.is_empty()
            || !object.basic.chain.0.is_empty()
            || object.basic.behavior != TimeBehavior::None
            || [object.basic.start, object.basic.duration]
                .iter()
                .any(|point| !matches!(point.authored, crate::time::TimeValue::Beats(_)))
            || !layer.audio.is_empty()
            || layer.muted
            || !layer.automation_ids.is_empty()
        {
            return Err(invalid(
                "Scheduled Score requires an audible PianoRoll without transforms, processors, media or automation.",
            ));
        }
        // Mirror layer_notes before inspecting individual attacks. A NONE
        // PianoRoll may contain notes beyond its placement, but the full
        // source schedule cannot revive a placement outside the render window.
        if let Some(window) = track_window {
            let at = object.basic.start.beats;
            let end = super::finite(at + object.basic.duration.beats)?;
            if end <= window.start || at >= window.end {
                return Err(invalid("Track PianoRoll is outside the selected range."));
            }
        }
        if piano.note_count() == 0 || piano.note_count() > MAX_REPEAT_EVENTS {
            return Err(invalid(
                "Scheduled Score is empty or exceeds the available event capacity.",
            ));
        }
        if !piano.qualifies_scheduled_template(target, track) {
            return Err(invalid(
                "Scheduled Score requires one finite numeric event template per PianoRoll note.",
            ));
        }
        let placement = self
            .keyed_groups(identities)
            .next()
            .and_then(|root| root.children().next())
            .and_then(|layer| layer.children().next())
            .ok_or_else(|| {
                invalid("Scheduled Score has no unique PianoRoll placement identity.")
            })?;
        let keys = identities.piano_note_keys(placement.key);
        if keys.len() != piano.note_count() {
            return Err(invalid(
                "Scheduled Score has no unique identity for every PianoRoll note.",
            ));
        }
        let placement_key = PlacementKey::new(document, placement.key);
        let target_text = target.to_string();
        let mut budget = FieldBudget::new();
        let mut events = Vec::with_capacity(keys.len());
        for (&key, line) in keys.iter().zip(piano.lines()) {
            let mut parsed = budget.parse_score(&line?, InstrumentSyntax::PianoRoll)?;
            if track {
                super::retarget_track_events(&mut parsed, Some(&target_text));
            }
            let [note] = parsed.as_mut_slice() else {
                return Err(invalid(
                    "Scheduled Score requires exactly one expansion per PianoRoll note.",
                ));
            };
            if note.fields.len() + 3 > MAX_SCHEDULED_PFIELDS {
                return Err(invalid(
                    "Scheduled Score supports at most 64 numeric p-fields per event.",
                ));
            }
            // Score generation writes p3 with blue_number. Use its exact
            // round-tripped value for the scheduler and nominal release.
            let duration = blue_number(note.duration)
                .parse::<f64>()
                .ok()
                .filter(|duration| duration.is_finite() && *duration > 0.)
                .ok_or_else(|| {
                    invalid("Scheduled Score requires a positive finite rendered duration.")
                })?;
            let start = (note.start + object.basic.start.beats) + offset;
            let end = start + duration;
            if note.instrument != target_text
                || note.tied
                || !start.is_finite()
                || start < 0.0
                || !end.is_finite()
                || end <= start
                || note.fields.len() + 3 < required_fields
            {
                return Err(invalid(
                    "Scheduled Score requires finite positive intervals, numeric event fields, and the enabled target.",
                ));
            }
            let mut pfields = vec![f64::from(target), start, duration];
            for field in &note.fields {
                pfields.push(
                    field
                        .parse::<f64>()
                        .ok()
                        .filter(|value| value.is_finite())
                        .ok_or_else(|| {
                            invalid("Scheduled Score requires finite numeric event fields.")
                        })?,
                );
            }
            events.push(ScheduledScoreEvent {
                key: key.scheduled_event_id(),
                placement: placement_key.clone(),
                note: PianoNoteKey::new(document, key),
                source_order: 0,
                start_beat: start,
                end_beat: end,
                pfields,
            });
        }
        events.sort_by(|left, right| left.start_beat.total_cmp(&right.start_beat));
        for (ordinal, event) in events.iter_mut().enumerate() {
            event.source_order = ordinal as u32;
        }
        Ok(events)
    }
}
