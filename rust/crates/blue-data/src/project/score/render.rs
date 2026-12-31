//! Beat-based score subset of @blue/data utilities/score.ts,
//! sound-objects/{note,generic-score,sound-layer,poly-object}.ts (MIT).
use super::super::xml::number;
use super::super::{CompileError, blue_number, java_double};
use super::java_random::JavaRandom;
use super::processors::{Chain, Op, Processor, Tuning};
use super::{
    Content, MAX_SCORE_EVENT_BYTES, Object, PolyObject, RenderedNotes, Score, SoundObjectFields,
    TimeBehavior,
};

const PATH: &str = "/blueData/score/soundObject/soundLayer/soundObject/score";
// Use the TypeScript runtime score event capacity for the compiler's
// repeat work budget, including candidates discarded at window boundaries.
pub(super) const MAX_REPEAT_EVENTS: usize = 8192;

#[derive(Clone)]
struct AudioEnvelope {
    voice: usize,
    /// Exact repeat offset in beats, before placement and clipping.
    cycle: Option<u64>,
    origin: f64,
    length: f64,
    onset: f64,
    finish: f64,
}

#[derive(Clone)]
enum PlacedEnvelope {
    Audio(AudioEnvelope),
    /// A private Audio Machine note still determines registration order
    /// when it has no controls and therefore no envelope to place.
    PlainAudio,
    /// A Both Machine's note for its own instrument, which the render window
    /// cuts. Its curves, if any, come from the envelope the voice's notes
    /// share, and their own onsets are unaffected by it.
    Group(Option<AudioEnvelope>),
    Zak {
        onset: Option<f64>,
    },
}

impl PlacedEnvelope {
    fn onset(&self) -> Option<f64> {
        match self {
            Self::Audio(envelope) => Some(envelope.onset),
            Self::Group(_) | Self::PlainAudio => None,
            Self::Zak { onset } => *onset,
        }
    }
}

#[derive(Clone)]
struct Note {
    envelope: Option<PlacedEnvelope>,
    private_instrument_target: bool,
    instrument: String,
    // Java Note retains timing p-fields independently of cached timing.
    // setStartTime replaces p2, but setSubjectiveDuration leaves p3 alone.
    p2: Option<String>,
    p3: String,
    start: f64,
    duration: f64,
    tied: bool,
    fields: Vec<String>,
}

impl Note {
    fn score_text(&self) -> String {
        let sign = if self.tied { "-" } else { "" };
        let mut line = format!(
            "i{}\t{}\t{sign}{}",
            self.instrument,
            java_double(self.start),
            blue_number(self.duration)
        );
        for field in &self.fields {
            line.push('\t');
            line.push_str(field);
        }
        line
    }

    fn set_start(&mut self, start: f64) {
        if let Some(PlacedEnvelope::Zak { onset }) = &mut self.envelope
            && self.start != start
        {
            *onset = None;
        }
        self.place_start(start);
    }

    fn shift_for_placement(&mut self, offset: f64) -> Result<(), CompileError> {
        // Both notes share a clock. Shift it by the known offset, never by
        // subtracting two rounded note onsets (Note.shiftForPlacement).
        if let Some(PlacedEnvelope::Group(Some(group))) = &mut self.envelope {
            group.origin = finite(group.origin + offset)?;
        }
        self.place_start(finite(self.start + offset)?);
        Ok(())
    }

    fn place_start(&mut self, start: f64) {
        if let Some(PlacedEnvelope::Audio(envelope)) = &mut self.envelope {
            // Match Note.setStartTime's operation order. Rounding here
            // affects which side of a step the next interpolation sees.
            envelope.origin = envelope.origin + start - self.start;
        }
        self.start = start;
        self.p2 = None;
    }
}

pub(in crate::project) struct ImportedScoreObject {
    pub name: String,
    pub start: f64,
    pub duration: f64,
    pub text: String,
}

pub(in crate::project) fn imported_score_objects(
    source: &str,
    per_instrument: bool,
    mut remaining_xml: usize,
) -> Result<Vec<ImportedScoreObject>, CompileError> {
    use super::super::csound_import::{XML_SCORE_OBJECT_BYTES, escaped_bytes};
    use std::{collections::BTreeMap, fmt::Write as _};

    let exceeded = || {
        CompileError::new(
            PATH,
            "Expanded Csound score exceeds the project XML budget.",
        )
    };
    let mut charge = |bytes| {
        remaining_xml = remaining_xml.checked_sub(bytes).ok_or_else(exceeded)?;
        Ok::<_, CompileError>(())
    };

    let notes = FieldBudget::new().parse(source)?;
    let mut groups: BTreeMap<Option<u32>, Vec<Note>> = BTreeMap::new();
    for note in notes {
        if note.start < 0. {
            return Err(CompileError::new(
                PATH,
                "Imported note starts must be nonnegative.",
            ));
        }
        let key = if per_instrument {
            Some(
                instrument_id(&note.instrument)
                    .parse::<u32>()
                    .map_err(|_| {
                        CompileError::new(PATH, "Imported instrument number is too large.")
                    })?,
            )
        } else {
            None
        };
        groups.entry(key).or_default().push(note);
    }
    groups
        .into_iter()
        .map(|(key, notes)| {
            charge(XML_SCORE_OBJECT_BYTES)?;
            let start = if key.is_some() {
                notes
                    .iter()
                    .map(|note| note.start)
                    .fold(f64::INFINITY, f64::min)
            } else {
                0.
            };
            let mut duration: f64 = 0.;
            let mut text = String::new();
            for note in notes {
                let offset = note.start - start;
                duration = duration.max(finite(offset + note.duration)?);
                let offset = blue_number(offset);
                charge(
                    4 + escaped_bytes(&note.instrument)
                        + escaped_bytes(&offset)
                        + escaped_bytes(&note.p3),
                )?;
                write!(text, "i{} {offset} {}", note.instrument, note.p3).unwrap();
                for field in note.fields {
                    charge(1 + escaped_bytes(&field))?;
                    write!(text, " {field}").unwrap();
                }
                text.push('\n');
            }
            Ok(ImportedScoreObject {
                name: key.map_or_else(|| "Imported Score".into(), |id| format!("Instrument {id}")),
                start,
                duration,
                text,
            })
        })
        .collect()
}

pub(super) fn audition_fields(text: &str) -> Result<(String, Vec<String>), CompileError> {
    let mut notes = FieldBudget::new().parse_score(text, InstrumentSyntax::PianoAudition)?;
    if notes.len() != 1 || notes[0].start < 0. {
        return Err(CompileError::new(
            "/blueData/score/pianoNote",
            "Piano Roll audition needs one note with a nonnegative start.",
        ));
    }
    let note = notes.pop().expect("one parsed note");
    Ok((note.instrument, note.fields))
}

fn retarget_track_events(notes: &mut [Note], runtime_id: Option<&str>) {
    let Some(runtime_id) = runtime_id else { return };
    for note in notes
        .iter_mut()
        .filter(|note| !note.private_instrument_target)
    {
        let p1 = &note.instrument;
        let digits = p1.strip_prefix('-').unwrap_or(p1);
        let integer_len = digits.bytes().take_while(u8::is_ascii_digit).count();
        let tail = &digits[integer_len..];
        let fractional = tail
            .strip_prefix('.')
            .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()));
        if integer_len > 0 && (tail.is_empty() || fractional) {
            let sign = if p1.starts_with('-') { "-" } else { "" };
            note.instrument = format!("{sign}{runtime_id}{tail}");
        } else if p1.starts_with('"') || events::symbolic_instrument(p1) {
            note.instrument = runtime_id.to_owned();
        }
    }
}

fn numeric(text: &str) -> Option<f64> {
    text.parse::<f64>().ok().filter(|n| n.is_finite())
}

fn valid_instrument(instrument: &str) -> bool {
    let instrument = instrument.strip_prefix('-').unwrap_or(instrument);
    instrument.starts_with(|c: char| c.is_ascii_digit())
        && !instrument.contains(['e', 'E'])
        && numeric(instrument).is_some_and(|n| n >= 1.0)
}

mod events;
mod scheduled;
use events::{FieldBudget, InstrumentSyntax};

fn instrument_id(instrument: &str) -> &str {
    instrument
        .trim_start_matches('-')
        .split('.')
        .next()
        .unwrap()
        .trim_start_matches('0')
}

fn finite(value: f64) -> Result<f64, CompileError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(CompileError::new(PATH, "Note timing overflow."))
    }
}

fn normalize(notes: &mut [Note]) -> Result<(), CompileError> {
    notes.sort_by(|a, b| a.start.total_cmp(&b.start));
    let origin = notes.first().map_or(0., |n| n.start);
    for note in notes {
        note.set_start(finite(note.start - origin)?);
    }
    Ok(())
}

fn midi_pitch(value: f64) -> Result<f64, CompileError> {
    let text = number(value);
    if text.contains('e') {
        return Err(CompileError::new(
            PATH,
            "Expected octave.pitch-class notation.",
        ));
    }
    let fraction = text
        .split_once('.')
        .and_then(|(_, f)| numeric(&format!("0.{f}")))
        .unwrap_or_default();
    finite(value.trunc() * 12. + fraction * 100.)
}
fn pitch_class(value: f64) -> String {
    number((value / 12.).trunc() + (value % 12.) / 100.)
}

