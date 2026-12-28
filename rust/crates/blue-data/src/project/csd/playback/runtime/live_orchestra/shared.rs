//! Fixed dry assignment banks for the shared Score/Clips program. Public
//! target order determines native addresses, never Mixer or Arrangement order.
use super::super::scheduled;
use super::*;
use crate::project::{
    LiveMixerRoutingBinding, LiveMixerRoutingStartup, PreparedClipScore, instrument::Assignment,
};
use std::{collections::HashSet, fmt::Write};

mod moves;
pub use moves::SharedOrchestraMove;
mod ownership;
pub use ownership::SharedOrchestraOwnerChange;

/// One admission and control catalog for all editable voices of a launcher.
#[derive(Clone, Debug)]
pub struct SharedOrchestraBank(Arc<Admission>);

/// A selected voice, initially at startup or prepared for an explicit Apply.
#[derive(Clone, Debug)]
pub struct SharedLiveOrchestraPlan {
    bank: SharedOrchestraBank,
    index: usize,
    revision: u32,
    history: HistoryState,
    authored: Arc<str>,
    source: Arc<str>,
}

#[derive(Debug)]
struct Admission {
    reservation: Option<(u32, u32)>,
    retained: ownership::RetainedOwners,
    voices: Vec<Voice>,
    history: HistoryState,
    binding: LiveMixerRoutingBinding,
    writer: mixer::Writer,
    header: (String, u32),
    score: PreparedClipScore,
    startup: String,
}

#[derive(Debug)]
struct Voice {
    owner: LiveOrchestraOwner,
    assignment_mark: Option<NodeId>,
    row: usize,
    strip: usize,
    target: u32,
    required_fields: usize,
    declaration: Range<usize>,
    authored: Arc<str>,
    source: Arc<str>,
}

impl ProjectDocument {
    /// Compatibility entry point for single-owner performers.
    pub fn prepare_shared_live_orchestra(
        &self,
        score: &PreparedClipScore,
        engine: &EnginePlan,
        routing: &LiveMixerRoutingStartup,
    ) -> Result<SharedLiveOrchestraPlan, CompileError> {
        if self.compilable()?.assignment.iter().len() != 1 {
            return Err(changed());
        }
        self.prepare_shared_orchestra_bank(score, engine, routing)?
            .voices()
            .next()
            .ok_or_else(changed)
    }

    pub fn prepare_shared_orchestra_bank(
        &self,
        score: &PreparedClipScore,
        engine: &EnginePlan,
        routing: &LiveMixerRoutingStartup,
    ) -> Result<SharedOrchestraBank, CompileError> {
        self.prepare_bank(score, engine, routing, None)
    }

    /// Reserve one unoccupied public number above the existing assignments.
    pub fn prepare_movable_shared_orchestra_bank(
        &self,
        score: &PreparedClipScore,
        engine: &EnginePlan,
        routing: &LiveMixerRoutingStartup,
        owner: u32,
        destination: u32,
    ) -> Result<SharedOrchestraBank, CompileError> {
        self.prepare_bank(score, engine, routing, Some((owner, destination)))
    }

