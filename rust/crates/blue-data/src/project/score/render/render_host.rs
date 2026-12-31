//! On-load follows the score, then Blue Live (MIT blue-data/runtime-policy.ts).
use super::*;
use crate::project::{audio_clip::TrackFades, host::Session};
use crate::time::{TimeInput, TimePosition, TimeValue};

pub(in crate::project::score) fn language(field: &str) -> &'static str {
    match field {
        "javaScriptCode" => "javascript",
        "pythonCode" => "python",
        _ => "clojure",
    }
}

impl Score {
    pub(in crate::project) fn on_load<'a>(
        &'a self,
        live: impl Iterator<Item = &'a Object>,
        session: &mut Session<'_>,
        // A Score render needs its note processors. Blue Live runs no chain
        // of the arrangement, so theirs cannot block On Load there.
        chains: bool,
    ) -> Result<(), CompileError> {
        let mut budget = MAX_REPEAT_EVENTS;
        if chains {
            self.chain.check_dependencies(session)?;
        }
        for group in &self.groups {
            match group {
                Group::Patterns(_) => {}
                Group::Poly(o) => self.load_object(o, session, &mut budget, Ok(()), chains)?,
                Group::Tracks { layers, .. } => {
                    self.load_layers(layers, session, &mut budget, Ok(()), chains)?
                }
            }
        }
        for object in live {
            self.load_object(object, session, &mut budget, Ok(()), chains)?;
        }
        Ok(())
    }

    fn load_layers(
        &self,
        layers: &[SoundLayer],
        session: &mut Session<'_>,
        budget: &mut usize,
        parent: Result<(), CompileError>,
        chains: bool,
    ) -> Result<(), CompileError> {
        for layer in layers {
            let dependencies = parent
                .clone()
                .and_then(|_| layer.chain.check_dependencies(session));
            for child in &layer.objects {
                self.load_object(child, session, budget, dependencies.clone(), chains)?;
            }
        }
        Ok(())
    }
    fn load_object(
        &self,
        object: &Object,
        session: &mut Session<'_>,
        budget: &mut usize,
        parent: Result<(), CompileError>,
        chains: bool,
    ) -> Result<(), CompileError> {
        *budget = budget
            .checked_sub(1)
            .ok_or_else(|| CompileError::new(PATH, "Too many on-load placements."))?;
        // Only report inherited errors at an actual on-load dispatch. Other
        // placements may be muted or outside the requested render window.
        let dependencies = parent.and_then(|_| object.basic.chain.check_dependencies(session));
        match &object.content {
            Content::Instance(id) if id != "null" => {
                if let Some((_, target)) = self.library.iter().find(|(key, _)| key == id) {
                    self.load_object(target, session, budget, dependencies, chains)?;
                }
            }
            Content::Poly(poly) => {
                self.load_layers(&poly.layers, session, budget, dependencies, chains)?;
            }
            Content::Script {
                field,
                code,
                on_load: true,
                ..
            } => {
                if chains {
                    dependencies?;
                }
                session.script(
                    PATH,
                    language(field),
                    "onLoad",
                    code,
                    object.basic.duration.beats,
                    None,
                )?;
            }
            _ => {}
        }
        Ok(())
    }
    pub(super) fn seek(&self, at: f64, offset: f64) -> Result<f64, CompileError> {
        let seconds = |beat| {
            self.time_context()
                .resolve(
                    TimeInput::Position(TimePosition(TimeValue::Beats(beat))),
                    None,
                )
                .map(|p| p.seconds)
                .map_err(|e| CompileError::new(PATH, e))
        };
        finite(seconds(at + offset)? - seconds(at)?)
    }
}

pub(super) struct TrackEnvelope {
    pub(super) fades: TrackFades,
    pub(super) ends_at_source: bool,
}

impl Generation<'_, '_> {
    pub(super) fn voice(
        &mut self,
        name: &str,
        path: &str,
        channels: u32,
        post: &str,
        looping: bool,
    ) -> Result<String, CompileError> {
        self.track_voice(name, path, channels, post, looping, None)
    }

    pub(super) fn track_voice(
        &mut self,
        name: &str,
        path: &str,
        channels: u32,
        post: &str,
        looping: bool,
        envelope: Option<TrackEnvelope>,
    ) -> Result<String, CompileError> {
        let required = post
            .split("aChannel")
            .skip(1)
            .map(|suffix| {
                suffix
                    .split(|c: char| !c.is_ascii_digit())
                    .next()
                    .unwrap_or("")
            })
            .filter(|s| !s.is_empty())
            .map(|s| s.parse::<u32>().unwrap_or(u32::MAX))
            .max()
            .unwrap_or(1)
            .max(1);
        if required > channels {
            return Err(CompileError::new(PATH, "Audio channel unavailable."));
        }
        let vars = (1..=required)
            .map(|n| format!("aChannel{n}"))
            .collect::<Vec<_>>()
            .join(", ");
        let wrap = if looping { ", 1" } else { "" };
        let mut body = format!("{vars}\tdiskin2\t\"{path}\", 1, p4{wrap}\n");
        if let Some(TrackEnvelope {
            fades,
            ends_at_source,
        }) = envelope
        {
            body.push_str("aClipTime line p5, p3, p5 + p3\n");
            if ends_at_source {
                // Use the elapsed source clock and authored pass length even
                // if Csound rounds or extends the scheduled p3.
                body.push_str("aClipGate cmp aClipTime, \"<\", p6\n");
                for channel in 1..=required {
                    body.push_str(&format!("aChannel{channel} *= aClipGate\n"));
                }
            }
            append_track_fades(&mut body, required, fades, "p6");
        }
        body.push_str(post);
        body.push('\n');
        self.reserve(&GenericInstrument::audio(name, body))
    }
}