impl Chain {
    // Check processor dependencies before asking a host to generate any notes
    // for this chain. Muted layers and inactive presets are never evaluated.
    fn check_dependencies(&self, session: &Session<'_>) -> Result<(), CompileError> {
        for processor in &self.0 {
            match processor {
                Processor::Field {
                    op:
                        Op::Random {
                            seed_used: false, ..
                        },
                    ..
                } if session.live_seed.is_none() => {
                    return Err(CompileError::new(
                        PATH,
                        "Random note processor generation requires an enabled seed.",
                    ));
                }
                Processor::Python(_) if !session.python_processor => {
                    return Err(CompileError::new(
                        PATH,
                        "PythonProcessor requires a Python host.",
                    ));
                }
                Processor::Tune(_, Tuning::External { .. }) => {
                    return Err(CompileError::new(
                        PATH,
                        "TuningProcessor requires an external scale resolver.",
                    ));
                }
                Processor::Switch(a, b) if *a < 4 || *b < 4 => {
                    return Err(CompileError::new(
                        PATH,
                        "SwitchProcessor cannot switch instrument or timing fields here.",
                    ));
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn apply(
        &self,
        notes: &mut Vec<Note>,
        generation: &mut Generation<'_, '_>,
        track_retarget_pending: bool,
    ) -> Result<(), CompileError> {
        let session = &mut *generation.session;
        for p in &self.0 {
            let (field, op) = match p {
                Processor::Field { field, op } => (*field, op),
                Processor::Python(code) => {
                    if track_retarget_pending
                        && generation.track_instrument.is_some()
                        && notes
                            .iter()
                            .any(|note| matches!(note.envelope, Some(PlacedEnvelope::Zak { .. })))
                    {
                        return Err(CompileError::new(
                            PATH,
                            "PythonProcessor cannot preserve private Zak targets before Track instrument retargeting.",
                        ));
                    }
                    render_host::process_notes(session, code, notes, &mut generation.fields)?;
                    continue;
                }
                Processor::Tune(_, Tuning::External { .. }) => {
                    return self.check_dependencies(session);
                }
                Processor::Switch(a, b) => {
                    if *a < 4 || *b < 4 {
                        return self.check_dependencies(session);
                    }
                    for n in &mut *notes {
                        // Both Java and TS reserve the last field in this processor.
                        if *a.max(b) >= n.fields.len() + 3 {
                            return Err(CompileError::new(
                                PATH,
                                "Missing SwitchProcessor p-field.",
                            ));
                        }
                        n.fields.swap(a - 4, b - 4);
                    }
                    continue;
                }
                Processor::Tune(field, Tuning::Embedded(scale)) => {
                    for n in &mut *notes {
                        let pitch = n.fields.get_mut(field - 4).ok_or_else(|| {
                            CompileError::new(PATH, "Missing TuningProcessor p-field.")
                        })?;
                        *pitch = number(Tuning::frequency(scale, pitch).ok_or_else(|| {
                            CompileError::new(PATH, "Invalid TuningProcessor pitch.")
                        })?);
                    }
                    continue;
                }
                Processor::TimeWarp(mapping) => {
                    let tempo = mapping.tempo();
                    for note in &mut *notes {
                        let start = finite(tempo.seconds(note.start))?;
                        let end = finite(tempo.seconds(finite(note.start + note.duration)?))?;
                        let duration = finite(end - start)?;
                        if duration < 0. {
                            return Err(CompileError::new(
                                PATH,
                                "Invalid TimeWarpProcessor duration.",
                            ));
                        }
                        note.set_start(start);
                        // Like setSubjectiveDuration in Blue, this keeps the
                        // original p3 string and the tie flag.
                        note.duration = duration;
                    }
                    continue;
                }
                Processor::SubList(start, end) => {
                    notes.truncate(*end);
                    // A signed historical start selects from the first note
                    // when nonpositive. Clamp before subtracting, even at MIN.
                    let skip = (*start).max(1) as usize - 1;
                    notes.drain(..skip.min(notes.len()));
                    normalize(notes)?;
                    continue;
                }
                Processor::Rotate(1) => continue,
                Processor::Retrograde | Processor::Rotate(_) => {
                    if notes.is_empty() {
                        continue;
                    }
                    notes.sort_by(|a, b| a.start.total_cmp(&b.start));
                    let last = notes.last().unwrap();
                    let end = finite(last.start + last.duration)?;
                    if let Processor::Rotate(index) = p {
                        if notes.len() < 2 {
                            continue;
                        }
                        let split = if *index > 0 {
                            index - 1
                        } else {
                            notes.len() as i64 + index
                        };
                        if split < 0 || split > notes.len() as i64 {
                            return Err(CompileError::new(PATH, "Rotate index out of bounds."));
                        }
                        for n in &mut notes[..split as usize] {
                            n.set_start(finite(n.start + end)?);
                        }
                        notes.rotate_left(split as usize);
                        normalize(notes)?;
                    } else {
                        for n in &mut *notes {
                            n.set_start(finite(end - (n.start + n.duration))?);
                        }
                    }
                    continue;
                }
            };
            let mut random = match op {
                Op::Random {
                    seed,
                    seed_used: true,
                    ..
                } => Some(JavaRandom::seeded(*seed)),
                Op::Random {
                    seed_used: false, ..
                } => match session.next_live_seed() {
                    Some(seed) => Some(JavaRandom::seeded(seed)),
                    None => return self.check_dependencies(session),
                },
                _ => None,
            };
            for n in &mut *notes {
                let old = || {
                    match field {
                        1 => numeric(&n.instrument),
                        2 => Some(n.start),
                        3 => numeric(&n.p3),
                        i => n.fields.get(i - 4).and_then(|s| numeric(s)),
                    }
                    .ok_or_else(|| {
                        CompileError::new(PATH, format!("Missing or nonnumeric p-field {}.", field))
                    })
                };
                let text = match op {
                    Op::PitchAdd(v) => pitch_class(finite(midi_pitch(old()?)? + *v as f64)?),
                    Op::PitchInvert(v) => {
                        let axis = midi_pitch(*v)?;
                        pitch_class(finite(axis + (axis - midi_pitch(old()?)?))?)
                    }
                    Op::Add(v) => number(finite(old()? + v)?),
                    Op::Multiply(v) => number(finite(old()? * v)?),
                    Op::Invert(v) => number(finite(v - (old()? - v))?),
                    Op::Random {
                        min, max, multiply, ..
                    } => {
                        let old = old()?;
                        let draw = random
                            .as_mut()
                            .expect("validated processor seed")
                            .next_double();
                        let sample = draw * (max - min) + min;
                        number(finite(if *multiply {
                            old * sample
                        } else {
                            old + sample
                        })?)
                    }
                    Op::Line { mapping, multiply } => {
                        let old = old()?;
                        let value = mapping.value_at(n.start).ok_or_else(|| {
                            CompileError::new(
                                PATH,
                                format!(
                                    "Note beat out of range for line processor p-field {field}."
                                ),
                            )
                        })?;
                        number(finite(if *multiply { old * value } else { old + value })?)
                    }
                    Op::Equals(v) => {
                        generation.fields.charge(1, v.len())?;
                        // Preserve the authored XML, but emit only the validated
                        // numeric token, never a surrounding score delimiter.
                        v.trim().to_owned()
                    }
                };
                let value = numeric(&text)
                    .ok_or_else(|| CompileError::new(PATH, "Invalid processor value."))?;
                match field {
                    1 => {
                        // A note sent to another instrument leaves its Machine
                        // voice at once, whichever parent sends it.
                        if matches!(
                            n.envelope,
                            Some(PlacedEnvelope::Group(_) | PlacedEnvelope::PlainAudio)
                        ) && instrument_id(&text) != instrument_id(&n.instrument)
                        {
                            n.envelope = None;
                        }
                        n.instrument = text;
                    }
                    2 => {
                        n.set_start(value);
                        n.p2 = Some(text);
                    }
                    3 => {
                        n.duration = value.abs();
                        // Equals sets the cached duration only. A later processor
                        // still sees the prior p3, including its tie sign.
                        if !matches!(op, Op::Equals(_)) {
                            n.p3 = text;
                        }
                    }
                    i => {
                        *n.fields.get_mut(i - 4).ok_or_else(|| {
                            CompileError::new(PATH, format!("Missing p-field {i}."))
                        })? = text
                    }
                }
            }
        }
        Ok(())
    }
}

use super::{Group, SoundLayer};
use crate::project::instrument::{Arrangement, GenericInstrument, VoiceSite, envelope::Envelope};
use std::borrow::Cow;

// Allocate private voices only as audible placements are visited. All state
// belongs to one compilation, including repeated occurrences of a template.
mod launcher;
mod live;
mod render_host;
pub(super) use render_host::language as script_language;
mod render_lines;
mod stretch;
use crate::project::{AudioClipSpeedMode, csd::track_clip_output, host::Session, mixer::Mixer};
use render_lines::NestedResources;
use std::sync::atomic::Ordering;
pub use stretch::PreparedTrackStretch;
struct Generation<'a, 'h> {
    session: &'a mut Session<'h>,
    lines: render_lines::LineResources,
    fields: FieldBudget,
    mixer: Option<&'a Mixer>,
    count: u32,
    beat_origin: f64,
    envelope_allowed: bool,
    voices: VoiceBudget,
    budget: usize,
    next: Option<u32>,
    window: (f64, f64),
    qualified_track_audio: bool,
    stretch_samples: u64,
    stretch_tables: Vec<u32>,
    sample_rate: f64,
    track: Option<String>,
    track_instrument: Option<String>,
    /// The outermost Instance being expanded, which places its Machines.
    instance: Option<usize>,
    repetition: Repetition,
    private: Vec<PrivateVoice>,
    /// Measurement has no project-wide initialization sweep. Initialize
    /// marked scripts only when their selected placement is generated.
    measuring: bool,
    /// Blue Live preparation, which also takes quoted names and strings.
    live: bool,
}

/// Only one repeat may own a controlled Both Machine's local clock.
#[derive(Clone, Copy, PartialEq)]
enum Repetition {
    None,
    Parent,
    Machine,
    Unsupported,
}

struct VoiceBudget {
    envelope_points: usize,
    voice_bytes: usize,
}

impl VoiceBudget {
    // Serialize one template at a time to account for all variable-size
    // widget, preset and local opcode text before making a private copy.
    fn copy_voice(
        &mut self,
        template: &GenericInstrument,
    ) -> Result<GenericInstrument, CompileError> {
        let mut writer = crate::project::xml::Writer::default();
        template.write(&mut writer);
        self.voice_bytes = self
            .voice_bytes
            .checked_sub(writer.finish().len())
            .ok_or_else(|| {
                CompileError::new(PATH, "Private instrument templates exceed 64 MiB.")
            })?;
        Ok(template.clone())
    }
    // Beats the curves of `template` are placed over. Its points count against
    // one budget for the compilation.
    fn charge_envelope(&mut self, template: &GenericInstrument) -> Result<(), CompileError> {
        for p in template.parameters() {
            self.envelope_points = self
                .envelope_points
                .checked_sub(p.automation.points.len() + 2)
                .ok_or_else(|| {
                    CompileError::new(PATH, "Machine automation exceeds the point limit.")
                })?;
        }
        Ok(())
    }
}

struct PrivateVoice {
    /// Both and Pattern voices require a surviving note in the render window.
    drop_if_silent: bool,
    /// Whether a curve may be placed over its notes.
    placeable: bool,
    id: String,
    template: GenericInstrument,
    track: Option<String>,
    /// Set for the voice of an authored Machine.
    site: Option<VoiceSite>,
}
impl<'a, 'h> Generation<'a, 'h> {
    fn standalone(session: &'a mut Session<'h>) -> Self {
        Self {
            session,
            lines: render_lines::LineResources::new(None),
            fields: FieldBudget::new(),
            mixer: None,
            count: 0,
            beat_origin: 0.,
            envelope_allowed: false,
            voices: VoiceBudget {
                envelope_points: 1_000_000,
                voice_bytes: 64 * 1024 * 1024,
            },
            budget: MAX_REPEAT_EVENTS,
            next: None,
            window: (0., -1.),
            qualified_track_audio: false,
            stretch_samples: stretch::MAX_STRETCH_SAMPLES,
            stretch_tables: vec![],
            sample_rate: 0.,
            track: None,
            track_instrument: None,
            instance: None,
            repetition: Repetition::None,
            private: vec![],
            measuring: false,
            live: false,
        }
    }

    fn parse_score(&mut self, text: &str) -> Result<Vec<Note>, CompileError> {
        let syntax = if self.track_instrument.is_some() {
            InstrumentSyntax::Track
        } else {
            InstrumentSyntax::Numeric
        };
        self.parse_events(text, syntax)
    }

    fn parse_events(
        &mut self,
        text: &str,
        syntax: InstrumentSyntax,
    ) -> Result<Vec<Note>, CompileError> {
        let syntax = if self.live {
            InstrumentSyntax::PianoAudition
        } else {
            syntax
        };
        self.fields.parse_score(text, syntax)
    }

    fn clips_placement(&self, onset: f64, duration: f64) -> Result<bool, CompileError> {
        let (left, right) = self.window;
        Ok(left > onset || (right > left && right < finite(onset + duration)?))
    }

    fn reserve(&mut self, template: &GenericInstrument) -> Result<String, CompileError> {
        let copy = self.voices.copy_voice(template)?;
        self.reserve_voice(copy)
    }

    fn reserve_audio(&mut self, template: &GenericInstrument) -> Result<String, CompileError> {
        if template.parameters().is_empty() {
            return self.reserve(template);
        }
        if !self.envelope_allowed {
            return Err(untransformed_audio());
        }
        self.voices.charge_envelope(template)?;
        self.reserve(template)
    }

    /// Record that the voice reserved last belongs to this Machine object.
    fn own(&mut self, object: &Object) {
        let machine = std::ptr::from_ref(object).addr();
        if let Some(voice) = self.private.last_mut() {
            voice.drop_if_silent =
                matches!(&object.content, Content::Machine(m) if m.output == "BOTH");
            voice.site = Some(VoiceSite {
                machine,
                placement: self.instance.unwrap_or(machine),
                envelope: None,
            });
        }
    }

    fn reserve_voice(&mut self, template: GenericInstrument) -> Result<String, CompileError> {
        let path = "/blueData/score/soundObject/instrument";
        let id = self.next.ok_or_else(|| {
            CompileError::new(path, "Machine private voices require a timeline render.")
        })?;
        self.next = id.checked_add(1);
        if template.text.is_empty() || !template.always_on.is_empty() {
            return Err(CompileError::new(
                path,
                "Machine private voices require a nonempty body without always-on helpers.",
            ));
        }
        self.private.push(PrivateVoice {
            drop_if_silent: false,
            placeable: true,
            id: id.to_string(),
            template,
            track: self.track.clone(),
            site: None,
        });
        Ok(id.to_string())
    }
}

/// Resolve groups only after clipping, in score order. The first surviving
/// cycle uses the original reservation. Later ones follow *all* source IDs.
#[derive(Default)]
struct Occurrences {
    seen: std::collections::HashSet<usize>,
    voices: std::collections::HashMap<(usize, u64), usize>,
}

impl Occurrences {
    fn bind(
        &mut self,
        note: &mut Note,
        generation: &mut Generation<'_, '_>,
    ) -> Result<(), CompileError> {
        let Some(PlacedEnvelope::Group(Some(envelope))) = &mut note.envelope else {
            return Ok(());
        };
        let Some(cycle) = envelope.cycle else {
            return Ok(());
        };
        let source = envelope.voice;
        let index = match self.voices.entry((source, cycle)) {
            std::collections::hash_map::Entry::Occupied(slot) => *slot.get(),
            std::collections::hash_map::Entry::Vacant(slot) => {
                let voice = if self.seen.insert(source) {
                    source
                } else {
                    let original = &generation.private[source];
                    generation.voices.charge_envelope(&original.template)?;
                    let template = generation.voices.copy_voice(&original.template)?;
                    let (site, track) = (original.site, original.track.clone());
                    let index = generation.private.len();
                    generation.reserve_voice(template)?;
                    let copy = &mut generation.private[index];
                    copy.site = site;
                    copy.track = track;
                    copy.drop_if_silent = true;
                    index
                };
                *slot.insert(voice)
            }
        };
        if index != source {
            note.instrument = note.instrument.replacen(
                &generation.private[source].id,
                &generation.private[index].id,
                1,
            );
            envelope.voice = index;
        }
        Ok(())
    }
}

fn embedded_csd_unsupported() -> CompileError {
    CompileError::new(
        "/blueData/score/soundObject/csdText",
        "CSDSoundObject generation is unsupported. The embedded CSD is stored as text.",
    )
}

fn untransformed_audio() -> CompileError {
    CompileError::new(
        PATH,
        "Machine automation requires an untransformed audio placement.",
    )
}

fn external_runtime_required(object: &Object) -> CompileError {
    CompileError::new(
        "/blueData/score/soundObject",
        format!("{} requires an external score runtime.", object.kind()),
    )
}

fn media_window(duration: f64, start: f64, end: f64) -> Option<(f64, f64)> {
    let from = start.max(0.);
    let until = if end > 0. {
        end.min(duration)
    } else {
        duration
    };
    (until > from).then_some((from, until))
}

impl crate::project::ProjectDocument {
    /// Generate only the identified placement's note text. Uses its own timing
    /// and processors, without enclosing layer gates or project render settings.
    /// Available for the native score object editors without an external runtime.
    pub fn test_score_object(&self, target: &str) -> Result<String, CompileError> {
        let (score, object) = self.score_object_for_test(target)?;
        match &object.content {
            Content::Script { .. } => return Err(external_runtime_required(object)),
            Content::External { .. } => {
                return Err(CompileError::new(
                    PATH,
                    "External commands are unavailable in Score Object Test.",
                ));
            }
            _ => {}
        }
        if !matches!(
            object.content,
            Content::Generic(_)
                | Content::Pattern(_)
                | Content::Piano(_)
                | Content::Poly(_)
                | Content::JMask(_)
                | Content::Tracker(_)
                | Content::Machine(_)
        ) {
            return Err(CompileError::new(
                PATH,
                format!("Test is unavailable for {}.", object.kind()),
            ));
        }
        score_object_test_notes(score, object, &mut Session::default())
    }

    /// Generate note text for an explicitly selected Python or Clojure placement.
    /// The host owns the interpreter. Run only this object's marked On Load
    /// invocation before its score and local processors.
    pub fn test_score_object_with_host<'a>(
        &self,
        target: &str,
        host: &'a mut crate::project::CompileHost<'a>,
    ) -> Result<String, CompileError> {
        self.test_script_score_object(target, &["python", "clojure"], host)
    }

    /// Generate notes in the caller's isolated JavaScript host for one placement.
    /// Run only the selected object's marked On Load and score phases.
    pub fn test_javascript_score_object_with_host<'a>(
        &self,
        target: &str,
        host: &'a mut crate::project::CompileHost<'a>,
    ) -> Result<String, CompileError> {
        self.test_script_score_object(target, &["javascript"], host)
    }

    /// Generate notes via the caller's external command host for one placement.
    pub fn test_external_score_object_with_host<'a>(
        &self,
        target: &str,
        host: &'a mut crate::project::CompileHost<'a>,
    ) -> Result<String, CompileError> {
        self.test_script_score_object(target, &["external"], host)
    }

    fn test_script_score_object<'a>(
        &self,
        target: &str,
        languages: &[&str],
        host: &'a mut crate::project::CompileHost<'a>,
    ) -> Result<String, CompileError> {
        let (score, object) = self.score_object_for_test(target)?;
        let (language, initializer) = match &object.content {
            Content::Script {
                field,
                code,
                on_load,
                ..
            } => (
                render_host::language(field),
                on_load.then_some(code.as_str()),
            ),
            Content::External { .. } => ("external", None),
            Content::Machine(machine) => (
                machine
                    .test_language()
                    .ok_or_else(|| external_runtime_required(object))?,
                None,
            ),
            _ => {
                return Err(CompileError::new(
                    PATH,
                    format!("Script Test is unavailable for {}.", object.kind()),
                ));
            }
        };
        if !languages.contains(&language) {
            return Err(external_runtime_required(object));
        }
        let mut session = Session {
            callback: Some(host),
            python_processor: !matches!(language, "javascript" | "external"),
            ..Session::default()
        };
        if let Some(code) = initializer {
            object.basic.chain.check_dependencies(&session)?;
            session.script(
                PATH,
                language,
                "onLoad",
                code,
                object.basic.duration.beats,
                None,
            )?;
        }
        score_object_test_notes(score, object, &mut session)
    }

