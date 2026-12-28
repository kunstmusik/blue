//! One dry voice in the shared Score/Clips program. Routing still owns the
//! graph, controls and meter taps. Only the native host can adopt a revision.
use super::*;
use crate::project::{LiveMixerRoutingBinding, LiveMixerRoutingStartup, PreparedClipScore};

#[derive(Clone, Debug)]
pub struct SharedLiveOrchestraPlan {
    admission: Arc<Admission>,
    revision: u32,
    history: HistoryState,
    authored: String,
    source: String,
}

#[derive(Debug)]
struct Admission {
    owner: LiveOrchestraOwner,
    assignment_mark: Option<NodeId>,
    target: u32,
    required_fields: usize,
    binding: LiveMixerRoutingBinding,
    writer: mixer::Writer,
    header: (String, u32),
    score: PreparedClipScore,
    declaration: Range<usize>,
    startup: String,
}

impl ProjectDocument {
    pub fn prepare_shared_live_orchestra(
        &self,
        score: &PreparedClipScore,
        engine: &EnginePlan,
        routing: &LiveMixerRoutingStartup,
    ) -> Result<SharedLiveOrchestraPlan, CompileError> {
        if self.routing_projection
            || !routing.matches_shared_plan(score, engine)
            || !routing.is_dynamic()
            || engine.is_score_writer()
            || engine.source_publication() != self.publication()
        {
            return Err(changed());
        }
        let writer = mixer::Writer::capture_strips(self, engine)?;
        let voice = self.live_orchestra_owner(true)?;
        let (target, required_fields) = qualify(self, &voice, score)?;
        if !events_match(score, target, required_fields) {
            return Err(changed());
        }
        let stock = &score.startup.csd_text;
        let declaration = voice_block(stock, target)?;
        let mut startup = routing.csd_text.clone();
        // The compiler inserts the routing bank after the voice. Do not use
        // stock offsets for the relocated Mixer header or always-on event.
        if !startup.starts_with(&stock[..declaration.end])
            || startup.contains(MARKER)
            || !stock.contains(&format!(
                ";@blue-score-host-v1\n;@blue-score-clips-v2\n;@blue-clip-targets {target}\n;@blue-score-shared-v1\n"
            ))
        {
            return Err(changed());
        }
        let source = voice_source(&stock[declaration.clone()])?;
        let program = mixer::check_image(
            &score.startup,
            &startup,
            &[target],
            &source,
            declaration.end,
        )?;
        program.lower(&mut startup);
        lower_voice(
            &mut startup,
            declaration.clone(),
            target,
            &source,
            mixer::markers(target),
        );
        Ok(SharedLiveOrchestraPlan {
            admission: Arc::new(Admission {
                owner: voice.owner,
                assignment_mark: voice.assignment_mark,
                target,
                required_fields,
                binding: routing.binding(),
                writer,
                header: realtime_header(self)?,
                score: score.clone(),
                declaration,
                startup,
            }),
            revision: self.revision,
            history: self.history_state(),
            authored: voice.instrument.text.clone(),
            source,
        })
    }
}

impl SharedLiveOrchestraPlan {
    pub fn owner(&self) -> &LiveOrchestraOwner {
        &self.admission.owner
    }

    pub fn target(&self) -> u32 {
        self.admission.target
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
        self.admission.startup.clone()
    }

