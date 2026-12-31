//! Generate launcher events through the same object transforms as the Score.
use super::{
    Chain, Content, Generation, Group, MAX_REPEAT_EVENTS, Note, Object, Processor, Score, Session,
    SoundLayer, blue_number, retarget_track_events,
};
use crate::project::{
    ClipMode, CompileError, MAX_SCHEDULED_PFIELDS, PreparedClipEvent, xml::Writer,
};
use std::collections::{BTreeSet, HashMap, HashSet};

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
    targets: &HashMap<u32, Option<&str>>,
    track_id: Option<&str>,
    index: usize,
    clip_length: Option<f64>,
) -> Result<PreparedClipEvent, CompileError> {
    // A fraction names one instance of the instrument, as in Csound.
    let target = note
        .instrument
        .parse::<f64>()
        .ok()
        .filter(|p1| *p1 >= 1. && *p1 <= f64::from(i32::MAX))
        // Orchestra numbers are public. A generated number is private to its Track.
        .filter(|p1| {
            targets
                .get(&(p1.trunc() as u32))
                .is_some_and(|owner| owner.is_none() || *owner == track_id)
        })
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

fn clip_length(object: &Object) -> Result<f64, CompileError> {
    let length = object.basic.duration.beats;
    if !length.is_finite() || length <= 0. || length > 65536. {
        return Err(invalid(
            "Every clip needs a finite positive duration within 65536 beats.",
        ));
    }
    Ok(length)
}

impl Object {
    pub(in crate::project) fn private_clip_voice(&self) -> Option<&super::GenericInstrument> {
        match &self.content {
            Content::Machine(machine) if machine.output == "AUDIO" => Some(&machine.template),
            _ => None,
        }
    }

    pub(in crate::project) fn machine_bin(&self) -> bool {
        self.literal_machine_clip() || self.private_clip_voice().is_some()
    }
}

impl Score {
    pub(in crate::project) fn clip_track(&self, group: &str, track: &str) -> Option<&SoundLayer> {
        self.instrument_track_layers()
            .find(|(_, _, g, t, _)| *g == group && *t == track)
            .map(|(_, _, _, _, layer)| layer)
    }

    /// Deterministic FNV-1a 64-bit fingerprint of everything that determines a
    /// clip's generated notes (object XML, recursively referenced library
    /// objects, mode, track address, Track & Score note processor chains, and
    /// Track instrument identity/kind). Used to skip unedited clips so unedited
    /// scripted clips are not falsely refused and unedited random clips are not
    /// re-rolled.
    pub(in crate::project) fn clip_content_fingerprint(
        &self,
        group: &str,
        track: &str,
        mode: ClipMode,
        object: &Object,
        track_instrument: Option<(&str, u64)>,
    ) -> u64 {
        fn fnv_update(hash: &mut u64, bytes: &[u8]) {
            for &byte in bytes {
                *hash ^= u64::from(byte);
                *hash = hash.wrapping_mul(0x0100_0000_01b3);
            }
        }
        fn collect_lib_refs<'a>(
            score: &'a Score,
            object: &'a Object,
            visited: &mut BTreeSet<&'a str>,
        ) {
            match &object.content {
                Content::Instance(id) if visited.insert(id.as_str()) => {
                    if let Some((_, target)) = score.library.iter().find(|(k, _)| k == id) {
                        collect_lib_refs(score, target, visited);
                    }
                }
                Content::Poly(poly) => {
                    for layer in &poly.layers {
                        for child in &layer.objects {
                            collect_lib_refs(score, child, visited);
                        }
                    }
                }
                _ => {}
            }
        }
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        fnv_update(&mut hash, group.as_bytes());
        fnv_update(&mut hash, b"\0");
        fnv_update(&mut hash, track.as_bytes());
        fnv_update(&mut hash, b"\0");
        fnv_update(
            &mut hash,
            match mode {
                ClipMode::Loop => b"loop",
                ClipMode::OneShot => b"oneShot",
            },
        );
        fnv_update(&mut hash, b"\0");
        if let Some((kind, mark)) = track_instrument {
            fnv_update(&mut hash, kind.as_bytes());
            fnv_update(&mut hash, &mark.to_le_bytes());
        } else {
            fnv_update(&mut hash, b"<no-track-inst>");
        }
        fnv_update(&mut hash, b"\0");
        let mut writer = Writer::default();
        object.write(&mut writer, None);
        if let Some(layer) = self.clip_track(group, track) {
            layer.chain.write(&mut writer);
        }
        self.chain.write(&mut writer);
        let mut refs = BTreeSet::new();
        collect_lib_refs(self, object, &mut refs);
        for id in refs {
            fnv_update(&mut hash, b"\0lib:");
            fnv_update(&mut hash, id.as_bytes());
            if let Some((_, target)) = self.library.iter().find(|(k, _)| k == id) {
                target.write(&mut writer, None);
            }
        }
        fnv_update(&mut hash, writer.finish().as_bytes());
        hash
    }

    /// True if a Track layer (identified by its `(group_idx, track_idx)` path)
    /// contains no Score objects or Score audio clips, so editing its note
    /// processors only affects Clips.
    pub(in crate::project) fn layer_has_no_score_items(&self, path: &[usize]) -> bool {
        let [group_idx, layer_idx] = path else {
            return false;
        };
        let Some(Group::Tracks { layers, .. }) = self.groups.get(*group_idx) else {
            return false;
        };
        layers
            .get(*layer_idx)
            .is_some_and(|layer| layer.objects.is_empty() && layer.audio.is_empty())
    }

    /// True if a library object ID is referenced by `clips` and not by any
    /// Score object outside `soundObjectLibrary`.
    pub(in crate::project) fn library_id_is_clip_only(
        &self,
        lib_id: &str,
        clips: Option<&crate::project::clips::Clips>,
    ) -> bool {
        fn uses(score: &Score, object: &Object, target: &str, seen: &mut HashSet<String>) -> bool {
            match &object.content {
                Content::Instance(id) => {
                    if id == target {
                        return true;
                    }
                    if seen.insert(id.clone())
                        && let Some((_, next)) = score.library.iter().find(|(k, _)| k == id)
                    {
                        return uses(score, next, target, seen);
                    }
                    false
                }
                Content::Poly(poly) => poly.layers.iter().any(|layer| {
                    layer
                        .objects
                        .iter()
                        .any(|child| uses(score, child, target, seen))
                }),
                _ => false,
            }
        }
        let Some(clips) = clips else {
            return false;
        };
        let in_clips = clips
            .sounds()
            .any(|object| uses(self, object, lib_id, &mut HashSet::new()));
        if !in_clips {
            return false;
        }
        let in_score = self.groups.iter().any(|group| match group {
            Group::Tracks { layers, .. } => layers.iter().any(|layer| {
                layer
                    .objects
                    .iter()
                    .any(|object| uses(self, object, lib_id, &mut HashSet::new()))
            }),
            Group::Poly(root) => uses(self, root, lib_id, &mut HashSet::new()),
            Group::Patterns(patterns) => patterns
                .rows
                .iter()
                .any(|row| uses(self, &row.object, lib_id, &mut HashSet::new())),
        });
        !in_score
    }

    /// Script runtimes one bin would call, without calling any. Objects the
    /// launcher cannot play are refused here, before any host use.
    pub(in crate::project) fn clip_runtimes(
        &self,
        object: &Object,
        track: Option<&SoundLayer>,
        runtimes: &mut BTreeSet<&'static str>,
    ) -> Result<(), CompileError> {
        // AUDIO emits a single private note. Its stored Score/script source
        // is inactive. Do not grant its number to ordinary events on this Track.
        if let Some(voice) = object.private_clip_voice() {
            if !voice.enabled()
                || voice.text.trim().is_empty()
                || !voice.always_on.is_empty()
                || !voice.global_sco.is_empty()
                || !voice.global_orc.is_empty()
                || voice.opcodes.len() != 0
                || !voice.parameters().is_empty()
                || voice.requires_string_channels()
                || voice.string_channel_count() != 0
            {
                return Err(invalid(
                    "A private Audio Machine clip needs an enabled instrument body without controls, globals, UDOs or always-on helpers.",
                ));
            }
            if !object.basic.chain.0.is_empty()
                || track.is_some_and(|t| !t.chain.0.is_empty())
                || !self.chain.0.is_empty()
            {
                return Err(invalid(
                    "Private Audio Machine clips cannot use note processors.",
                ));
            }
            return Ok(());
        }
        // Only direct bins and root Track placements may use this path.
        // Blue Live and nested objects retain their own guards.
        if object.literal_machine_clip() {
            let host_free = Session {
                live_seed: Some(0),
                ..Default::default()
            };
            for chain in std::iter::once(&object.basic.chain)
                .chain(track.map(|t| &t.chain))
                .chain([&self.chain])
            {
                chain.check_dependencies(&host_free)?;
            }
            return Ok(());
        }
        self.live_requirements(object, runtimes, HOST, &mut MAX_REPEAT_EVENTS.clone(), 0)?;
        for chain in track.map(|t| &t.chain).into_iter().chain([&self.chain]) {
            chain_runtimes(chain, runtimes);
        }
        Ok(())
    }

    fn sounding_tracks(&self, audio: bool) -> impl Iterator<Item = (u32, &SoundLayer)> {
        let solo = !audio && self.instrument_track_layers().any(|t| t.4.solo);
        self.instrument_track_layers()
            .enumerate()
            .map(|(index, (_, _, _, _, track))| (index as u32 + 1, track))
            .filter(move |(_, track)| audio || (!track.muted && (!solo || track.solo)))
    }

    /// Detect participation before validating the Score shape. An unsupported
    /// sibling must not hide the Machine that requires a shared Score check.
    pub(in crate::project) fn has_track_machine(&self, audio: bool) -> bool {
        self.sounding_tracks(audio).any(|(_, track)| {
            track
                .objects
                .iter()
                .any(|o| matches!(&o.content, Content::Machine(_)))
        })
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
                if object.literal_machine_clip() {
                    // These notes use the public Score path, never a private bin voice.
                    self.clip_runtimes(object, Some(track), runtimes)?;
                } else {
                    self.live_requirements(
                        object,
                        runtimes,
                        HOST,
                        &mut MAX_REPEAT_EVENTS.clone(),
                        0,
                    )?;
                }
            }
        }
        Ok(())
    }

    /// Reserve one target for this bin alone. Reuse the timeline's Audio
    /// occurrence and the launcher's finite-note validation. Do not apply
    /// Track retargeting, even with a local instrument on the same Track.
    pub(in crate::project) fn launch_private_voice(
        &self,
        object: &Object,
        number: u32,
        session: &mut Session<'_>,
    ) -> Result<(f64, Vec<PreparedClipEvent>), CompileError> {
        let length = clip_length(object)?;
        let mut generation = Generation {
            next: Some(number),
            ..Generation::standalone(session)
        };
        let mut notes = self.generate(object, 0., -1., None, &mut generation)?;
        let note = notes
            .pop()
            .filter(|n| n.private_instrument_target && notes.is_empty())
            .ok_or_else(|| invalid("An Audio Machine must produce one private note."))?;
        let event = event(
            note,
            &HashMap::from([(number, None)]),
            None,
            0,
            Some(length),
        )?;
        Ok((length, vec![event]))
    }

    /// One bin, generated as the Score generates an object: its own processors,
    /// then the Track's instrument and processors, then the Score's.
    pub(in crate::project) fn launch_events(
        &self,
        object: &Object,
        track: Option<&SoundLayer>,
        instrument: Option<&str>,
        targets: &HashMap<u32, Option<&str>>,
        session: &mut Session<'_>,
    ) -> Result<(f64, Vec<PreparedClipEvent>), CompileError> {
        self.generate_launch_events(object, track, instrument, targets, session, false)
    }

    /// Generate events for a single clip refresh against a running graph,
    /// allowing an empty cycle so cleared clips repeat in silence.
    pub(in crate::project) fn launch_events_allow_empty(
        &self,
        object: &Object,
        track: Option<&SoundLayer>,
        instrument: Option<&str>,
        targets: &HashMap<u32, Option<&str>>,
        session: &mut Session<'_>,
    ) -> Result<(f64, Vec<PreparedClipEvent>), CompileError> {
        self.generate_launch_events(object, track, instrument, targets, session, true)
    }

    fn generate_launch_events(
        &self,
        object: &Object,
        track: Option<&SoundLayer>,
        instrument: Option<&str>,
        targets: &HashMap<u32, Option<&str>>,
        session: &mut Session<'_>,
        allow_empty: bool,
    ) -> Result<(f64, Vec<PreparedClipEvent>), CompileError> {
        let length = clip_length(object)?;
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
            .map(|(index, n)| {
                event(
                    n,
                    targets,
                    track.and_then(|t| t.id.as_deref()),
                    index,
                    Some(length),
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        if !allow_empty && events.is_empty() {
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
        let tracks: Vec<_> = self.sounding_tracks(audio).collect();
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
        targets: &HashMap<u32, Option<&str>>,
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
                events.push((
                    key,
                    event(note, targets, track.id.as_deref(), events.len(), None)?,
                ));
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