    fn score_object_for_test(&self, target: &str) -> Result<(&Score, &Object), CompileError> {
        use crate::project::editing::{identity::Kind, target_key};

        let score = &self.compilable()?.score;
        let object = target.strip_prefix("placement:").unwrap_or(target);
        let object = target_key(&self.document, object)
            .and_then(|key| self.identities.score_path(key, Kind::Placement))
            .and_then(|path| score.placed_object(&path))
            .ok_or_else(|| CompileError::new(PATH, "Selected score object not found."))?;
        Ok((score, object))
    }
}

fn score_object_test_notes(
    score: &Score,
    object: &Object,
    session: &mut Session<'_>,
) -> Result<String, CompileError> {
    // Test owns empty local instrument and table namespaces, as in Electron's
    // CompileData for Test. Any private Machine instruments stay in the preview.
    let mut generation = Generation {
        next: Some(1),
        lines: render_lines::LineResources::new(Some(crate::project::TableNumbers::empty())),
        envelope_allowed: matches!(&object.content, Content::Machine(machine) if machine.output != "SCORE"),
        ..Generation::standalone(session)
    };
    let mut notes = score.generate(object, 0., -1., None, &mut generation)?;
    let mut occurrences = Occurrences::default();
    for note in &mut notes {
        occurrences.bind(note, &mut generation)?;
    }
    Ok(notes
        .iter()
        .map(Note::score_text)
        .collect::<Vec<_>>()
        .join("\n"))
}

