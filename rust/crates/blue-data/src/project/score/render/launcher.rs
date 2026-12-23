//! Generate launcher events through the same object transforms as the Score.
use super::{
    Content, FieldBudget, Generation, Group, MAX_REPEAT_EVENTS, Note, Object, Score, Session,
    blue_number, render_lines,
};
use crate::project::{CompileError, MAX_SCHEDULED_PFIELDS, PreparedClipEvent};

fn invalid(reason: &str) -> CompileError {
    CompileError::new("/blueData/clips", reason)
}

fn supported<'a>(score: &'a Score, mut object: &'a Object) -> bool {
    // Loading already rejects cycles and limits shared-definition depth.
    loop {
        if !object.basic.chain.0.is_empty() {
            return false;
        }
        match &object.content {
            Content::Instance(id) => {
                let Some((_, inner)) = score.library.iter().find(|(key, _)| key == id) else {
                    return false;
                };
                object = inner;
            }
            Content::Generic(text) => {
                return text.lines().all(|line| {
                    let line = line
                        .split(';')
                        .next()
                        .unwrap_or("")
                        .split("//")
                        .next()
                        .unwrap_or("")
                        .trim();
                    if line.is_empty() {
                        return true;
                    }
                    let Some(body) = line.strip_prefix('i') else {
                        return false;
                    };
                    let mut fields = body.split_whitespace();
                    (3..=MAX_SCHEDULED_PFIELDS).contains(&fields.clone().count())
                        && fields.all(|f| f.parse::<f64>().is_ok_and(f64::is_finite))
                });
            }
            Content::Piano(_) => return true,
            _ => return false,
        }
    }
}

fn generation<'a, 'h>(session: &'a mut Session<'h>) -> Generation<'a, 'h> {
    Generation {
        session,
        lines: render_lines::LineResources::new(None),
        fields: FieldBudget::new(),
        mixer: None,
        count: 0,
        beat_origin: 0.,
        envelope_allowed: false,
        envelope_points: 0,
        budget: MAX_REPEAT_EVENTS,
        next: None,
        window: (0., -1.),
        voice_bytes: 0,
        qualified_track_audio: false,
        stretch_samples: 0,
        stretch_tables: vec![],
        sample_rate: 0.,
        track: None,
        track_instrument: None,
        instance: None,
        repeated: false,
        private: vec![],
        live: false,
    }
}

fn event(
    note: Note,
    target: u32,
    required: usize,
    index: usize,
    clip_length: Option<f64>,
) -> Result<PreparedClipEvent, CompileError> {
    let error = || invalid("Shared Clips need finite numeric notes for the enabled instrument.");
    let start = note.start;
    let (duration, end) = if let Some(length) = clip_length {
        let end = start + note.duration;
        if !end.is_finite() || end - length > 8. * f64::EPSILON * end.max(length) {
            return Err(invalid("Clip notes must end within the clip duration."));
        }
        if end > length {
            (length - start, length)
        } else {
            (note.duration, end)
        }
    } else {
        // Score events must match the ordinary CSD's serialized durations.
        let duration = blue_number(note.duration)
            .parse::<f64>()
            .map_err(|_| error())?;
        (duration, start + duration)
    };
    if note.instrument != target.to_string()
        || note.tied
        || !start.is_finite()
        || start < 0.
        || !end.is_finite()
        || end <= start
        || !(required..=MAX_SCHEDULED_PFIELDS).contains(&(note.fields.len() + 3))
    {
        return Err(error());
    }
    let mut pfields = vec![f64::from(target), start, duration];
    for field in note.fields {
        pfields.push(
            field
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(error)?,
        );
    }
    Ok(PreparedClipEvent {
        key: index as u64 + 1,
        source_order: index as u32,
        start_beat: start,
        end_beat: end,
        pfields,
    })
}

impl Score {
    pub(in crate::project) fn launch_events(
        &self,
        object: &Object,
        target: u32,
        required: usize,
    ) -> Result<(f64, Vec<PreparedClipEvent>), CompileError> {
        if !supported(self, object) {
            return Err(invalid(
                "Use unprocessed numeric GenericScore or PianoRoll clips.",
            ));
        }
        let length = object.basic.duration.beats;
        if !length.is_finite() || length <= 0. || length > 65536. {
            return Err(invalid(
                "Every clip needs a finite positive duration within 65536 beats.",
            ));
        }
        let mut session = Session::default();
        let notes = self.generate(object, 0., -1., None, &mut generation(&mut session))?;
        let mut events = notes
            .into_iter()
            .enumerate()
            .map(|(index, n)| event(n, target, required, index, Some(length)))
            .collect::<Result<Vec<_>, _>>()?;
        if events.is_empty() {
            return Err(invalid(
                "Every clip needs notes within its finite duration.",
            ));
        }
        events.sort_by(|a, b| a.start_beat.total_cmp(&b.start_beat));
        Ok((length, events))
    }

    pub(in crate::project) fn launch_track_events(
        &self,
        target: u32,
        required: usize,
        budget: usize,
    ) -> Result<Vec<(u32, PreparedClipEvent)>, CompileError> {
        if !self.chain.0.is_empty() {
            return Err(invalid(
                "Shared playback does not support Score processors.",
            ));
        }
        let mut session = Session::default();
        let mut generation = generation(&mut session);
        let mut events = Vec::new();
        for group in &self.groups {
            match group {
                Group::Tracks { .. } => {}
                Group::Poly(root) if matches!(&root.content,Content::Poly(poly) if poly.layers.iter().all(|l|l.objects.is_empty() && !l.solo)) =>
                    {}
                _ => {
                    return Err(invalid(
                        "Shared playback requires Score material on root Tracks.",
                    ));
                }
            }
        }
        for (index, (_, _, _, _, track)) in self.instrument_track_layers().enumerate() {
            if !track.audio.is_empty()
                || track.muted
                || track.solo
                || !track.chain.0.is_empty()
                || track.objects.iter().any(|o| !supported(self, o))
            {
                return Err(invalid(
                    "Shared playback requires unmuted, unprocessed synth Tracks.",
                ));
            }
            for note in self.layer_notes(track, 0., -1., &mut generation)? {
                if events.len() >= budget {
                    return Err(invalid("Shared playback exceeds 8192 events."));
                }
                events.push((
                    index as u32 + 1,
                    event(note, target, required, events.len(), None)?,
                ));
            }
        }
        Ok(events)
    }
}