    fn assignment<'a>(&self, doc: &'a ProjectDocument) -> Result<LiveVoice<'a>, CompileError> {
        let voice = doc.live_orchestra_owner(true)?;
        // Assignment keys include the load ID. A detached routing projection
        // retains those keys but has no authority to supply a voice edit.
        if doc.routing_projection
            || voice.owner != self.admission.owner
            || voice.assignment_mark != self.admission.assignment_mark
            || voice.assignment_id != Some(self.target().to_string().as_str())
        {
            return Err(changed());
        }
        Ok(voice)
    }

    pub fn matches_assignment(&self, doc: &ProjectDocument, assignment: &str) -> bool {
        self.owner().to_opaque_id() == assignment && self.assignment(doc).is_ok()
    }

    /// Cheap editor projection. Allow incomplete drafts and leave compilation
    /// and full schedule validation to explicit replacement preparation.
    pub fn matches_assignment_dependencies(&self, doc: &ProjectDocument) -> bool {
        self.assignment(doc).is_ok()
            && self.admission.writer.matches_layout(doc)
            && realtime_header(doc).is_ok_and(|header| header == self.admission.header)
    }

    /// Only the original body can describe the startup program.
    pub fn matches_shared_plan(
        &self,
        score: &PreparedClipScore,
        engine: &EnginePlan,
        routing: &LiveMixerRoutingStartup,
    ) -> bool {
        self.revision == self.admission.score.revision
            && self.admission.binding == routing.binding()
            && routing.matches_shared_plan(score, engine)
    }

    /// Check only the voice contract for refreshed events. The host still
    /// verifies schedule ownership, timing and freshness before publication.
    pub fn accepts_events(&self, score: &PreparedClipScore) -> bool {
        events_match(score, self.target(), self.admission.required_fields)
    }

    pub fn prepare_replacement(&self, doc: &ProjectDocument) -> Result<Self, CompileError> {
        let admitted = &self.admission;
        let voice = self.assignment(doc)?;
        if doc.revision <= self.revision {
            return Err(changed());
        }
        // A refreshed event may supply only the startup minimum, even if
        // every note in the original schedule happened to have more fields.
        let (target, required_fields) = qualify(doc, &voice, &admitted.score)?;
        if target != self.target() || required_fields > admitted.required_fields {
            return Err(changed());
        }
        // Validate against the original launch program, not a synthesized
        // scheduled Score. Neither script permissions nor callbacks are supplied.
        let snapshot = admitted.writer.seeded_snapshot(doc)?;
        let metering = admitted.score.startup.meter_binding_map.is_some();
        let (next, _) = snapshot.prepare_clips(metering, Default::default())?;
        let text = &next.startup.csd_text;
        let block = voice_block(text, self.target())?;
        if !same_schedule(&admitted.score, &next)
            || !equal_outside(
                &admitted.score.startup.csd_text,
                &admitted.declaration,
                text,
                &block,
            )
        {
            return Err(changed());
        }
        let source = voice_source(&text[block.clone()])?;
        mixer::check_image(&next.startup, text, &[self.target()], &source, block.end)?;
        Ok(Self {
            admission: admitted.clone(),
            revision: doc.revision,
            history: doc.history_state(),
            authored: voice.instrument.text.clone(),
            source,
        })
    }

    pub fn check_replacement(&self, next: &Self) -> Result<(), CompileError> {
        if !Arc::ptr_eq(&self.admission, &next.admission) || next.revision <= self.revision {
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

fn qualify(
    doc: &ProjectDocument,
    voice: &LiveVoice<'_>,
    score: &PreparedClipScore,
) -> Result<(u32, usize), CompileError> {
    let data = doc.compilable()?;
    // Keep the existing numeric oscillator and dependency qualifier. It
    // checks the voice, header and tempo without collecting scheduled notes.
    let profile = doc.scheduled_graph()?;
    let authored = voice.instrument;
    let graph = score.compiled_graph.as_ref().ok_or_else(changed)?;
    if graph.emitted_targets.len() != 1
        || !graph.emitted_targets.contains(&profile.target)
        || profile.tempo != score.tempo
        || data.score.track_instruments().next().is_some()
        || !super::super::clip_requirements(data)?.is_empty()
        || [
            &authored.text,
            &authored.name,
            &authored.global_orc,
            &authored.global_sco,
            &data.global_orc,
            &data.global_sco,
            &data.tables,
            &data.properties.title,
            &data.properties.author,
            &data.properties.notes,
        ]
        .into_iter()
        .any(|text| {
            text.contains(['<', '>']) || text.contains(";@blue-") || text.contains(['\r', '\0'])
        })
    {
        return Err(changed());
    }
    Ok((profile.target, profile.required_fields))
}

fn events_match(score: &PreparedClipScore, target: u32, required_fields: usize) -> bool {
    score
        .events
        .iter()
        .chain(score.clips.iter().flat_map(|clip| &clip.events))
        .all(|event| {
            if event.pfields.len() < required_fields {
                return false;
            }
            // StockOrchestraRevision::admitsP1 checks the least precise
            // address of this bank, including before the first replacement.
            let p1 = event.pfields[0];
            let fraction = p1.fract();
            let last = f64::from(LAST_PRIVATE_ADDRESS);
            p1.trunc() == f64::from(target) && (last + fraction) - last == fraction
        })
}

fn same_schedule(a: &PreparedClipScore, b: &PreparedClipScore) -> bool {
    a.document == b.document
        && a.tempo == b.tempo
        && a.tracks == b.tracks
        && a.clips == b.clips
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
        "Shared Orchestra requires the same dry instrument, launcher and Mixer. Replay to hear the edit.",
    )
}