impl Score {
    /// Measure the raw phrase or fully generated PolyObject in the supplied session.
    /// This bypasses the project's render range and enclosing processors.
    pub(super) fn objective_note_duration(
        &self,
        object: &Object,
        session: &mut Session<'_>,
    ) -> Result<Option<f64>, CompileError> {
        let (notes, origin) = match &object.content {
            Content::Generic(text) => (
                FieldBudget::new().parse_score(
                    &events::objective_score(text),
                    InstrumentSyntax::ObjectiveDuration,
                )?,
                0.,
            ),
            Content::Poly(_) => {
                let mut generation = Generation {
                    measuring: session.callback.is_some(),
                    next: Some(1),
                    lines: render_lines::LineResources::new(Some(
                        crate::project::TableNumbers::empty(),
                    )),
                    ..Generation::standalone(session)
                };
                // The Objective Duration command measures all unmuted rows in
                // the selected PolyObject, including rows that are not soloed.
                let notes = self.generate(object, -1., -1., Some(false), &mut generation)?;
                (notes, object.basic.start.beats)
            }
            _ => unreachable!("only GenericScore and PolyObject are measured"),
        };
        if notes.is_empty() {
            return Ok(None);
        }
        let mut end = f64::NEG_INFINITY;
        for note in notes {
            end = end.max(finite(note.start + note.duration)?);
        }
        finite(end - origin).map(Some)
    }