pub(super) fn append_track_fades(
    body: &mut String,
    channels: u32,
    fades: TrackFades,
    duration: &str,
) {
    let remaining = format!("({duration} - aClipTime)");
    for (name, seconds, distance, shape) in [
        ("In", fades.fade_in, "aClipTime", fades.in_type),
        ("Out", fades.fade_out, remaining.as_str(), fades.out_type),
    ] {
        if seconds > 0. {
            let progress = format!("aFade{name}");
            let gain = fade_gain(&progress, shape);
            body.push_str(&format!(
                "{progress} limit {distance} / {}, 0, 1\n{progress} = {gain}\n",
                number(seconds)
            ));
            for channel in 1..=channels {
                body.push_str(&format!("aChannel{channel} *= {progress}\n"));
            }
        }
    }
}

// Match the envelope shapes in blue-data's MIT score/audio/blue-fade-udo.ts.
fn fade_gain(progress: &str, shape: &str) -> String {
    match shape {
        "Constant Power" => format!("sin({progress} * 1.5707963267948966)"),
        "S-Curve" => format!("(1 - cos({progress} * 3.141592653589793)) * 0.5"),
        "Fast" => format!("exp(({progress} - 1) * 6.907755278982137)"),
        "Slow" => format!(
            "exp((1 - {progress}) * ({progress} + 80 * (1 - {progress})) * -0.11512925464970229)"
        ),
        _ => progress.to_owned(),
    }
}

pub(super) fn process_notes(
    session: &mut Session<'_>,
    code: &str,
    notes: &mut Vec<Note>,
    budget: &mut FieldBudget,
) -> Result<(), CompileError> {
    use crate::project::{HostNote, HostReply, HostRequest};
    let error = |message: String| CompileError::new(PATH, format!("PythonProcessor: {message}"));
    let host = session
        .callback
        .as_mut()
        .filter(|_| session.python_processor)
        .ok_or_else(|| error("requires a Python host.".into()))?;
    if notes.len() > MAX_REPEAT_EVENTS {
        return Err(error("Too many input notes.".into()));
    }
    // The host sees only text. A Machine voice has an instrument ID of its
    // own, so its notes are marked again by the ID they come back with. An ID
    // shared with ordinary notes stays ordinary.
    let mut marks = std::collections::HashMap::<String, (Option<PlacedEnvelope>, bool)>::new();
    for note in notes.iter() {
        let mark = marks
            .entry(instrument_id(&note.instrument).to_owned())
            .or_insert((None, true));
        if let Some(envelope @ PlacedEnvelope::Group(_)) = &note.envelope {
            mark.0 = Some(envelope.clone());
        }
        mark.1 &= note.private_instrument_target;
    }
    let input = notes
        .drain(..)
        .map(|note| {
            let mut pfields = vec![
                note.instrument,
                note.p2.unwrap_or_else(|| java_double(note.start)),
                note.p3,
            ];
            pfields.extend(note.fields);
            HostNote {
                pfields,
                subjective_duration: note.duration,
                tied: note.tied,
            }
        })
        .collect();
    let HostReply::Notes { notes: output } = host(HostRequest::PythonProcessor {
        code: code.into(),
        notes: input,
    })
    .map_err(error)?
    else {
        return Err(error("Expected a note list.".into()));
    };
    if output.len() > MAX_REPEAT_EVENTS {
        return Err(error("Too many returned notes.".into()));
    }
    // Consume each record independently. Score text parsing would implicitly carry
    // trailing fields from another note after reordering or deleting events.
    for (index, note) in output.into_iter().enumerate() {
        let invalid = || error(format!("Invalid returned note {}.", index + 1));
        budget.charge(
            note.pfields.len(),
            note.pfields.iter().map(String::len).sum(),
        )?;
        let mut fields = note.pfields.into_iter();
        let instrument = fields
            .next()
            .filter(|p| valid_instrument(p))
            .ok_or_else(invalid)?;
        let p2 = fields.next().ok_or_else(invalid)?;
        let start = numeric(&p2).ok_or_else(invalid)?;
        let p3 = fields.next().ok_or_else(invalid)?;
        let duration = note.subjective_duration;
        if numeric(&p3).is_none()
            || !fields.as_slice().iter().all(|p| events::valid_field(p))
            || duration < 0.
            || !(start + duration).is_finite()
        {
            return Err(invalid());
        }
        let (envelope, private_instrument_target) = marks
            .get(instrument_id(&instrument))
            .cloned()
            .unwrap_or_default();
        notes.push(Note {
            envelope,
            private_instrument_target,
            instrument,
            p2: Some(p2),
            p3,
            start,
            duration,
            tied: note.tied,
            fields: fields.collect(),
        });
    }
    Ok(())
}