    fn prepare_bank(
        &self,
        score: &PreparedClipScore,
        engine: &EnginePlan,
        routing: &LiveMixerRoutingStartup,
        reservation: Option<(u32, u32)>,
    ) -> Result<SharedOrchestraBank, CompileError> {
        if self.routing_projection
            || !routing.matches_shared_plan(score, engine)
            || !routing.matches_shared_startup_layout(self)
            || engine.is_score_writer()
            || engine.source_publication() != self.publication()
        {
            return Err(changed());
        }
        let writer = mixer::Writer::capture_strips(self, engine)?;
        qualify_environment(self, score)?;
        let data = self.compilable()?;
        let graph = score.compiled_graph.as_ref().ok_or_else(changed)?;
        let numbers = routing.shared_writer_numbers().ok_or_else(changed)?;
        let count = data.assignment.iter().len();
        if numbers.len() != count || graph.emitted_targets.len() != count || count == 0 {
            return Err(changed());
        }
        let stock = &score.startup.csd_text;
        let mut voices = Vec::with_capacity(count);
        let mut markers =
            String::from(";@blue-score-host-v1\n;@blue-score-clips-v2\n;@blue-clip-targets");
        for (row, assignment) in data.assignment.iter().enumerate() {
            let (target, required_fields) = qualify(assignment)?;
            if !graph.emitted_targets.contains(&target) {
                return Err(changed());
            }
            write!(markers, " {target}").unwrap();
            let strip = numbers
                .iter()
                .position(|&n| n == target)
                .ok_or_else(changed)?;
            let voice = self.assignment_voice(row, assignment)?;
            let declaration = voice_block(stock, target)?;
            let source = voice_source(&stock[declaration.clone()])?;
            mixer::check_bus(&source, strip)?;
            voices.push(Voice {
                owner: voice.owner,
                assignment_mark: voice.assignment_mark,
                row,
                strip,
                target,
                required_fields,
                declaration,
                authored: voice.instrument.text.as_str().into(),
                source: source.into(),
            });
        }
        markers.push_str("\n;@blue-score-shared-v1\n");
        if !stock.contains(&markers) {
            return Err(changed());
        }
        voices.sort_by_key(|voice| voice.target);
        let startup = lower(&voices, score, routing, numbers, reservation)?;
        let bank = SharedOrchestraBank(Arc::new(Admission {
            reservation,
            retained: ownership::RetainedOwners::capture(self)?,
            voices,
            history: self.history_state(),
            binding: routing.binding(),
            writer,
            header: realtime_header(self)?,
            score: score.clone(),
            startup,
        }));
        if !bank.accepts_events(score) {
            return Err(changed());
        }
        Ok(bank)
    }
}

fn lower(
    voices: &[Voice],
    score: &PreparedClipScore,
    routing: &LiveMixerRoutingStartup,
    numbers: &[u32],
    reservation: Option<(u32, u32)>,
) -> Result<String, CompileError> {
    let mut blocks = voices.iter().enumerate().collect::<Vec<_>>();
    blocks.sort_by_key(|(_, v)| v.declaration.start);
    let first = blocks.first().ok_or_else(changed)?.1.declaration.start;
    let end = blocks.last().ok_or_else(changed)?.1.declaration.end;
    let mut startup = routing.csd_text.clone();
    if !startup.starts_with(&score.startup.csd_text[..end])
        || startup.contains(MARKER)
        || blocks
            .windows(2)
            .any(|pair| pair[0].1.declaration.end > pair[1].1.declaration.start)
    {
        return Err(changed());
    }
    let address = mixer::mixer_address(voices.len() + usize::from(reservation.is_some()))?;
    let mut program = mixer::check_image(&score.startup, &startup, numbers, end)?;
    program.address = address;
    let mut manifest = format!("{MARKER}v1\n");
    for (index, voice) in voices.iter().enumerate() {
        let start = address_of(index);
        let [left, right] = mixer::buses(voice.strip);
        writeln!(
            manifest,
            "{MARKER}source {} {start} {} {}",
            voice.target,
            start + 1,
            start + BANK_WIDTH - 1
        )
        .unwrap();
        writeln!(manifest, "{MARKER}route {} {left} {right}", voice.target).unwrap();
    }
    let mut cold = String::new();
    if let Some((owner, to)) = reservation {
        let voice = voices
            .iter()
            .find(|v| v.target == owner)
            .ok_or_else(changed)?;
        if to >= FIRST_ADDRESS || voices.iter().any(|v| v.target >= to) {
            return Err(changed());
        }
        let start = address_of(voices.len());
        let [left, right] = mixer::buses(voice.strip);
        writeln!(
            manifest,
            "{MARKER}cold {to} {start} {} {}",
            start + 1,
            start + BANK_WIDTH - 1
        )
        .unwrap();
        writeln!(manifest, "{MARKER}route {to} {left} {right}").unwrap();
        cold = format!(
            "instr {start}\n{VOICE_START}aSilent init 0\n{left} += aSilent\n{right} += aSilent\n{VOICE_END}endin\n\n"
        );
    }
    writeln!(manifest, "{MARKER}mixer {address}").unwrap();
    // Change the later ranges first, always using the admitted routing image.
    program.lower(&mut startup);
    startup.insert_str(end, &cold);
    for (index, voice) in blocks.into_iter().rev() {
        startup.replace_range(
            voice.declaration.clone(),
            &format!(
                "instr {}\n{VOICE_START}{}\n{VOICE_END}endin\n\n",
                address_of(index),
                voice.source
            ),
        );
    }
    startup.insert_str(first, &manifest);
    if let Some((_, to)) = reservation {
        let offset = startup
            .find("\n;@blue-score-shared-v1\n")
            .ok_or_else(changed)?;
        startup.insert_str(offset, &format!(" {to}"));
    }
    Ok(startup)
}

