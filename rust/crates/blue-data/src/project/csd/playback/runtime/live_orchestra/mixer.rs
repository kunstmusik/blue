//! Dry stereo assignments. The ordinary writer continues to own strip
//! levels and gates across body changes.
use super::*;
use crate::project::csd::orchestra::MixerAddress;
use crate::project::mixer::{LEVEL_INDEX, MixerChannelSlot};

const BUS: [&str; 2] = ["ga_bluemix_0_0", "ga_bluemix_0_1"];
const ADDRESS: u32 = LAST_PRIVATE_ADDRESS + 1;

#[derive(Clone, Debug)]
pub(super) struct Program {
    pub(super) address: u32,
    header: Range<usize>,
    event: Range<usize>,
}

impl Program {
    pub(super) fn lower(&self, csd: &mut String) {
        let address = self.address;
        csd.replace_range(self.event.clone(), &format!("i{address}\t0.0\t-1"));
        csd.replace_range(
            self.header.clone(),
            &format!("instr {address}\t;Blue Mixer Instrument\n"),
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
    strips: Vec<Strip>,
    seeds: Vec<(MixerChannelSlot, f64, f64, bool, bool)>,
}

fn strips(doc: &ProjectDocument) -> Result<Vec<Strip>, CompileError> {
    let data = doc.compilable()?;
    let mixer = &data.mixer;
    if !mixer.enabled
        || mixer.sources.is_empty()
        || data.assignment.iter().len() != mixer.sources.len()
        || mixer.panning
        || !mixer.subs.is_empty()
        || mixer.extra != 0.
        || mixer.master.name != "Master"
        || mixer
            .sources
            .iter()
            .any(|source| !matches!(source.output.as_str(), "" | "Master"))
        || super::super::audio_header(&data.properties, super::super::Profile::Realtime)?.1 != 2
        || mixer.channels().any(|(_, channel)| {
            channel.automation[LEVEL_INDEX].enabled
                || channel.chains.iter().any(|chain| !chain.is_empty())
        })
    {
        return Err(unavailable());
    }
    Ok(mixer
        .channels()
        .map(|(slot, channel)| Strip {
            key: doc.identities.mixer_channel_key(slot),
            name: channel.name.clone(),
            association: channel.association.clone(),
            output: channel.output.clone(),
            parameter: channel.ids[LEVEL_INDEX].clone(),
        })
        .collect())
}

impl Writer {
    pub(super) fn capture(
        doc: &ProjectDocument,
        engine: &EnginePlan,
    ) -> Result<Self, CompileError> {
        if !engine.is_score_writer() || engine.playback.meter_binding_map.is_some() {
            return Err(unavailable());
        }
        let voice = doc.live_orchestra_owner(true)?;
        let id = voice.assignment_id.ok_or_else(unavailable)?;
        let [source] = doc.compilable()?.mixer.sources.as_slice() else {
            return Err(unavailable());
        };
        if (!source.association.is_empty() && source.association != id)
            || (source.association.is_empty() && source.name != id)
        {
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
            || engine.controls.len() != strips.len()
            || engine.controls.iter().zip(&strips).any(|(control, strip)| {
                control.parameter_id != strip.parameter
                    || control.manual_locked
                    || control.automation.is_some()
            })
        {
            return Err(unavailable());
        }
        let mixer = &doc.compilable()?.mixer;
        let seeds = mixer
            .channels()
            .map(|(slot, c)| {
                (
                    slot,
                    c.values[LEVEL_INDEX],
                    c.automation[LEVEL_INDEX].fixed,
                    c.muted,
                    c.solo,
                )
            })
            .collect();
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
            // explicit assignment. Keep all other links and keys exact.
            for (source, original) in next
                .iter_mut()
                .zip(&self.strips)
                .take(self.strips.len() - 1)
            {
                if original.association.is_empty() && source.association == source.name {
                    source.association.clear();
                }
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
        for (channel, strip) in data.mixer.sources.iter_mut().zip(&self.strips) {
            channel.association.clone_from(&strip.association);
        }
        for &(slot, level, fixed, muted, solo) in &self.seeds {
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
    check_bus(source, 0)?;
    check_image(
        startup,
        &startup.csd_text,
        &score.instrument_numbers,
        voice_end,
    )
}

pub(super) fn buses(slot: usize) -> [String; 2] {
    std::array::from_fn(|lane| format!("ga_bluemix_{slot}_{lane}"))
}

pub(super) fn check_bus(source: &str, slot: usize) -> Result<(), CompileError> {
    let mut lines = source.lines().rev();
    // scheduled::orchestra already confines the authored final
    // blueMixerOut to two declared local signals. Check its expansion too.
    for bus in buses(slot).into_iter().rev() {
        let mut parts = lines
            .next()
            .ok_or_else(unavailable)?
            .split_ascii_whitespace();
        if parts.next() != Some(bus.as_str())
            || parts.next() != Some("+=")
            || parts.next().is_none()
            || parts.next().is_some()
        {
            return Err(unavailable());
        }
    }
    if lines.any(|line| line.contains("ga_bluemix_")) {
        return Err(unavailable());
    }
    Ok(())
}

pub(super) fn check_image(
    startup: &crate::project::RenderCsdResult,
    text: &str,
    numbers: &[u32],
    voice_end: usize,
) -> Result<Program, CompileError> {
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
    if startup.parameters.len() != numbers.len() + 1
        || startup
            .mixer_gate_bindings
            .as_ref()
            .is_none_or(|g| g.gates.len() != numbers.len() + 1)
        || startup.panner_bindings.is_some()
        || startup.live_only_always_on_notes.as_slice() != [event.as_str()]
        || headers.next().is_some()
        || start < voice_end
        || !text[..start].ends_with('\n')
        || start + header.len() > section
        || section >= prefix.len()
        || !prefix.ends_with("f 0 z\n\n")
        || text.matches(&event).count() != 1
    {
        return Err(unavailable());
    }
    let address = mixer_address(numbers.len())?;
    Ok(Program {
        address,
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

pub(super) fn mixer_address(count: usize) -> Result<u32, CompileError> {
    u32::try_from(count)
        .ok()
        .and_then(|n| n.checked_mul(BANK_WIDTH))
        .and_then(|offset| FIRST_ADDRESS.checked_add(offset))
        .filter(|&id| id <= i16::MAX as u32)
        .ok_or_else(unavailable)
}