    pub(in crate::project) fn render_notes(
        &self,
        start: f64,
        end: f64,
    ) -> Result<RenderedNotes, CompileError> {
        self.render_timeline(start, end, None, None, &mut Session::default(), (0, 0.))
    }
    pub(in crate::project) fn render_timeline(
        &self,
        start: f64,
        end: f64,
        mixer: Option<&Mixer>,
        resources: Option<(&mut Cow<'_, Arrangement>, crate::project::TableNumbers)>,
        session: &mut Session<'_>,
        (count, sample_rate): (u32, f64),
    ) -> Result<RenderedNotes, CompileError> {
        finite(start)?;
        finite(end)?;
        self.chain.check_dependencies(session)?;
        let audio = self.track_flags_use_mixer(mixer.is_some_and(|mixer| mixer.enabled));
        let solo = self.groups.iter().any(|g| match g {
            Group::Patterns(p) => p.rows.iter().any(|r| r.solo),
            Group::Poly(o) => matches!(&o.content,Content::Poly(p) if p.has_solo()),
            Group::Tracks { layers, .. } => !audio && layers.iter().any(|l| l.solo),
        });
        let mut notes = vec![];
        let (arrangement, tables) = resources.unzip();
        let next = arrangement.as_ref().and_then(|arr| {
            arr.iter()
                .filter(|a| a.enabled)
                .filter_map(|a| a.id.parse::<u32>().ok())
                .max()
                .unwrap_or(0)
                .checked_add(1)
        });
        let track_instruments = arrangement
            .iter()
            .flat_map(|arr| arr.iter())
            .filter(|a| !a.private)
            .filter_map(|a| Some((a.track.as_deref()?, a.id.as_str())))
            .collect::<std::collections::HashMap<_, _>>();
        let mut generation = Generation {
            envelope_allowed: self.chain.0.is_empty(),
            mixer,
            count,
            next,
            window: (start, end),
            sample_rate,
            lines: render_lines::LineResources::new(tables),
            ..Generation::standalone(session)
        };
        // Count candidates across rows and groups before making any step
        // copies. Clipping can leave only a handful of audible notes.
        let mut pattern_budget = MAX_REPEAT_EVENTS;
        for group in &self.groups {
            match group {
                Group::Patterns(p) => {
                    p.chain.check_dependencies(generation.session)?;
                    let mut local = vec![];
                    let first = (start / p.length as f64).floor() as usize;
                    for row in &p.rows {
                        if row.muted || (solo && !row.solo) {
                            continue;
                        }
                        if !row.steps.contains('1') {
                            continue;
                        }
                        if let Some(lines) = self.line_source(&row.object)? {
                            let length = row.object.basic.duration.beats;
                            for (i, step) in row.steps.bytes().enumerate() {
                                let at = i as f64 * p.length as f64;
                                if step != b'1'
                                    || at + length <= start
                                    || (end > start && at >= end)
                                {
                                    continue;
                                }
                                let mut placed =
                                    generation.render_lines(lines, at, length, start, end)?;
                                rebase(&mut placed, start)?;
                                append(&mut local, placed)?;
                            }
                            continue;
                        }
                        let events = if let Content::Machine(machine) = &row.object.content
                            && (machine.output == "BOTH"
                                || machine.output == "AUDIO"
                                    && !machine.template.parameters().is_empty())
                            && generation.envelope_allowed
                            && p.chain.0.is_empty()
                            && row.object.basic.chain.0.is_empty()
                            && match row.object.basic.behavior {
                                TimeBehavior::None | TimeBehavior::Scale => true,
                                TimeBehavior::NotSupported => machine.output == "AUDIO",
                                TimeBehavior::Repeat | TimeBehavior::RepeatClassic => false,
                            } {
                            // A Both script may generate only public notes. Decide from
                            // parsed self references without asking the host a second time.
                            let events = self.pattern_machine(&row.object, &mut generation)?;
                            if events.iter().any(|note| {
                                matches!(note.envelope, Some(PlacedEnvelope::Group(Some(_))))
                            }) {
                                let triggers = row.steps.bytes().filter(|&b| b == b'1').count();
                                pattern_budget = triggers
                                    .checked_mul(events.len())
                                    .and_then(|count| pattern_budget.checked_sub(count))
                                    .ok_or_else(|| {
                                        CompileError::new(
                                            PATH,
                                            "Pattern Machines exceed 8192 candidate events.",
                                        )
                                    })?;
                                let placed = Self::pattern_occurrences(
                                    &events,
                                    &row.steps,
                                    p.length as f64,
                                    &mut generation,
                                )?;
                                append(&mut local, placed)?;
                                continue;
                            }
                            events
                        } else {
                            // Keep ordinary Pattern transformations. The existing guard
                            // rejects unsupported curves only for actual private voices.
                            let mut source = row.object.clone();
                            source.basic.start.beats = 0.;
                            generation.repetition = Repetition::Unsupported;
                            let events = self.generate(&source, -1., -1., None, &mut generation)?;
                            generation.repetition = Repetition::None;
                            events
                        };
                        for (i, step) in row.steps.bytes().enumerate().skip(first) {
                            if step != b'1' {
                                continue;
                            }
                            let mut placed = generation.fields.copy(&events)?;
                            for n in &mut placed {
                                n.set_start(finite(n.start + i as f64 * p.length as f64)?);
                            }
                            append(&mut local, placed)?;
                        }
                    }
                    p.chain.apply(&mut local, &mut generation, false)?;
                    append(&mut notes, local)?;
                }
                Group::Poly(o) => {
                    let mut local = self.generate(o, start, end, Some(solo), &mut generation)?;
                    rebase(&mut local, start)?;
                    append(&mut notes, local)?;
                }
                Group::Tracks { layers, .. } => {
                    for track in layers {
                        if audio || (!track.muted && (!solo || track.solo)) {
                            generation.track_instrument = track
                                .id
                                .as_deref()
                                .and_then(|id| track_instruments.get(id))
                                .map(|id| (*id).to_owned());
                            append(
                                &mut notes,
                                self.layer_notes(track, start, end, &mut generation)?,
                            )?;
                        }
                    }
                    generation.track_instrument = None;
                }
            }
        }
        self.chain.apply(&mut notes, &mut generation, false)?;
        let mut output = RenderedNotes {
            generated_tables: std::mem::take(&mut generation.lines.tables),
            qualified_track_audio: generation.qualified_track_audio,
            stretched_audio: !generation.stretch_tables.is_empty(),
            stretch_tables: std::mem::take(&mut generation.stretch_tables),
            ..Default::default()
        };
        let mut groups = std::collections::BTreeMap::<usize, Envelope>::new();
        let mut sounding = std::collections::HashMap::new();
        let mut occurrences = Occurrences::default();
        for mut note in notes {
            // Electron cuts a Both Machine's notes to the render range.
            if matches!(note.envelope, Some(PlacedEnvelope::Group(_))) {
                if note.start + note.duration <= 0. || end > start && note.start >= end - start {
                    continue;
                }
                if note.start < 0. {
                    note.duration = finite(note.duration + note.start)?;
                    note.start = 0.;
                }
                if end > start {
                    note.duration = note.duration.min(finite(end - start - note.start)?);
                }
            }
            occurrences.bind(&mut note, &mut generation)?;
            if matches!(
                note.envelope,
                Some(
                    PlacedEnvelope::Group(_)
                        | PlacedEnvelope::Audio(_)
                        | PlacedEnvelope::PlainAudio
                )
            ) {
                sounding
                    .entry(instrument_id(&note.instrument).to_owned())
                    .or_insert(output.lines.len());
            }
            let finish = finite(note.start + note.duration)?;
            match &note.envelope {
                Some(PlacedEnvelope::Audio(envelope)) => {
                    let voice = &mut generation.private[envelope.voice];
                    let placed = Envelope {
                        origin: envelope.origin + start,
                        length: envelope.length,
                        start: envelope.onset,
                        end: envelope.finish,
                    };
                    voice.template.place_envelope(placed)?;
                    if let Some(site) = &mut voice.site {
                        site.envelope = Some(placed);
                    }
                }
                Some(PlacedEnvelope::Group(Some(envelope))) => {
                    let onset = (note.start + start).max(start);
                    let until = finite(finish + start)?;
                    groups
                        .entry(envelope.voice)
                        .and_modify(|group| {
                            group.start = group.start.min(onset);
                            group.end = group.end.max(until);
                        })
                        .or_insert(Envelope {
                            origin: envelope.origin + start,
                            length: envelope.length,
                            start: onset,
                            end: until,
                        });
                }
                _ => {}
            }
            output.duration = output.duration.max(finish);
            output.lines.push(note.score_text());
        }
        for (voice, envelope) in groups {
            // A voice whose notes all miss the window is dropped below.
            if envelope.end > envelope.start
                && !generation.private[voice].template.parameters().is_empty()
            {
                let voice = &mut generation.private[voice];
                voice.template.place_envelope(envelope)?;
                if let Some(site) = &mut voice.site {
                    site.envelope = voice.placeable.then_some(envelope);
                }
            }
        }
        // Electron creates no instrument for notes that all miss the window.
        generation
            .private
            .retain(|voice| !voice.drop_if_silent || sounding.contains_key(&voice.id));
        if let Some(arrangement) = arrangement {
            // Blue registers ordinary helpers as they are encountered and
            // appends Machine builders during finalization, retaining the
            // numbers reserved at the original placement.
            generation.private.sort_by_key(|voice| {
                let builder = voice.template.has_widgets();
                // On a repeated render, registration follows first surviving
                // note order, even when a sibling has a lower reservation.
                let order = if builder && !occurrences.voices.is_empty() {
                    sounding.get(&voice.id).copied().unwrap_or(usize::MAX)
                } else {
                    0
                };
                (builder, order)
            });
            for voice in generation.private {
                arrangement.to_mut().append_private(
                    voice.id,
                    voice.template,
                    voice.track,
                    voice.site,
                );
            }
        }
        Ok(output)
    }

    /// Whether a Both Machine is here or inside. With `uncut`, only where
    /// time behavior None lets its notes outlast this placement.
    fn holds_both(&self, object: &Object, uncut: bool, depth: usize) -> bool {
        if uncut && object.basic.behavior != TimeBehavior::None || depth > 64 {
            return false;
        }
        match &object.content {
            Content::Machine(machine) => machine.output == "BOTH",
            Content::Instance(id) => self
                .library
                .iter()
                .any(|(key, source)| key == id && self.holds_both(source, uncut, depth + 1)),
            Content::Poly(poly) => poly
                .layers
                .iter()
                .flat_map(|layer| &layer.objects)
                .any(|child| self.holds_both(child, uncut, depth + 1)),
            _ => false,
        }
    }

    /// Whether to generate all of a normalized source, as Electron does for one
    /// with a Both Machine, so that its origin is the same at any render start.
    /// Audio is cut to the render range as it is generated, so a source that
    /// holds some keeps its clipped window.
    fn whole_source(&self, object: &Object) -> bool {
        self.holds_both(object, false, 0) && !self.holds_audio(object, 0)
    }

    fn holds_audio(&self, object: &Object, depth: usize) -> bool {
        match &object.content {
            _ if depth > 64 => true,
            Content::Audio { file, .. } => !file.is_empty(),
            Content::Frozen { .. } => true,
            Content::Machine(machine) => {
                machine.output == "AUDIO" && object.basic.duration.beats > 0.
            }
            Content::Instance(id) => self
                .library
                .iter()
                .any(|(key, source)| key == id && self.holds_audio(source, depth + 1)),
            Content::Poly(poly) => {
                let solo = poly.has_solo();
                poly.layers
                    .iter()
                    .filter(|layer| !layer.muted && (!solo || layer.solo))
                    .flat_map(|layer| &layer.objects)
                    .any(|child| self.holds_audio(child, depth + 1))
            }
            _ => false,
        }
    }

    fn layer_notes(
        &self,
        layer: &SoundLayer,
        start: f64,
        end: f64,
        generation: &mut Generation<'_, '_>,
    ) -> Result<Vec<Note>, CompileError> {
        layer.chain.check_dependencies(generation.session)?;
        let outer_track = layer
            .id
            .as_ref()
            .map(|id| generation.track.replace(id.clone()));
        let envelope_allowed = generation.envelope_allowed;
        let repetition = generation.repetition;
        if repetition == Repetition::Parent && !layer.chain.0.is_empty() {
            generation.repetition = Repetition::Unsupported;
        }
        generation.envelope_allowed &= layer.chain.0.is_empty();
        let mut local = vec![];
        let mut children: Vec<_> = layer.objects.iter().collect();
        if layer.id.is_none() {
            children.sort_by(|a, b| a.basic.start.beats.total_cmp(&b.basic.start.beats));
        }
        for child in children {
            let pos = child.basic.start.beats;
            let duration = child.basic.duration.beats;
            let absolute_placement = (generation.envelope_allowed
                && matches!(&child.content, Content::Machine(m) if m.output == "AUDIO" && !m.template.parameters().is_empty()))
                || (generation.lines.absolute_zak && matches!(child.content, Content::Zak { .. }));
            let (at, left, right) = if absolute_placement {
                let (left, right) = generation.window;
                (finite(generation.beat_origin + pos)?, left, right)
            } else {
                (pos, start, end)
            };
            let natural_end = finite(at + duration)?;
            let placement_end = match &child.content {
                Content::Poly(poly) => poly.audition.render_end.unwrap_or(natural_end),
                _ => natural_end,
            };
            if placement_end <= left && !self.holds_both(child, true, 0)
                || (right > left && at >= right)
            {
                continue;
            }
            if let Some(lines) = self.line_source(child)? {
                let mut events = generation.render_lines(lines, pos, duration, start, end)?;
                retarget_track_events(&mut events, generation.track_instrument.as_deref());
                append(&mut local, events)?;
                continue;
            }
            let child_start = finite(start - pos)?.max(0.);
            let child_end = if end > start && (layer.id.is_some() || end - pos < duration) {
                finite(end - pos)?
            } else {
                -1.
            };
            let mut events = self.generate(child, child_start, child_end, None, generation)?;
            retarget_track_events(&mut events, generation.track_instrument.as_deref());
            let clipped_media = matches!(
                &child.content,
                Content::Audio { .. } | Content::Frozen { .. }
            );
            let machine_audio =
                matches!(&child.content, Content::Machine(m) if m.output == "AUDIO");
            if pos < start && (clipped_media || machine_audio) {
                for note in &mut events {
                    if matches!(note.envelope, None | Some(PlacedEnvelope::PlainAudio)) {
                        // The clipped onset is exactly the window start.
                        // Reconstructing it as pos + (start - pos) can round
                        // below the window and get discarded during rebase.
                        note.set_start(start);
                    }
                }
            }
            append(&mut local, events)?;
        }
        // Track.finalizeGeneratedNotes schedules audio after score objects.
        for (_, clip) in &layer.audio {
            let (at, duration) = clip.bounds(self.time_context()).map_err(|message| {
                CompileError::new(
                    "/blueData/score/trackLayerGroup/tracks/track/audioClip",
                    message,
                )
            })?;
            if duration <= 0. || finite(at + duration)? <= start || (end > start && at >= end) {
                continue;
            }
            if generation.session.callback.is_none() {
                return Err(CompileError::new(
                    "/blueData/score/trackLayerGroup/tracks/track/audioClip/audioFile",
                    format!(
                        "Audio asset unavailable for track {}: {}",
                        layer.id.as_deref().unwrap_or_default(),
                        clip.file()
                    ),
                ));
            }
            generation.budget = generation
                .budget
                .checked_sub(1)
                .ok_or_else(|| CompileError::new(PATH, "Too many audio placements."))?;
            let location = "/blueData/score/trackLayerGroup/tracks/track/audioClip";
            let Some(bounded) = clip.bounded_source() else {
                return Err(CompileError::new(
                    location,
                    "Track audio does not support these processing or synchronization settings.",
                ));
            };
            let source = &bounded.source;
            let fades = bounded.fades;
            let ends_at_source = bounded.source_end.is_some();
            let needs_clock = ends_at_source || fades.fade_in > 0. || fades.fade_out > 0.;
            if needs_clock && (!self.chain.0.is_empty() || !layer.chain.0.is_empty()) {
                return Err(CompileError::new(
                    location,
                    "AudioClip excerpts and fades require an unprocessed Score and Track clock.",
                ));
            }
            if !matches!(generation.count, 1 | 2) {
                return Err(CompileError::new(
                    location,
                    "Track audio requires mono or stereo output.",
                ));
            }
            let media = generation.session.audio(location, clip.file())?;
            let channels = media.channels;
            if !matches!(channels, 1 | 2) {
                return Err(CompileError::new(
                    location,
                    "Expected mono or stereo audio.",
                ));
            }
            if source.channels != 0 && source.channels != i64::from(channels) {
                return Err(CompileError::new(location, "Track channel count changed."));
            }
            if bounded
                .source_end
                .is_some_and(|source_end| source_end > media.seconds + 1e-9)
            {
                return Err(CompileError::new(
                    location,
                    "Recording no longer contains the clip’s source passage.",
                ));
            }
            if generation
                .session
                .track_channels
                .insert(clip.file().to_owned(), channels)
                .is_some_and(|previous| previous != channels)
            {
                return Err(CompileError::new(
                    location,
                    "Track channel count changed during generation.",
                ));
            }
            let post = track_clip_output(
                generation.mixer,
                layer.id.as_deref().unwrap_or_default(),
                channels,
                generation.count,
            );
            let from = at.max(start);
            let until = if end > start {
                end.min(at + duration)
            } else {
                at + duration
            };
            let mode = clip.speed_mode();
            let (instrument, fields) = if mode != AudioClipSpeedMode::Original {
                let fields = stretch::score_fields(
                    self.time_context(),
                    at..at + duration,
                    from,
                    bounded.fades,
                )?;
                (
                    generation.stretched_voice(bounded, mode, &media, &post)?,
                    fields,
                )
            } else {
                let entered = self.seek(at, from - at)?;
                let offset = if source.looping {
                    // Adjust against verified media, not the saved audioDuration.
                    // Reduce both terms before adding so a large authored seek
                    // does not lose the render-window contribution.
                    (source.offset.rem_euclid(media.seconds) + entered.rem_euclid(media.seconds))
                        .rem_euclid(media.seconds)
                } else {
                    finite(source.offset + entered)?
                };
                let mut fields = vec![number(offset)];
                let envelope = if needs_clock {
                    let full_pass = if let Some(source_end) = bounded.source_end {
                        source_end - source.offset
                    } else {
                        self.seek(at, duration)?
                    };
                    if ends_at_source && entered >= full_pass {
                        continue;
                    }
                    if fades.fade_in + fades.fade_out > full_pass + 1e-9 {
                        return Err(CompileError::new(
                            location,
                            "The fades must fit within the audio clip.",
                        ));
                    }
                    fields.extend([number(entered), number(full_pass)]);
                    generation.qualified_track_audio = true;
                    Some(render_host::TrackEnvelope {
                        fades,
                        ends_at_source,
                    })
                } else {
                    None
                };
                let instrument = generation.track_voice(
                    source.name,
                    &media.path,
                    channels,
                    &post,
                    source.looping,
                    envelope,
                )?;
                (instrument, fields)
            };
            local.push(Note {
                envelope: None,
                private_instrument_target: mode != AudioClipSpeedMode::Original,
                instrument,
                start: from,
                duration: until - from,
                p2: None,
                p3: java_double(until - from),
                tied: false,
                fields,
            });
        }
        if layer.id.is_some() {
            rebase(&mut local, start)?;
        }
        layer
            .chain
            .apply(&mut local, generation, layer.id.is_none())?;
        if let Some(previous) = outer_track {
            generation.track = previous;
        }
        generation.repetition = repetition;
        generation.envelope_allowed = envelope_allowed;
        Ok(local)
    }

    fn generate(
        &self,
        object: &Object,
        start: f64,
        end: f64,
        global_solo: Option<bool>,
        generation: &mut Generation<'_, '_>,
    ) -> Result<Vec<Note>, CompileError> {
        // Machine curves are in absolute beats. Do not publish a partial
        // envelope if a later transform can move or duplicate its owner.
        let previous = generation.envelope_allowed;
        let outer = generation.repetition;
        let repeats = matches!(
            object.basic.behavior,
            TimeBehavior::Repeat | TimeBehavior::RepeatClassic
        );
        let clean = start >= 0. && object.basic.chain.0.is_empty();
        generation.repetition = match (outer, &object.content) {
            (Repetition::None, _) if !repeats => Repetition::None,
            (Repetition::None, Content::Poly(_)) if previous && clean => Repetition::Parent,
            (Repetition::None, Content::Machine(_)) if previous && clean => Repetition::Machine,
            (Repetition::Parent, Content::Machine(_))
                if clean && object.basic.behavior == TimeBehavior::None =>
            {
                Repetition::Machine
            }
            _ => Repetition::Unsupported,
        };
        let zak_window = generation.lines.absolute_zak;
        generation.lines.absolute_zak &= start >= 0.;
        generation.envelope_allowed &= start >= 0.
            && match &object.content {
                Content::Instance(_) => false,
                Content::Poly(_) => {
                    object.basic.behavior == TimeBehavior::None && object.basic.chain.0.is_empty()
                }
                _ => true,
            };
        let result =
            self.generate_object(object, &object.basic, start, end, global_solo, generation);
        generation.envelope_allowed = previous;
        generation.repetition = outer;
        generation.lines.absolute_zak = zak_window;
        result
    }

    fn media_note(
        &self,
        timing: &super::SoundObjectFields,
        from: f64,
        until: f64,
        media: crate::project::host::AudioSource,
        post: &str,
        generation: &mut Generation<'_, '_>,
    ) -> Result<Note, CompileError> {
        Ok(Note {
            envelope: None,
            private_instrument_target: true,
            instrument: generation.voice(&timing.name, &media.path, media.channels, post, false)?,
            start: finite(timing.start.beats + from)?,
            duration: until - from,
            p2: None,
            p3: java_double(until - from),
            tied: false,
            fields: vec![number(
                self.seek(generation.beat_origin + timing.start.beats, from)?,
            )],
        })
    }

    // Compile a direct controlled template once. Keep the authored object
    // for ownership, overriding only its timing during source generation.
    fn pattern_machine(
        &self,
        object: &Object,
        generation: &mut Generation<'_, '_>,
    ) -> Result<Vec<Note>, CompileError> {
        let mut timing = object.basic.clone();
        timing.start.beats = 0.;
        let (start, end) = std::mem::replace(&mut generation.window, (0., -1.));
        // A bare self voice still reserves an instrument for each step.
        generation.repetition = Repetition::Machine;
        let result = self.generate_object(object, &timing, 0., -1., None, generation);
        generation.repetition = Repetition::None;
        generation.window = (start, end);
        let mut source = result?;
        // Like Both notes, clip Audio at finalization, after step placement.
        // Occurrences::bind allocates only surviving voices, in score order.
        for note in &mut source {
            if let Some(PlacedEnvelope::Audio(envelope)) = note.envelope.as_ref() {
                generation.private[envelope.voice].drop_if_silent = true;
                note.envelope = Some(PlacedEnvelope::Group(Some(envelope.clone())));
            }
        }
        Ok(source)
    }

    fn pattern_occurrences(
        source: &[Note],
        steps: &str,
        spacing: f64,
        generation: &mut Generation<'_, '_>,
    ) -> Result<Vec<Note>, CompileError> {
        let (start, end) = generation.window;
        let first = (start / spacing).floor() as usize;
        let mut notes = Vec::new();
        for (i, step) in steps.bytes().enumerate() {
            if step != b'1' {
                continue;
            }
            let at = finite(i as f64 * spacing)?;
            // A negative local p2 can sound before the step itself. Clip
            // private events individually, never discard a whole later step.
            let mut placed = generation.fields.copy(source)?;
            for note in &mut placed {
                if matches!(note.envelope, Some(PlacedEnvelope::Group(Some(_)))) {
                    note.shift_for_placement(at)?;
                    if start > 0. {
                        note.shift_for_placement(-start)?;
                    }
                    if let Some(PlacedEnvelope::Group(Some(envelope))) = &mut note.envelope {
                        envelope.cycle = Some(at.to_bits());
                    }
                } else {
                    note.set_start(finite(note.start + at)?);
                }
            }
            placed.retain(|note| {
                if matches!(note.envelope, Some(PlacedEnvelope::Group(Some(_)))) {
                    note.start + note.duration > 0. && (end <= start || note.start < end - start)
                } else {
                    i >= first
                }
            });
            append(&mut notes, placed)?;
        }
        Ok(notes)
    }

    fn generate_object(
        &self,
        object: &Object,
        timing: &SoundObjectFields,
        start: f64,
        end: f64,
        global_solo: Option<bool>,
        generation: &mut Generation<'_, '_>,
    ) -> Result<Vec<Note>, CompileError> {
        if generation
            .session
            .cancelled
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire))
        {
            return Err(CompileError::new(PATH, "Preparation was cancelled."));
        }
        generation.budget = generation
            .budget
            .checked_sub(1)
            .ok_or_else(|| CompileError::new(PATH, "Too many object placements."))?;
        // The Electron constructors create empty placeholders. Without
        // authored input these objects need neither a file nor a runtime.
        match &object.content {
            Content::Audio { file, .. } if file.is_empty() => return Ok(vec![]),
            Content::External { text, command, .. }
                if text.trim().is_empty() && command.trim().is_empty() =>
            {
                return Ok(vec![]);
            }
            _ => {}
        }
        let mut length_override = None;
        if !matches!(&object.content, Content::Machine(m) if m.output == "AUDIO")
            && !matches!(
                &object.content,
                Content::Audio { .. }
                    | Content::Comment(_)
                    | Content::EmbeddedCsd(_)
                    | Content::Lines(_)
                    | Content::Zak { .. }
                    | Content::Frozen { .. }
            )
        {
            timing.chain.check_dependencies(generation.session)?;
        }
        let mut machine_id = None;
        let mut notes = match &object.content {
            Content::Generic(t) => generation.parse_score(t)?,
            Content::Script { .. } | Content::External { .. }
                if generation.session.callback.is_none() =>
            {
                return Err(external_runtime_required(object));
            }
            Content::Script {
                field,
                code,
                on_load,
                ..
            } => {
                let language = render_host::language(field);
                if generation.measuring && *on_load {
                    generation.session.script(
                        PATH,
                        language,
                        "onLoad",
                        code,
                        timing.duration.beats,
                        None,
                    )?;
                }
                let text = generation.session.script(
                    PATH,
                    language,
                    "score",
                    code,
                    timing.duration.beats,
                    None,
                )?;
                generation.parse_score(&text)?
            }
            Content::External { text, command, .. } => {
                let text = generation.session.script(
                    PATH,
                    "external",
                    "score",
                    text,
                    timing.duration.beats,
                    Some(command),
                )?;
                generation.parse_score(&text)?
            }
            Content::JMask(m) => {
                let seed = generation.session.next_live_seed();
                let text = m.generate(timing.duration.beats, MAX_REPEAT_EVENTS, seed)?;
                generation.parse_events(&text, InstrumentSyntax::Numeric)
            }?,
            Content::Tracker(tracker) => {
                let (rows, steps) = tracker.generate(MAX_REPEAT_EVENTS)?;
                length_override = Some(steps);
                let mut events = Vec::with_capacity(rows.len());
                for row in rows {
                    // Each expanded template is one independent tracker note.
                    // Implicit carry cannot cross row or track boundaries.
                    let invalid = |message: &str| {
                        CompileError::new(
                            "/blueData/score/soundObject/trackList/track/trackerNotes",
                            format!("Tracker track {}, step {}: {message}", row.track, row.step),
                        )
                    };
                    let mut batch = generation
                        .parse_events(&row.text, InstrumentSyntax::Numeric)
                        .map_err(|e| invalid(&e.message))?;
                    if batch.len() != 1 {
                        return Err(invalid("Expected one numeric event per tracker row."));
                    }
                    events.push(batch.pop().unwrap());
                }
                events
            }
            // Layers and pattern steps render lines in placement coordinates.
            Content::Lines(_) => {
                return Err(CompileError::new(
                    PATH,
                    "LineObject requires a timeline placement.",
                ));
            }
            Content::Zak { lines, .. } => {
                if lines.iter().all(|(_, line)| line.points.is_empty()) {
                    return Ok(vec![]);
                }
                return Err(CompileError::new(
                    PATH,
                    "ZakLineObject requires a timeline placement.",
                ));
            }
            Content::Machine(m) if m.template.requires_string_channels() => {
                return Err(CompileError::new(
                    PATH,
                    "Machine generation requires unsupported string channels.",
                ));
            }
            Content::Machine(m) if m.output == "AUDIO" => {
                let length = timing.duration.beats;
                let absolute = generation.envelope_allowed && !m.template.parameters().is_empty();
                let (onset, finish, placed) = if absolute {
                    let (left, right) = generation.window;
                    let origin = finite(generation.beat_origin + timing.start.beats)?;
                    let onset = origin.max(left);
                    let finish = finite(origin + length)?;
                    let finish = if right > left {
                        finish.min(right)
                    } else {
                        finish
                    };
                    (onset, finish, finite(timing.start.beats + start.max(0.))?)
                } else {
                    let from = start.max(0.);
                    let until = if end > 0. { end.min(length) } else { length };
                    (from, until, finite(timing.start.beats + from)?)
                };
                if finish <= onset {
                    return Ok(vec![]);
                }
                let duration = finite(finish - onset)?;
                return Ok(vec![Note {
                    envelope: Some(if absolute {
                        PlacedEnvelope::Audio(AudioEnvelope {
                            voice: generation.private.len(),
                            cycle: None,
                            origin: timing.start.beats,
                            length,
                            onset,
                            finish,
                        })
                    } else {
                        PlacedEnvelope::PlainAudio
                    }),
                    private_instrument_target: true,
                    instrument: {
                        let id = generation.reserve_audio(&m.template)?;
                        generation.own(object);
                        id
                    },
                    start: placed,
                    duration,
                    p2: None,
                    p3: java_double(duration),
                    tied: false,
                    fields: vec![],
                }]);
            }
            Content::Machine(m) => {
                let source = m.score(generation.session, timing.duration.beats)?;
                // Resolve self targets only after Blue applies carry to the
                // literal tokens. Distinct fractional self targets are separate.
                let syntax = if m.output == "BOTH" {
                    InstrumentSyntax::Machine
                } else {
                    InstrumentSyntax::Numeric
                };
                let mut notes = generation.parse_events(&source, syntax)?;
                // The Live parser keeps quoted p-fields intact. Unlike an
                // ordinary Live score, a Machine must start with a numeric
                // target even when a processor would replace p1.
                if generation.live
                    && notes
                        .iter()
                        .any(|n| !valid_instrument(&n.instrument) || n.instrument.starts_with('-'))
                {
                    return Err(CompileError::new(
                        PATH,
                        "A Live Machine needs positive numeric instrument numbers.",
                    ));
                }
                for note in &mut notes {
                    if note.instrument.contains("<MACHINE_ID>") {
                        note.private_instrument_target = true;
                        if machine_id.is_none() {
                            machine_id = Some(generation.reserve(&m.template)?);
                            generation.own(object);
                        }
                        if m.output == "BOTH" {
                            note.envelope = Some(PlacedEnvelope::Group(None));
                        }
                        note.instrument = note.instrument.replacen(
                            "<MACHINE_ID>",
                            machine_id.as_deref().unwrap(),
                            1,
                        );
                    }
                }
                notes
            }
            Content::Piano(p) => {
                let mut events = vec![];
                for line in p.lines() {
                    append(
                        &mut events,
                        generation.parse_events(&line?, InstrumentSyntax::PianoRoll)?,
                    )?;
                }
                events.sort_by(|a, b| a.start.total_cmp(&b.start));
                events
            }
            Content::Comment(_) => return Ok(vec![]),
            Content::EmbeddedCsd(_) => return Err(embedded_csd_unsupported()),
            Content::Audio { file, post } => {
                let Some((from, until)) = media_window(timing.duration.beats, start, end) else {
                    return Ok(vec![]);
                };
                let media = generation
                    .session
                    .audio("/blueData/score/soundObject/soundFileName", file)?;
                return Ok(vec![
                    self.media_note(timing, from, until, media, post, generation)?,
                ]);
            }
            Content::Frozen { file, channels, .. } => {
                let Some((from, until)) = media_window(timing.duration.beats, start, end) else {
                    return Ok(vec![]);
                };
                const PATH: &str = "/blueData/score/soundObject/frozenWaveFileName";
                let media = generation.session.audio(PATH, file).map_err(|error| {
                    CompileError::new(PATH, format!("FrozenSoundObject: {}", error.message))
                })?;
                // Measurement creates no output bus. Validate the file and stored
                // channel count here, and capacity only when generating audio.
                if Some(i64::from(media.channels)) != *channels
                    || (!generation.measuring && media.channels > generation.count)
                {
                    return Err(CompileError::new(
                        PATH,
                        "FrozenSoundObject: WAV channels do not match the stored channels or output configuration.",
                    ));
                }
                let post = match media.channels {
                    1 => "out aChannel1",
                    2 => "outs aChannel1, aChannel2",
                    _ => {
                        return Err(CompileError::new(
                            PATH,
                            "FrozenSoundObject requires mono or stereo WAV.",
                        ));
                    }
                };
                return Ok(vec![
                    self.media_note(timing, from, until, media, post, generation)?,
                ]);
            }
            Content::Instance(id) if id == "null" => return Ok(vec![]),
            Content::Instance(id) => {
                let target = self
                    .library
                    .iter()
                    .find(|(key, _)| key == id)
                    .ok_or_else(|| CompileError::new(PATH, "Unresolved instance."))?;
                let origin = generation.beat_origin;
                if start > 0. || end > start {
                    let mut left = MAX_REPEAT_EVENTS;
                    self.check_nested_resources(&target.1, &mut left, NestedResources::All)?;
                } else if generation.lines.absolute_zak
                    && generation.clips_placement(
                        finite(origin + timing.start.beats)?,
                        timing.duration.beats,
                    )?
                {
                    // Instances normalize their source. Check the active render
                    // range before entering the library's independent clock.
                    let mut left = MAX_REPEAT_EVENTS;
                    self.check_nested_resources(&target.1, &mut left, NestedResources::Zak)?;
                }
                generation.lines.absolute_zak = false;
                generation.beat_origin =
                    finite(origin + timing.start.beats - target.1.basic.start.beats)?;
                let instance = generation.instance;
                generation
                    .instance
                    .get_or_insert_with(|| std::ptr::from_ref(object).addr());
                let (from, until) = if self.whole_source(&target.1) {
                    (0., -1.)
                } else {
                    (start, end)
                };
                let mut notes = self.generate(&target.1, from, until, None, generation)?;
                generation.instance = instance;
                generation.beat_origin = origin;
                normalize(&mut notes)?;
                notes
            }
            Content::Pattern(grid) => {
                length_override = Some(grid.beats as f64);
                let solo = grid.rows.iter().any(|r| r.solo && !r.muted);
                let mut notes = vec![];
                for row in &grid.rows {
                    if row.muted || (solo && !row.solo) || !row.steps.contains('1') {
                        continue;
                    }
                    let source = generation.parse_events(&row.score, InstrumentSyntax::Numeric)?;
                    for (i, step) in row.steps.bytes().enumerate() {
                        if step == b'1' {
                            let mut placed = generation.fields.copy(&source)?;
                            for n in &mut placed {
                                n.set_start(finite(
                                    n.start + i as f64 * (1. / grid.subdivisions as f64),
                                )?);
                            }
                            append(&mut notes, placed)?;
                        }
                    }
                }
                notes
            }
            Content::Poly(group) => {
                let transformed = timing.behavior != TimeBehavior::None;
                let origin = generation.beat_origin;
                let group_start = finite(origin + timing.start.beats)?;
                if start < 0. || (transformed && (start > 0. || end > start)) {
                    let mut left = MAX_REPEAT_EVENTS;
                    self.check_nested_resources(object, &mut left, NestedResources::All)?;
                } else if transformed
                    && generation.lines.absolute_zak
                    // An unscaled ancestor may have dropped its local end
                    // even though this transform extends past the render window.
                    && generation.clips_placement(group_start, timing.duration.beats)?
                {
                    let mut left = MAX_REPEAT_EVENTS;
                    self.check_nested_resources(object, &mut left, NestedResources::Zak)?;
                }
                generation.beat_origin = group_start;
                generation.lines.absolute_zak &= !transformed;
                let solo = global_solo.unwrap_or_else(|| group.has_solo());
                length_override = group.audition.source_span;
                // The render window is in transformed beats. Apply it after
                // generating the retained children in their original clock.
                let whole = transformed && self.whole_source(object);
                let (source_start, source_end) = if length_override.is_some() || whole {
                    (0., -1.)
                } else {
                    (start, end)
                };
                let mut notes = vec![];
                for layer in &group.layers {
                    if layer.muted || (solo && !layer.solo) {
                        continue;
                    }
                    let local = self.layer_notes(layer, source_start, source_end, generation)?;
                    append(&mut notes, local)?;
                }
                // A clipped source can lose the sibling defining the repeat
                // period. Only refuse a controlled private occurrence. A Both
                // Machine emitting ordinary score notes has no private clock.
                if generation.repetition == Repetition::Parent
                    && !whole
                    && notes.iter().any(|note| {
                        matches!(&note.envelope,
                        Some(PlacedEnvelope::Group(Some(group)))
                            if !generation.private[group.voice].template.parameters().is_empty())
                    })
                {
                    return Err(untransformed_audio());
                }
                generation.beat_origin = origin;
                notes
            }
        };
        timing.chain.apply(&mut notes, generation, true)?;
        if let Some(id) = machine_id.as_ref()
            && timing.behavior != TimeBehavior::None
            && notes.iter().any(|n| {
                matches!(n.envelope, Some(PlacedEnvelope::Group(None)))
                    && instrument_id(&n.instrument) == id.as_str()
            })
            && !notes.iter().any(|n| n.start + n.duration > 0.)
        {
            return Err(CompileError::new(
                PATH,
                "Machine private envelope requires a positive source span.",
            ));
        }
        // A Both Machine's curves span its placement.
        let mut voice_span = None;
        if let Some(id) = machine_id.as_ref()
            && let Content::Machine(m) = &object.content
            // A bare repeated sibling also consumes a private instrument
            // number per occurrence, even without a curve to place.
            && (!m.template.parameters().is_empty() || generation.repetition == Repetition::Machine)
        {
            let automated = (m.template.parameters().iter())
                .any(|p| p.automation.enabled && !p.automation.points.is_empty());
            // Electron gives each repetition its own instrument.
            if generation.repetition == Repetition::Unsupported {
                return Err(CompileError::new(
                    PATH,
                    "A Machine with Both output and controls isn't supported in a repeated placement or pattern row.",
                ));
            }
            let placeable =
                generation.envelope_allowed || generation.repetition == Repetition::Machine;
            if automated && !placeable {
                return Err(untransformed_audio());
            }
            generation.voices.charge_envelope(&m.template)?;
            voice_span = Some((id.clone(), timing.duration.beats, placeable));
        }
        if let Some((id, length, placeable)) = voice_span {
            let voice = generation.private.iter().position(|voice| voice.id == id);
            if let Some(voice) = voice {
                // A live curve could not be placed where compiling refuses one.
                generation.private[voice].placeable = placeable;
            }
            for n in &mut notes {
                if let Some(voice) = voice
                    && matches!(n.envelope, Some(PlacedEnvelope::Group(None)))
                    && instrument_id(&n.instrument) == id.as_str()
                {
                    n.envelope = Some(PlacedEnvelope::Group(Some(AudioEnvelope {
                        voice,
                        cycle: None,
                        origin: 0.,
                        length,
                        onset: 0.,
                        finish: 0.,
                    })));
                }
            }
        }
        transform(
            &mut notes,
            timing,
            length_override,
            machine_id.is_some(),
            &mut generation.fields,
        )?;
        if matches!(object.content, Content::Poly(_))
            && end > start
            && (timing.behavior == TimeBehavior::None || !self.whole_source(object))
        {
            notes.retain(|n| {
                n.envelope
                    .as_ref()
                    .and_then(PlacedEnvelope::onset)
                    .is_some()
                    || n.start <= end
            });
        }
        for n in &mut notes {
            n.shift_for_placement(timing.start.beats)?;
        }
        Ok(notes)
    }
}