// mixer_address bounds the complete bank before the first address is used.
fn address_of(index: usize) -> u32 {
    FIRST_ADDRESS + index as u32 * BANK_WIDTH
}

impl SharedOrchestraBank {
    pub fn startup_csd(&self) -> String {
        self.0.startup.clone()
    }

    pub fn matches_shared_plan(
        &self,
        score: &PreparedClipScore,
        engine: &EnginePlan,
        routing: &LiveMixerRoutingStartup,
    ) -> bool {
        self.0.binding == routing.binding() && routing.matches_shared_plan(score, engine)
    }

    pub fn voices(&self) -> impl Iterator<Item = SharedLiveOrchestraPlan> {
        self.0
            .voices
            .iter()
            .enumerate()
            .map(|(index, v)| self.view(index, v))
    }

    pub fn select(&self, assignment: &str) -> Option<SharedLiveOrchestraPlan> {
        self.voices()
            .find(|v| v.owner().to_opaque_id() == assignment)
    }

    pub fn voice(&self, target: u32) -> Option<SharedLiveOrchestraPlan> {
        let index = self.index(target)?;
        Some(self.view(index, &self.0.voices[index]))
    }

    fn index(&self, target: u32) -> Option<usize> {
        self.0
            .voices
            .binary_search_by_key(&target, |v| v.target)
            .ok()
    }

    fn view(&self, index: usize, v: &Voice) -> SharedLiveOrchestraPlan {
        SharedLiveOrchestraPlan {
            bank: self.clone(),
            index,
            revision: self.0.score.revision,
            history: self.0.history.clone(),
            authored: v.authored.clone(),
            source: v.source.clone(),
        }
    }

    /// The host separately validates ownership, timing and freshness.
    pub fn accepts_events(&self, score: &PreparedClipScore) -> bool {
        self.accepts_with_alias(score, false)
    }

    fn accepts_with_alias(&self, score: &PreparedClipScore, moved: bool) -> bool {
        score
            .events
            .iter()
            .chain(score.clips.iter().flat_map(|clip| &clip.events))
            .all(|event| {
                let Some(&p1) = event.pfields.first() else {
                    return false;
                };
                let target = p1.trunc() as u32;
                let (index, voice) = if let Some(index) = self.index(target) {
                    (index, &self.0.voices[index])
                } else if moved
                    && let Some((owner, to)) = self.0.reservation
                    && target == to
                {
                    let Some(index) = self.index(owner) else {
                        return false;
                    };
                    (self.0.voices.len(), &self.0.voices[index])
                } else {
                    return false;
                };
                // StockOrchestraRevision::admitsP1 checks the least precise address.
                let last = f64::from(address_of(index) + BANK_WIDTH - 1);
                let fraction = p1.fract();
                event.pfields.len() >= voice.required_fields && (last + fraction) - last == fraction
            })
    }
}

impl Admission {
    fn matches_owners(&self, doc: &ProjectDocument) -> bool {
        let Some(numbers) = doc
            .project()
            .and_then(|data| data.shared_assignment_numbers())
        else {
            return false;
        };
        numbers.len() == self.voices.len()
            && self
                .voices
                .iter()
                .all(|v| numbers.get(v.strip) == Some(&v.target) && v.matches(doc))
    }
}

