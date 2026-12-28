//! One dry stereo assignment. The ordinary shared writer continues to
//! own both strip levels and their gates, including across body changes.
use super::*;
use crate::project::csd::orchestra::MixerAddress;
use crate::project::mixer::{LEVEL_INDEX, MixerChannelSlot};

const SLOTS: [MixerChannelSlot; 2] = [MixerChannelSlot::Source(0), MixerChannelSlot::Master];
const BUS: [&str; 2] = ["ga_bluemix_0_0", "ga_bluemix_0_1"];
const ADDRESS: u32 = LAST_PRIVATE_ADDRESS + 1;

#[derive(Clone, Debug)]
pub(super) struct Program {
    header: Range<usize>,
    event: Range<usize>,
}

impl Program {
    pub(super) fn lower(&self, csd: &mut String) {
        csd.replace_range(self.event.clone(), &format!("i{ADDRESS}\t0.0\t-1"));
        csd.replace_range(
            self.header.clone(),
            &format!("instr {ADDRESS}\t;Blue Mixer Instrument\n"),
        );
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Strip {
    key: NodeId,
    name: String,
    association: String,
    output: String,
    parameter: String,
}

#[derive(Clone, Debug)]
pub(super) struct Writer {
    generation: Arc<()>,
    controls: Vec<EngineControl>,
    strips: [Strip; 2],
    seeds: [(f64, f64, bool, bool); 2],
}

fn strips(doc: &ProjectDocument) -> Result<[Strip; 2], CompileError> {
    let data = doc.compilable()?;
    let mixer = &data.mixer;
    let [source] = mixer.sources.as_slice() else {
        return Err(unavailable());
    };
    let voice = doc.live_orchestra_owner(true)?;
    let id = voice.assignment_id.ok_or_else(unavailable)?;
    // Disabled assignments can still reserve addresses. This profile
    // admits exactly one assignment and no other address reservations.
    if data.assignment.iter().count() != 1
        || mixer.panning
        || !mixer.subs.is_empty()
        || mixer.extra != 0.
        || (!source.association.is_empty() && source.association != id)
        || (source.association.is_empty() && source.name != id)
        || !matches!(source.output.as_str(), "" | "Master")
        || super::super::audio_header(&data.properties, super::super::Profile::Realtime)?.1 != 2
        || mixer.channels().any(|(_, channel)| {
            channel.automation[LEVEL_INDEX].enabled
                || channel.chains.iter().any(|chain| !chain.is_empty())
        })
    {
        return Err(unavailable());
    }
    Ok(std::array::from_fn(|i| {
        let channel = [source, &mixer.master][i];
        Strip {
            key: doc.identities.mixer_channel_key(SLOTS[i]),
            name: channel.name.clone(),
            association: channel.association.clone(),
            output: channel.output.clone(),
            parameter: channel.ids[LEVEL_INDEX].clone(),
        }
    }))
}

impl Writer {
    pub(super) fn capture(
        doc: &ProjectDocument,
        engine: &EnginePlan,
    ) -> Result<Self, CompileError> {
        if !engine.is_score_writer() || engine.playback.meter_binding_map.is_some() {
            return Err(unavailable());
        }
        Self::capture_strips(doc, engine)
    }

    pub(super) fn capture_strips(
        doc: &ProjectDocument,
        engine: &EnginePlan,
    ) -> Result<Self, CompileError> {
        let strips = strips(doc)?;
        if !engine.matches_document(doc)
            || engine.controls.len() != 2
            || engine.controls.iter().zip(&strips).any(|(control, strip)| {
                control.parameter_id != strip.parameter
                    || control.manual_locked
                    || control.automation.is_some()
            })
        {
            return Err(unavailable());
        }
        let mixer = &doc.compilable()?.mixer;
        let seeds = [&mixer.sources[0], &mixer.master].map(|c| {
            (
                c.values[LEVEL_INDEX],
                c.automation[LEVEL_INDEX].fixed,
                c.muted,
                c.solo,
            )
        });
        Ok(Self {
            generation: engine.binding_generation.clone(),
            controls: engine.controls.clone(),
            strips,
            seeds,
        })
    }

    pub(super) fn matches_layout(&self, doc: &ProjectDocument) -> bool {
        strips(doc).is_ok_and(|mut next| {
            // SetEnabled can promote a legacy name-only source to the same
            // explicit assignment. strips() checked that assignment's ID.
            // Compare every other field, including the original strip key.
            let source = &mut next[0];
            if self.strips[0].association.is_empty() && source.association == source.name {
                source.association.clear();
            }
            self.strips == next
        })
    }

    pub(super) fn matches(&self, engine: &EnginePlan, score: &ScheduledScore) -> bool {
        engine.is_score_writer()
            && engine.playback.meter_binding_map.is_none()
            && Arc::ptr_eq(&self.generation, &engine.binding_generation)
            && self.controls == engine.controls
            && engine.matches_document(&score.source)
            && engine.matches_shared_startup(&score.document, score.revision, &score.startup)
    }

    pub(super) fn prepare(
        self: &Arc<Self>,
        doc: &ProjectDocument,
    ) -> Result<LiveOrchestraPlan, CompileError> {
        let snapshot = self.seeded_snapshot(doc)?;
        let mut next = snapshot.prepare_orchestra(false, Some(self.clone()))?;
        next.score.source = Arc::new(doc.clone());
        Ok(next)
    }

    pub(super) fn seeded_snapshot(
        &self,
        doc: &ProjectDocument,
    ) -> Result<ProjectDocument, CompileError> {
        if !self.matches_layout(doc) {
            return Err(unavailable());
        }
        // Restore the proven startup link and writer seeds only. Never substitute
        // an entire channel, which could conceal a new route or automation.
        let mut snapshot = doc.clone();
        let data = snapshot.current.as_mut().ok_or_else(unavailable)?;
        data.mixer.sources[0]
            .association
            .clone_from(&self.strips[0].association);
        for (slot, (level, fixed, muted, solo)) in SLOTS.into_iter().zip(self.seeds) {
            let c = data.mixer.channel_mut(slot);
            c.values[LEVEL_INDEX] = level;
            c.automation[LEVEL_INDEX].fixed = fixed;
            c.muted = muted;
            c.solo = solo;
        }
        Ok(snapshot)
    }
}

pub(super) fn check_program(
    score: &ScheduledScore,
    source: &str,
    voice_end: usize,
) -> Result<Program, CompileError> {
    let startup = &score.startup;
    if startup.meter_binding_map.is_some() {
        return Err(unavailable());
    }
    check_image(
        startup,
        &startup.csd_text,
        &score.instrument_numbers,
        source,
        voice_end,
    )
}

pub(super) fn check_image(
    startup: &crate::project::RenderCsdResult,
    text: &str,
    numbers: &[u32],
    source: &str,
    voice_end: usize,
) -> Result<Program, CompileError> {
    let mut lines = source.lines().rev();
    // scheduled::orchestra already confines the authored final
    // blueMixerOut to two declared local signals. Check its expansion too.
    for bus in BUS.into_iter().rev() {
        let mut parts = lines
            .next()
            .ok_or_else(unavailable)?
            .split_ascii_whitespace();
        if parts.next() != Some(bus)
            || parts.next() != Some("+=")
            || parts.next().is_none()
            || parts.next().is_some()
        {
            return Err(unavailable());
        }
    }
    // Derive the expected spelling from the same numeric allocation as
    // ordinary playback. Never infer addresses from user text or markers.
    let address = MixerAddress::for_numbers(numbers)?;
    let header = address.header();
    let event = address.shared_event();
    let mut headers = text.match_indices(&header);
    let (start, _) = headers.next().ok_or_else(unavailable)?;
    let section = text
        .find("\n</CsInstruments>\n\n<CsScore>\n")
        .ok_or_else(unavailable)?;
    let tail = format!("{event}\ne\n\n</CsScore>\n\n</CsoundSynthesizer>");
    let prefix = text.strip_suffix(&tail).ok_or_else(unavailable)?;
    if startup.parameters.len() != 2
        || startup
            .mixer_gate_bindings
            .as_ref()
            .is_none_or(|g| g.gates.len() != 2)
        || startup.panner_bindings.is_some()
        || startup.live_only_always_on_notes.as_slice() != [event.as_str()]
        || headers.next().is_some()
        || start < voice_end
        || !text[..start].ends_with('\n')
        || start + header.len() > section
        || section >= prefix.len()
        || !prefix.ends_with("f 0 z\n\n")
        || text.matches(&event).count() != 1
        || lines.any(|line| line.contains("ga_bluemix_"))
    {
        return Err(unavailable());
    }
    Ok(Program {
        header: start..start + header.len(),
        event: prefix.len()..prefix.len() + event.len(),
    })
}

pub(super) fn markers(target: u32) -> String {
    format!(
        "{MARKER}route {target} {} {}\n{MARKER}mixer {ADDRESS}\n",
        BUS[0], BUS[1]
    )
}