impl PolyObject {
    fn has_solo(&self) -> bool {
        self.layers.iter().any(|l| l.solo)
    }
}

fn rebase(local: &mut Vec<Note>, start: f64) -> Result<(), CompileError> {
    for note in &mut *local {
        if start > 0. {
            note.shift_for_placement(-start)?;
        }
        if let Some(onset) = note.envelope.as_ref().and_then(PlacedEnvelope::onset) {
            // Clip independently of accumulated placement rounding.
            note.start = finite(onset - start)?;
        }
    }
    if start > 0. {
        // A Both Machine's notes are cut only after every processor, so one
        // that is already sounding stays until then.
        local.retain(|n| n.start >= 0. || matches!(n.envelope, Some(PlacedEnvelope::Group(_))));
    }
    Ok(())
}

fn append(notes: &mut Vec<Note>, mut batch: Vec<Note>) -> Result<(), CompileError> {
    if notes.len() + batch.len() > MAX_REPEAT_EVENTS {
        return Err(CompileError::new(PATH, "Score exceeds 8192 events."));
    }
    notes.append(&mut batch);
    Ok(())
}

fn transform(
    notes: &mut Vec<Note>,
    timing: &SoundObjectFields,
    length_override: Option<f64>,
    self_repeat: bool,
    fields: &mut FieldBudget,
) -> Result<(), CompileError> {
    if notes.is_empty() {
        return Ok(());
    }
    let mut length: f64 = 0.;
    for note in notes.iter() {
        length = length.max(finite(note.start + note.duration)?);
    }
    let length = length_override.unwrap_or(length);
    if length > 0.
        && matches!(
            timing.behavior,
            TimeBehavior::Repeat | TimeBehavior::RepeatClassic
        )
    {
        let period = timing
            .repeat
            .map(|r| r.beats)
            .filter(|&beats| beats > 0.)
            .unwrap_or(length);
        let mut result = vec![];
        repeat(notes, timing, period, |n, offset, start, duration| {
            fields.placement(n)?;
            let mut placed = Note {
                p2: None,
                start,
                duration,
                ..n.clone()
            };
            if let Some(PlacedEnvelope::Group(Some(group))) = &mut placed.envelope {
                // The Machine's own repeat spans the source phrase, even
                // with a shorter repeat point. A parent shifts that clock intact.
                if self_repeat {
                    group.length = length;
                }
                group.origin = finite(group.origin + offset)?;
                group.cycle = Some(offset.to_bits());
            }
            result.push(placed);
            Ok(())
        })?;
        *notes = result;
    } else if timing.behavior == TimeBehavior::Scale && length > 0. {
        let factor = finite(timing.duration.beats / length)?;
        for n in notes {
            n.set_start(finite(n.start * factor)?);
            n.duration = finite(n.duration * factor)?;
        }
    }
    Ok(())
}