impl Voice {
    fn matches(&self, doc: &ProjectDocument) -> bool {
        let Ok(data) = doc.compilable() else {
            return false;
        };
        let Some(assignment) = data.assignment.iter().as_slice().get(self.row) else {
            return false;
        };
        !doc.routing_projection
            && assignment.enabled
            && assignment.instrument.enabled()
            && assignment.instrument.kind == GENERIC
            && assignment.id == self.target.to_string()
            && doc
                .assignment_voice(self.row, assignment)
                .is_ok_and(|voice| {
                    voice.owner == self.owner && voice.assignment_mark == self.assignment_mark
                })
    }
}

impl SharedLiveOrchestraPlan {
    fn voice(&self) -> &Voice {
        &self.bank.0.voices[self.index]
    }

    /// Return the original startup catalog, never a partially edited graph.
    pub fn bank(&self) -> SharedOrchestraBank {
        self.bank.clone()
    }

    pub fn owner(&self) -> &LiveOrchestraOwner {
        &self.voice().owner
    }

    pub fn target(&self) -> u32 {
        self.voice().target
    }

    pub fn revision(&self) -> u32 {
        self.revision
    }

    pub fn history_state(&self) -> HistoryState {
        self.history.clone()
    }

    pub fn authored_body(&self) -> &str {
        &self.authored
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    /// Replacements supply source only. The admitted startup never changes.
    pub fn startup_csd(&self) -> String {
        self.bank.startup_csd()
    }

    pub fn matches_assignment(&self, doc: &ProjectDocument, assignment: &str) -> bool {
        self.owner().to_opaque_id() == assignment && self.voice().matches(doc)
    }

    /// Allow incomplete drafts. Explicit Apply validates the entire program.
    pub fn matches_assignment_dependencies(&self, doc: &ProjectDocument) -> bool {
        let admitted = &self.bank.0;
        admitted.matches_owners(doc)
            && admitted.writer.matches_layout(doc)
            && realtime_header(doc).is_ok_and(|header| header == admitted.header)
    }

    /// Keep single-owner hosts from admitting a partial multi-voice catalog.
    pub fn matches_shared_plan(
        &self,
        score: &PreparedClipScore,
        engine: &EnginePlan,
        routing: &LiveMixerRoutingStartup,
    ) -> bool {
        self.bank.0.voices.len() == 1
            && self.revision == self.bank.0.score.revision
            && self.bank.matches_shared_plan(score, engine, routing)
    }

    pub fn accepts_events(&self, score: &PreparedClipScore) -> bool {
        self.bank.accepts_events(score)
    }

    pub fn prepare_replacement(&self, doc: &ProjectDocument) -> Result<Self, CompileError> {
        let admitted = &self.bank.0;
        let voice = self.voice();
        if doc.revision <= self.revision || !admitted.matches_owners(doc) {
            return Err(changed());
        }
        let mut snapshot = admitted.writer.seeded_snapshot(doc)?;
        // Only replace peer bodies on this disposable projection. Their
        // identity, global dependencies, routes and marks must still match.
        let data = snapshot.current.as_mut().ok_or_else(changed)?;
        for (index, peer) in admitted.voices.iter().enumerate() {
            if index != self.index {
                let row = data
                    .assignment
                    .iter_mut()
                    .nth(peer.row)
                    .ok_or_else(changed)?;
                row.instrument.text = peer.authored.to_string();
            }
        }
        qualify_environment(&snapshot, &admitted.score)?;
        let rows = snapshot.compilable()?.assignment.iter();
        let mut authored = None;
        for (row, assignment) in rows.enumerate() {
            let (target, required) = qualify(assignment)?;
            let index = self.bank.index(target).ok_or_else(changed)?;
            let original = &admitted.voices[index];
            if original.row != row || required > original.required_fields {
                return Err(changed());
            }
            if index == self.index {
                authored = Some(Arc::from(assignment.instrument.text.as_str()));
            }
        }
        let metering = admitted.score.startup.meter_binding_map.is_some();
        let (next, _) = snapshot.prepare_clips(metering, Default::default())?;
        let text = &next.startup.csd_text;
        let block = voice_block(text, voice.target)?;
        if !same_schedule_shape(&admitted.score, &next)
            || !self.bank.accepts_events(&next)
            || !equal_outside(
                &admitted.score.startup.csd_text,
                &voice.declaration,
                text,
                &block,
            )
        {
            return Err(changed());
        }
        let source = voice_source(&text[block])?;
        mixer::check_bus(&source, voice.strip)?;
        Ok(Self {
            bank: self.bank.clone(),
            index: self.index,
            revision: doc.revision,
            history: doc.history_state(),
            authored: authored.ok_or_else(changed)?,
            source: source.into(),
        })
    }

    pub fn check_replacement(&self, next: &Self) -> Result<(), CompileError> {
        if !Arc::ptr_eq(&self.bank.0, &next.bank.0)
            || self.index != next.index
            || next.revision <= self.revision
        {
            return Err(changed());
        }
        Ok(())
    }
}

fn realtime_header(doc: &ProjectDocument) -> Result<(String, u32), CompileError> {
    super::super::audio_header(
        &doc.compilable()?.properties,
        super::super::Profile::Realtime,
    )
}

fn unsupported(text: &str) -> bool {
    text.contains(['<', '>', '\r', '\0']) || text.contains(";@blue-")
}

fn qualify_environment(
    doc: &ProjectDocument,
    score: &PreparedClipScore,
) -> Result<(), CompileError> {
    let data = doc.compilable()?;
    scheduled::qualify_environment(data)?;
    if scheduled::qualify_transport(data)?.2 != score.tempo
        || data.score.track_instruments().next().is_some()
        || !super::super::clip_requirements(data)?.is_empty()
        || [
            &data.global_orc,
            &data.global_sco,
            &data.tables,
            &data.properties.title,
            &data.properties.author,
            &data.properties.notes,
        ]
        .into_iter()
        .any(|text| unsupported(text))
    {
        return Err(changed());
    }
    let mut ids = HashSet::new();
    for (_, channel) in data.mixer.channels() {
        for (_, control) in channel.controls(false) {
            scheduled::bindings::qualify_control(control, &mut ids, "/blueData/mixer")?;
        }
    }
    Ok(())
}

fn qualify(assignment: &Assignment) -> Result<(u32, usize), CompileError> {
    let voice = &assignment.instrument;
    if !assignment.enabled
        || voice.kind != GENERIC
        || voice.requires_string_channels()
        || [
            &voice.text,
            &voice.name,
            &voice.global_orc,
            &voice.global_sco,
        ]
        .into_iter()
        .any(|text| unsupported(text))
    {
        return Err(changed());
    }
    let (target, body) = scheduled::qualify_assignment(assignment)?;
    let fields = scheduled::orchestra::qualify(&body, 2, true, &HashSet::new())?;
    Ok((target, fields))
}

// Clip refresh owns its event publication. Apply only borrows a recompiled
// projection to isolate the voice, so refreshed notes need not equal startup.
// Keep the Score and the assignment, Track and bin contracts fixed.
fn same_schedule_shape(a: &PreparedClipScore, b: &PreparedClipScore) -> bool {
    let (Some(original), Some(next)) = (&a.compiled_graph, &b.compiled_graph) else {
        return false;
    };
    a.document == b.document
        && original.tracks == next.tracks
        && original.clip_used_targets == next.clip_used_targets
        && a.tempo == b.tempo
        && a.tracks == b.tracks
        && a.clips.len() == b.clips.len()
        && a.clips.iter().zip(&b.clips).all(|(left, right)| {
            left.clip_id == right.clip_id
                && left.instance_id == right.instance_id
                && left.track_key == right.track_key
                && left.length_beats == right.length_beats
                && left.looping == right.looping
        })
        && a.events == b.events
        && a.score_track_keys == b.score_track_keys
        && a.start_beat == b.start_beat
        && a.end_beat == b.end_beat
        && a.bounded == b.bounded
        && a.tail_seconds == b.tail_seconds
        && a.grid == b.grid
}

fn changed() -> CompileError {
    CompileError::new(
        PATH,
        "Shared Orchestra requires the same dry instruments, launcher and Mixer. Replay to hear the edit.",
    )
}
