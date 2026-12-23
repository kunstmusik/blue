//! Generate launcher events through the same object transforms as the Score.
use super::{
    Chain, Content, Generation, Group, MAX_REPEAT_EVENTS, Note, Object, Processor, Score, Session,
    SoundLayer, blue_number, retarget_track_events,
};
use crate::project::{CompileError, MAX_SCHEDULED_PFIELDS, PreparedClipEvent};
use std::collections::{BTreeSet, HashSet};

const HOST: &str = "Clip playback";

fn invalid(reason: impl Into<String>) -> CompileError {
    CompileError::new("/blueData/clips", reason)
}

/// Note processors that need a script runtime.
fn chain_runtimes(chain: &Chain, runtimes: &mut BTreeSet<&'static str>) {
    if chain.0.iter().any(|p| matches!(p, Processor::Python(_))) {
        runtimes.insert("python");
    }
}

fn event(
    note: Note,
    targets: &HashSet<u32>,
    index: usize,
    clip_length: Option<f64>,
) -> Result<PreparedClipEvent, CompileError> {
    // A fraction names one instance of the instrument, as in Csound.
    let target = note
        .instrument
        .parse::<f64>()
        .ok()
        .filter(|p1| *p1 >= 1. && *p1 < f64::from(u32::MAX))
        .filter(|p1| targets.contains(&(p1.trunc() as u32)))
        .ok_or_else(|| {
            invalid(format!(
                "p1 {} is not an enabled numbered instrument or the Track's instrument.",
                note.instrument
            ))
        })?;
    if note.tied {
        return Err(invalid("Clip playback does not run tied notes."));
    }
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
            .map_err(|_| invalid("A note duration is not a finite number."))?;
        (duration, start + duration)
    };
    if !start.is_finite() || start < 0. || !end.is_finite() || end <= start {
        return Err(invalid(
            "Every note needs a start at or after zero and a positive duration.",
        ));
    }
    if note.fields.len() + 3 > MAX_SCHEDULED_PFIELDS {
        return Err(invalid(format!(
            "A note has more than {MAX_SCHEDULED_PFIELDS} p-fields."
        )));
    }
    let mut pfields = vec![target, start, duration];
    for (field, text) in note.fields.iter().enumerate() {
        pfields.push(
            text.parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| {
                    invalid(format!(
                        "p{} is {text}. Clip playback needs finite numeric p-fields.",
                        field + 4
                    ))
                })?,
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
    pub(in crate::project) fn clip_track(&self, group: &str, track: &str) -> Option<&SoundLayer> {
        self.instrument_track_layers()
            .find(|(_, _, g, t, _)| *g == group && *t == track)
            .map(|(_, _, _, _, layer)| layer)
    }

    /// Script runtimes one bin would call, without calling any. Objects the
    /// launcher cannot play are refused here, before any host use.
    pub(in crate::project) fn clip_runtimes(
        &self,
        object: &Object,
        track: Option<&SoundLayer>,
        runtimes: &mut BTreeSet<&'static str>,
    ) -> Result<(), CompileError> {
        self.live_requirements(object, runtimes, HOST, &mut MAX_REPEAT_EVENTS.clone(), 0)?;
        for chain in track.map(|t| &t.chain).into_iter().chain([&self.chain]) {
            chain_runtimes(chain, runtimes);
        }
        Ok(())
    }

    /// The same for the root Track material that plays beside the clips.
    pub(in crate::project) fn clip_score_runtimes(
        &self,
        audio: bool,
        runtimes: &mut BTreeSet<&'static str>,
    ) -> Result<(), CompileError> {
        for (_, track) in self.launch_score_tracks(audio)? {
            chain_runtimes(&track.chain, runtimes);
            for object in &track.objects {
                self.live_requirements(object, runtimes, HOST, &mut MAX_REPEAT_EVENTS.clone(), 0)?;
            }
        }
        Ok(())
    }

    /// One bin, generated as the Score generates an object: its own processors,
    /// then the Track's instrument and processors, then the Score's.
    pub(in crate::project) fn launch_events(
        &self,
        object: &Object,
        track: Option<&SoundLayer>,
        instrument: Option<&str>,
        targets: &HashSet<u32>,
        session: &mut Session<'_>,
    ) -> Result<(f64, Vec<PreparedClipEvent>), CompileError> {
        let length = object.basic.duration.beats;
        if !length.is_finite() || length <= 0. || length > 65536. {
            return Err(invalid(
                "Every clip needs a finite positive duration within 65536 beats.",
            ));
        }
        self.clip_runtimes(object, track, &mut BTreeSet::new())?;
        for chain in track.map(|t| &t.chain).into_iter().chain([&self.chain]) {
            chain.check_dependencies(session)?;
        }
        let mut generation = Generation {
            track: track.and_then(|t| t.id.clone()),
            track_instrument: instrument.map(str::to_owned),
            ..Generation::standalone(session)
        };
        let mut notes = self.generate(object, 0., -1., None, &mut generation)?;
        retarget_track_events(&mut notes, instrument);
        for chain in track.map(|t| &t.chain).into_iter().chain([&self.chain]) {
            chain.apply(&mut notes, &mut generation, false)?;
        }
        let mut events = notes
            .into_iter()
            .enumerate()
            .map(|(index, n)| event(n, targets, index, Some(length)))
            .collect::<Result<Vec<_>, _>>()?;
        if events.is_empty() {
            return Err(invalid(
                "Every clip needs notes within its finite duration.",
            ));
        }
        events.sort_by(|a, b| a.start_beat.total_cmp(&b.start_beat));
        Ok((length, events))
    }

    /// Root Tracks that sound beside the clips, keyed like the launcher Tracks.
    /// Mute and solo follow the ordinary Score render.
    fn launch_score_tracks(&self, audio: bool) -> Result<Vec<(u32, &SoundLayer)>, CompileError> {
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
        let solo = !audio && self.instrument_track_layers().any(|t| t.4.solo);
        let tracks: Vec<_> = self
            .instrument_track_layers()
            .enumerate()
            .map(|(index, (_, _, _, _, track))| (index as u32 + 1, track))
            .filter(|(_, track)| audio || (!track.muted && (!solo || track.solo)))
            .collect();
        if tracks.iter().any(|(_, track)| !track.audio.is_empty()) {
            return Err(invalid(
                "Clip playback does not play Score audio clips. Use Score playback.",
            ));
        }
        Ok(tracks)
    }

    pub(in crate::project) fn launch_track_events(
        &self,
        audio: bool,
        instrument: impl Fn(&str) -> Option<String>,
        targets: &HashSet<u32>,
        budget: usize,
        session: &mut Session<'_>,
    ) -> Result<Vec<(u32, PreparedClipEvent)>, CompileError> {
        let mut events = Vec::new();
        for (key, track) in self.launch_score_tracks(audio)? {
            let mut generation = Generation {
                track_instrument: track.id.as_deref().and_then(&instrument),
                ..Generation::standalone(session)
            };
            for note in self.layer_notes(track, 0., -1., &mut generation)? {
                if events.len() >= budget {
                    return Err(invalid("Shared playback exceeds 8192 events."));
                }
                events.push((key, event(note, targets, events.len(), None)?));
            }
        }
        if !events.is_empty() && !self.chain.0.is_empty() {
            return Err(invalid(
                "Clip playback cannot apply Score note processors to the Score. Use Score playback.",
            ));
        }
        Ok(events)
    }
}