fn repeat(
    notes: &mut [Note],
    timing: &SoundObjectFields,
    period: f64,
    mut emit: impl FnMut(&Note, f64, f64, f64) -> Result<(), CompileError>,
) -> Result<(), CompileError> {
    let over_budget = || CompileError::new(PATH, "Repeat exceeds 8192 candidate events.");
    if timing.duration.beats / period > (MAX_REPEAT_EVENTS / notes.len()) as f64 {
        return Err(over_budget());
    }
    notes.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap());
    let classic = timing.behavior == TimeBehavior::RepeatClassic;
    let mut offset = 0.0;
    let mut budget = MAX_REPEAT_EVENTS;
    loop {
        budget = budget.checked_sub(notes.len()).ok_or_else(over_budget)?;
        let next = finite(offset + period)?;
        let last = next >= timing.duration.beats;
        let boundary = next.min(timing.duration.beats);
        for note in notes.iter() {
            let beat = finite(offset + note.start)?;
            let mut duration = note.duration;
            if classic {
                // Only the last pass is limited, and stops at the first
                // incomplete note instead of shortening it.
                if last && note.start + duration > timing.duration.beats - offset {
                    break;
                }
            } else {
                if beat >= boundary {
                    break;
                }
                if finite(beat + duration)? > boundary {
                    duration = finite(boundary - beat)?;
                }
            }
            emit(note, offset, beat, duration)?;
        }
        if last {
            return Ok(());
        }
        offset = next;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::BlueData;

    fn first_layer(score: &mut Score) -> &mut super::super::SoundLayer {
        let Group::Poly(group) = &mut score.groups[0] else {
            panic!()
        };
        let Content::Poly(p) = &mut group.content else {
            panic!()
        };
        &mut p.layers[0]
    }
    #[test]
    fn repeat_copies_check_both_private_budgets_before_reserving_another_voice() {
        let mut project = BlueData::read(
            include_str!("../../../../../fixtures/repeated-machine.blue"),
            "budget",
            &mut vec![],
        )
        .unwrap();
        let object = first_layer(&mut project.score).objects[0].clone();
        for points in [false, true] {
            let mut session = Session::default();
            let mut generation = Generation {
                next: Some(2),
                envelope_allowed: true,
                ..Generation::standalone(&mut session)
            };
            let mut notes = project
                .score
                .generate(&object, 0., -1., None, &mut generation)
                .unwrap();
            let mut occurrences = Occurrences::default();
            occurrences.bind(&mut notes[0], &mut generation).unwrap();
            let expected = if points {
                generation.voices.envelope_points = 0;
                "point limit"
            } else {
                generation.voices.voice_bytes = 0;
                "64 MiB"
            };
            let error = occurrences
                .bind(&mut notes[2], &mut generation)
                .unwrap_err();
            assert!(error.message.contains(expected), "{}", error.message);
            assert_eq!(generation.private.len(), 1);
            assert_eq!(generation.next, Some(3));
        }
    }

    fn phrase(text: &str) -> BlueData {
        let mut project = BlueData::read(
            include_str!("../../../../../fixtures/sine.blue"),
            "notes",
            &mut vec![],
        )
        .unwrap();
        project.score.set_text(text.into());
        project
    }

    #[test]
    fn scales_ties_and_carries_fields_without_changing_source() {
        let project = phrase("; intro\r\ni 1.01 0 -1 440 0.20 // tie\ni1.02 1 3 220");
        let xml = project.save_xml();
        for _ in 0..2 {
            let notes = project.score.render_notes(0.0, -1.0).unwrap();
            assert_eq!(
                notes.lines,
                ["i1.01\t0.0\t-0.5\t440\t0.20", "i1.02\t0.5\t1.5\t220\t0.20"]
            );
            assert_eq!(notes.duration, 2.0);
            assert_eq!(project.save_xml(), xml);
        }
    }

    #[test]
    fn rejects_invalid_or_unsupported_events_without_partial_output() {
        for line in [
            "i1 0",
            "i1 + +",
            "i1 0 NaN",
            "i1 0 1 2e400",
            "i1 0 1 [4/0]",
            "f1 0 4",
            "i1 0 1e308 5\ni1 1e308 1e308",
        ] {
            let project = phrase(&format!("i1 0 1\n{line}"));
            let xml = project.save_xml();
            assert!(project.score.render_notes(0.0, -1.0).is_err(), "{line}");
            assert_eq!(project.save_xml(), xml);
        }
    }

    #[test]
    fn layer_selection_and_window_use_different_end_boundaries() {
        let mut score = phrase("i1 0 3\ni1 1 2\ni1 1.5 1").score;
        first_layer(&mut score).solo = true;
        first_layer(&mut score).objects[0].basic.behavior = TimeBehavior::None;
        first_layer(&mut score).objects[0].basic.start.beats = 1.0;
        let Group::Poly(group) = &mut score.groups[0] else {
            panic!()
        };
        group.basic.start.beats = 0.25;
        assert!(score.render_notes(0.0, 1.0).unwrap().lines.is_empty());
        assert!(score.render_notes(3.0, -1.0).unwrap().lines.is_empty());
        let notes = score.render_notes(1.5, 2.0).unwrap();
        assert_eq!(notes.lines, ["i1\t0.75\t2"]);
        assert_eq!(notes.duration, 2.75);
        first_layer(&mut score).muted = true;
        assert!(score.render_notes(0.0, -1.0).unwrap().lines.is_empty());
    }

    #[test]
    fn repeat_clips_but_classic_drops_incomplete_final_events() {
        let mut score = phrase("i1 0.5 1\ni1 0 0.5").score;
        first_layer(&mut score).objects[0].basic.duration.beats = 1.75;
        first_layer(&mut score).objects[0].basic.repeat = Some(super::super::Coordinate::beats(1.));
        first_layer(&mut score).objects[0].basic.behavior = TimeBehavior::Repeat;
        assert_eq!(
            score.render_notes(0.0, -1.0).unwrap().lines,
            [
                "i1\t0.0\t0.5",
                "i1\t0.5\t0.5",
                "i1\t1.0\t0.5",
                "i1\t1.5\t0.25"
            ]
        );
        first_layer(&mut score).objects[0].basic.behavior = TimeBehavior::RepeatClassic;
        assert_eq!(
            score.render_notes(0.0, -1.0).unwrap().lines,
            ["i1\t0.0\t0.5", "i1\t0.5\t1", "i1\t1.0\t0.5"]
        );
        first_layer(&mut score).objects[0].basic.repeat =
            Some(super::super::Coordinate::beats(1e-30));
        assert!(score.render_notes(0.0, -1.0).is_err());
    }
}
