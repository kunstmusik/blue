//! Body-only layout for an already qualified, one-source scheduled Score.
//! Address and wrapper declarations follow specs/131-dynamic-orchestra-crud/
//! contracts/engine.md and the native StockOrchestraRevision.h contract.
use super::orchestra::{SHARED_VOICE_PREFIX, SHARED_VOICE_SUFFIX};
use super::scheduled::{ScheduledScore, orchestra::statements};
use crate::project::{
    AssignmentKey, BsbKind, CompileError, EngineControl, EngineControlPolicy, EnginePlan,
    HistoryState, LayerKey, ProjectDocument,
    bsb::KnobIdentity,
    editing::identity::NodeId,
    instrument::{BSB, GENERIC, GenericInstrument},
};
use std::{ops::Range, sync::Arc};

mod mixer;
mod retire;
mod shared;
pub use retire::LiveOrchestraOwnerChange;
pub use shared::{
    SharedLiveOrchestraPlan, SharedOrchestraBank, SharedOrchestraMove, SharedOrchestraOwnerChange,
};

const PATH: &str = "/blueData/arrangement";
const FIRST_ADDRESS: u32 = 64;
const BANK_WIDTH: u32 = 16;
const LAST_PRIVATE_ADDRESS: u32 = FIRST_ADDRESS + BANK_WIDTH - 1;
const MARKER: &str = ";@blue-live-orchestra-";
const VOICE_START: &str = concat!(
    "iBlueSharedTarget = p1\niBlueSharedClock = p2\niBlueSharedDuration = p3\n",
    "p1, p2, p3 blueOrchestraVoice iBlueSharedTarget, iBlueSharedClock, iBlueSharedDuration\n",
);
const VOICE_END: &str =
    "p1, p2, p3 blueOrchestraTime iBlueSharedTarget, iBlueSharedClock, iBlueSharedDuration\n";

/// The identity of the voice compiled for one replaceable target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LiveOrchestraOwner {
    Assignment(AssignmentKey),
    Track { id: String, replacement: u64 },
}

impl LiveOrchestraOwner {
    pub fn to_opaque_id(&self) -> String {
        match self {
            Self::Assignment(key) => key.to_opaque_id(),
            Self::Track { id, .. } => id.clone(),
        }
    }
}

/// Detached native projection. Its stable owner, source and dependencies
/// describe the same revision. It adds no fields to ordinary CSD or WASM.
#[derive(Clone, Debug)]
pub struct LiveOrchestraPlan {
    owner: LiveOrchestraOwner,
    assignment_mark: Option<NodeId>,
    target: u32,
    authored: String,
    authored_name: String,
    builder: Option<BuilderDependencies>,
    writer: Option<Arc<KnobWriter>>,
    mixer: Option<Arc<mixer::Writer>>,
    mixer_program: Option<mixer::Program>,
    source: String,
    score: ScheduledScore,
    declaration: Range<usize>,
    dependency_declaration: Range<usize>,
    /// The metering request this plan was prepared with. A replacement is
    /// only ever compared with a candidate of the same decision.
    metering: bool,
}

/// The note-move projection substitutes the startup body. Retain the
/// original bytes only for a separate, explicit Apply at that same revision.
#[derive(Debug)]
pub(super) struct MovedBody {
    owner: LiveOrchestraOwner,
    assignment_mark: Option<NodeId>,
    revision: u32,
    metering: bool,
    text: String,
}

#[derive(Clone, Debug, PartialEq)]
struct BuilderDependencies {
    replacements: Vec<(String, String)>,
    parameter_bounds: Vec<(f64, f64)>,
    global_orc: String,
    global_score: String,
    always_on: String,
}

impl BuilderDependencies {
    fn capture(authored: &GenericInstrument) -> Result<Option<Self>, CompileError> {
        Ok(if authored.kind == BSB {
            Some(BuilderDependencies {
                // A literal widget value may appear only inside the voice
                // block excluded from the ordinary startup comparison.
                replacements: authored.builder_replacements(0).ok_or_else(unavailable)?,
                // Parameter order matches the exported gk_blue_auto bindings.
                parameter_bounds: authored
                    .parameters()
                    .iter()
                    .map(|parameter| parameter.control().bounds)
                    .collect(),
                global_orc: authored.global_orc.clone(),
                global_score: authored.global_sco.clone(),
                always_on: authored.always_on.clone(),
            })
        } else {
            None
        })
    }
}

struct LiveVoice<'a> {
    owner: LiveOrchestraOwner,
    assignment_mark: Option<NodeId>,
    assignment_id: Option<&'a str>,
    instrument: &'a GenericInstrument,
}

/// Only the startup holding this binding can substitute its own seed.
#[derive(Debug)]
struct KnobWriter {
    generation: Arc<()>,
    control: EngineControl,
    widget: KnobIdentity,
}

fn knob_id(voice: &LiveVoice<'_>, control: &EngineControl) -> Option<KnobIdentity> {
    let [parameter] = voice.instrument.parameters() else {
        return None;
    };
    let interface = voice.instrument.control_interface(Vec::new()).ok()?;
    let [widget] = interface.widgets.as_slice() else {
        return None;
    };
    let BsbKind::Knob {
        min,
        max,
        value,
        binding,
        ..
    } = &widget.kind
    else {
        return None;
    };
    (binding.manual_id() == Some(control.parameter_id.as_str())
        && parameter.id == control.parameter_id
        && parameter.name == widget.name
        && parameter.automation.resolution_text() == control.resolution
        && parameter.control().bounds == (control.min, control.max)
        && (*min, *max) == (control.min, control.max)
        && *value == parameter.automation.fixed
        && (*min..=*max).contains(value))
    .then_some(())?;
    voice
        .instrument
        .automation_interface()?
        .root
        .bound_knob(parameter, &widget.id)
}

impl ProjectDocument {
    pub fn prepare_live_orchestra(&self) -> Result<LiveOrchestraPlan, CompileError> {
        self.prepare_live_orchestra_with(false)
    }

    /// Prepare the live Orchestra with the same metering decision the shared
    /// startup and every later replacement must keep.
    pub fn prepare_live_orchestra_with(
        &self,
        metering: bool,
    ) -> Result<LiveOrchestraPlan, CompileError> {
        self.prepare_orchestra(metering, None)
    }

    fn prepare_orchestra(
        &self,
        metering: bool,
        mixer: Option<Arc<mixer::Writer>>,
    ) -> Result<LiveOrchestraPlan, CompileError> {
        let LiveVoice {
            owner,
            assignment_mark,
            instrument: authored,
            ..
        } = self.live_orchestra_owner(mixer.is_some())?;
        let score = match owner {
            LiveOrchestraOwner::Assignment(_) => self.prepare_scheduled_score_with(metering)?,
            LiveOrchestraOwner::Track { .. } => self.scheduled_track_score(metering)?,
        };
        let builder = BuilderDependencies::capture(authored)?;
        let [target] = score.instrument_numbers.as_slice() else {
            return Err(unavailable());
        };
        let target = *target;
        let declaration = voice_block(&score.startup.csd_text, target)?;
        let dependency_declaration = voice_block(&score.startup_dependency_signature, target)?;
        let source = voice_source(&score.startup.csd_text[declaration.clone()])?;
        let mixer_program = mixer
            .as_ref()
            .map(|_| mixer::check_program(&score, &source, declaration.end))
            .transpose()?;
        Ok(LiveOrchestraPlan {
            owner,
            assignment_mark,
            target,
            authored: authored.text.clone(),
            authored_name: authored.name.clone(),
            builder,
            writer: None,
            mixer,
            mixer_program,
            source,
            score,
            declaration,
            dependency_declaration,
            metering,
        })
    }

    /// Admit a direct builder or a single dry Generic Mixer voice under
    /// the exact ordinary pass catalog. Neither implies a writer by itself.
    pub fn prepare_writable_live_orchestra(
        &self,
        engine: &EnginePlan,
        metering: bool,
    ) -> Result<LiveOrchestraPlan, CompileError> {
        if self.compilable()?.mixer.enabled {
            if metering {
                return Err(unavailable());
            }
            let writer = mixer::Writer::capture(self, engine)?;
            let plan = self.prepare_orchestra(false, Some(Arc::new(writer)))?;
            // A caller can edit public gate locators on a cloned plan.
            // Compare them with the fresh scheduled catalog before binding
            // any effect entry by its compiled channel ordinal.
            if !plan.matches_live_writer(engine)
                || self.bind_engine_plan(engine.playback.clone())?.controls != engine.controls
            {
                return Err(unavailable());
            }
            return Ok(plan);
        }
        let [control] = engine.controls.as_slice() else {
            return Err(unavailable());
        };
        let voice = self.live_orchestra_owner(false)?;
        let widget = knob_id(&voice, control).ok_or_else(unavailable)?;
        let mut plan = self.prepare_live_orchestra_with(metering)?;
        let [parameter] = plan.score.startup.parameters.as_slice() else {
            return Err(unavailable());
        };
        if control.owner != plan.owner.to_opaque_id()
            || control.manual_locked
            || control.policy != EngineControlPolicy::Continuous
            || control.value != parameter.value
            || control.channel != parameter.compilation_var_name
            || control.parameter_id != parameter.unique_id
            || !plan.uses_control(control)
        {
            return Err(unavailable());
        }
        plan.writer = Some(Arc::new(KnobWriter {
            generation: engine.binding_generation.clone(),
            control: control.clone(),
            widget,
        }));
        if !plan.matches_live_writer(engine) {
            return Err(unavailable());
        }
        Ok(plan)
    }

    fn live_orchestra_owner(&self, mixer: bool) -> Result<LiveVoice<'_>, CompileError> {
        let data = self.compilable()?;
        if data.mixer.enabled != mixer {
            return Err(unavailable());
        }
        if data.assignment.iter().next().is_none() && !data.mixer.enabled {
            // The event collector independently requires exactly this Track,
            // one direct PianoRoll and no other group or layer.
            let voice = data
                .score
                .track_instrument(0, 0)
                .filter(|voice| voice.enabled() && voice.kind == GENERIC)
                .ok_or_else(unavailable)?;
            let layer = data
                .score
                .keyed_groups(&self.identities)
                .next()
                .and_then(|group| group.children().next())
                .ok_or_else(unavailable)?;
            let id = LayerKey::new(&Arc::from(self.document.as_str()), layer.key).to_opaque_id();
            let replacement = self.track_instrument_revision(&id);
            return Ok(LiveVoice {
                owner: LiveOrchestraOwner::Track { id, replacement },
                assignment_mark: None,
                assignment_id: None,
                instrument: voice,
            });
        }
        let mut enabled = data
            .assignment
            .iter()
            .enumerate()
            .filter(|(_, a)| a.enabled);
        let (slot, assignment) = enabled.next().ok_or_else(unavailable)?;
        if enabled.next().is_some()
            || (mixer && assignment.instrument.kind != GENERIC)
            || !assignment.instrument.enabled()
            || !matches!(assignment.instrument.kind, GENERIC | BSB)
        {
            return Err(unavailable());
        }
        self.assignment_voice(slot, assignment)
    }

    fn assignment_voice<'a>(
        &self,
        slot: usize,
        assignment: &'a crate::project::instrument::Assignment,
    ) -> Result<LiveVoice<'a>, CompileError> {
        let key = self
            .identities
            .assignments()
            .get(slot)
            .ok_or_else(unavailable)?;
        let owner = AssignmentKey::new(&Arc::from(self.document.as_str()), *key);
        Ok(LiveVoice {
            owner: LiveOrchestraOwner::Assignment(owner),
            assignment_mark: self.identities.assignment_mark(*key),
            assignment_id: Some(&assignment.id),
            instrument: &assignment.instrument,
        })
    }
}

impl LiveOrchestraPlan {
    pub fn owner(&self) -> &LiveOrchestraOwner {
        &self.owner
    }

    /// Check the selected assignment without compiling its possibly unfinished
    /// body. Replacing a voice can retain both the row key and the numeric ID.
    pub fn matches_assignment(&self, document: &ProjectDocument, assignment: &str) -> bool {
        matches!(&self.owner, LiveOrchestraOwner::Assignment(key) if key.to_opaque_id() == assignment)
            && document
                .live_orchestra_owner(self.has_mixer_writer())
                .is_ok_and(|voice| self.same_assignment(&voice))
    }

    /// Check the fixed authored controls and definitions without compiling
    /// edited code. Workers still validate the complete compiled program.
    pub fn matches_assignment_dependencies(&self, document: &ProjectDocument) -> bool {
        // Compare only the realtime audio header here. Do not compile a
        // partially typed body, or let disk-only options block live Apply.
        let header = |doc: &ProjectDocument| {
            super::audio_header(&doc.compilable()?.properties, super::Profile::Realtime)
        };
        let Ok(startup) = header(&self.score.source) else {
            return false;
        };
        header(document).is_ok_and(|current| current == startup)
            && self
                .mixer
                .as_ref()
                .is_none_or(|writer| writer.matches_layout(document))
            && document
                .live_orchestra_owner(self.has_mixer_writer())
                .is_ok_and(|voice| {
                    self.same_assignment(&voice)
                        && self.writer.as_ref().is_none_or(|writer| {
                            knob_id(&voice, &writer.control).as_ref() == Some(&writer.widget)
                        })
                        && BuilderDependencies::capture(voice.instrument)
                            .is_ok_and(|current| current == self.builder)
                })
    }

    /// A forked document may advance to the same revision with different edits.
    pub fn history_state(&self) -> HistoryState {
        self.score.source.history_state()
    }

    fn same_assignment(&self, voice: &LiveVoice<'_>) -> bool {
        voice.owner == self.owner
            && voice.assignment_mark == self.assignment_mark
            && voice
                .assignment_id
                .is_some_and(|id| id == self.target.to_string())
    }

    pub fn track_owner(&self) -> Option<(&str, u64)> {
        match &self.owner {
            LiveOrchestraOwner::Track { id, replacement } => Some((id, *replacement)),
            LiveOrchestraOwner::Assignment(_) => None,
        }
    }
    pub fn authored_body(&self) -> &str {
        &self.authored
    }
    pub fn target(&self) -> u32 {
        self.target
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn score(&self) -> &ScheduledScore {
        &self.score
    }

    pub fn startup_csd(&self) -> String {
        // Rewrite from the end so the original declaration offsets stay valid.
        let mut csd = self.score.startup.csd_text.clone();
        let route = if let Some(program) = &self.mixer_program {
            program.lower(&mut csd);
            mixer::markers(self.target)
        } else {
            String::new()
        };
        lower_voice(
            &mut csd,
            self.declaration.clone(),
            self.target,
            &self.source,
            route,
        );
        csd
    }

    pub fn has_mixer_writer(&self) -> bool {
        self.mixer.is_some()
    }

    pub fn has_live_writer(&self) -> bool {
        self.writer.is_some() || self.has_mixer_writer()
    }

    /// Recheck even a cloned catalog: its public controls can have changed.
    pub fn matches_live_writer(&self, engine: &EnginePlan) -> bool {
        if let Some(writer) = &self.mixer {
            return writer.matches(engine, &self.score);
        }
        self.writer.as_ref().is_some_and(|writer| {
            engine.is_score_writer()
                && Arc::ptr_eq(&writer.generation, &engine.binding_generation)
                && engine.controls.as_slice() == std::slice::from_ref(&writer.control)
                && engine.matches_document(&self.score.source)
                && engine.matches_shared_startup(
                    &self.score.document,
                    self.score.revision,
                    &self.score.startup,
                )
        })
    }

    fn uses_control(&self, control: &EngineControl) -> bool {
        let Some(builder) = &self.builder else {
            return false;
        };
        let [(key, symbol)] = builder.replacements.as_slice() else {
            return false;
        };
        symbol == &control.channel
            && statements(&self.authored).any(|line| line.contains(&format!("<{key}>")))
            && self
                .source
                .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                .any(|token| token == control.channel)
    }

    /// Keep both generated startup signatures exact, even after a drag to a
    /// value the CSD initializer cannot represent. The installed writer owns
    /// the actual value. Only a detached compilation copy takes the old seed.
    pub fn prepare_replacement(
        &self,
        document: &ProjectDocument,
        metering: bool,
    ) -> Result<Self, CompileError> {
        if self.metering != metering {
            return Err(unavailable());
        }
        if let Some(writer) = &self.mixer {
            if !self.same_assignment(&document.live_orchestra_owner(true)?) {
                return Err(unavailable());
            }
            return writer.prepare(document);
        }
        let Some(writer) = &self.writer else {
            return document.prepare_live_orchestra_with(metering);
        };
        self.prepare_with_knob(document.clone(), writer)
    }

    fn prepare_with_knob(
        &self,
        mut snapshot: ProjectDocument,
        writer: &KnobWriter,
    ) -> Result<Self, CompileError> {
        if !self.matches_assignment_dependencies(&snapshot) {
            return Err(unavailable());
        }
        fn seed(snapshot: &mut ProjectDocument) -> Result<&mut f64, CompileError> {
            let voice = snapshot
                .current
                .as_mut()
                .ok_or_else(unavailable)?
                .assignment
                .iter_mut()
                .find(|a| a.enabled)
                .ok_or_else(unavailable)?;
            let [parameter] = voice.instrument.automation_parameters_mut() else {
                return Err(unavailable());
            };
            Ok(&mut parameter.automation.fixed)
        }
        let authored = std::mem::replace(seed(&mut snapshot)?, writer.control.value);
        let mut candidate = snapshot.prepare_live_orchestra_with(self.metering)?;
        // Later note moves can project onto this source after a deferred edit.
        // Keep the authored knob and parameter together in that projection.
        *seed(&mut snapshot)? = authored;
        candidate.score.source = Arc::new(snapshot);
        if !candidate.uses_control(&writer.control) {
            return Err(unavailable());
        }
        candidate.writer = self.writer.clone();
        Ok(candidate)
    }

    /// Retain the startup body while qualifying a Score edit. This detached
    /// projection has no effect on the authored draft or the live source map.
    pub fn note_move_score(
        &self,
        document: &ProjectDocument,
    ) -> Result<ScheduledScore, CompileError> {
        if !self.same_assignment(&document.live_orchestra_owner(self.has_mixer_writer())?) {
            return Err(unavailable());
        }
        let mut snapshot = document.clone();
        let project = snapshot.current.as_mut().ok_or_else(unavailable)?;
        let current = project
            .assignment
            .iter_mut()
            .find(|a| a.enabled)
            .ok_or_else(unavailable)?;
        let text = std::mem::replace(&mut current.instrument.text, self.authored.clone());
        // Changing only the display name is not a DSP dependency. Keep the
        // original name in the detached engine signature for note moves.
        current.instrument.name.clone_from(&self.authored_name);
        let score = if let Some(writer) = &self.writer {
            self.prepare_with_knob(snapshot, writer)?
        } else {
            self.prepare_replacement(&snapshot, self.metering)?
        };
        self.check_fixed_program(&score)?;
        let mut moved = score.score;
        moved.moved_body = Some(Arc::new(MovedBody {
            owner: self.owner.clone(),
            assignment_mark: self.assignment_mark,
            revision: document.revision(),
            metering: self.metering,
            text,
        }));
        Ok(moved)
    }

    /// Use alongside check_replacement, which independently verifies the
    /// applied events, owner, target and all fixed program dependencies.
    pub fn matches_note_move_body(&self, applied: &ScheduledScore) -> bool {
        applied.moved_body.as_ref().is_some_and(|body| {
            body.revision == applied.revision
                && body.revision == self.score.revision
                && body.owner == self.owner
                && body.assignment_mark == self.assignment_mark
                && body.metering == self.metering
                && body.text == self.authored
        })
    }

    pub fn check_replacement(
        &self,
        candidate: &Self,
        sounding_score: &ScheduledScore,
    ) -> Result<(), CompileError> {
        self.check_fixed_program(candidate)?;
        let score = &candidate.score;
        if score.revision < sounding_score.revision
            || score.events != sounding_score.events
            || score.tempo != sounding_score.tempo
            || score.start_beat != sounding_score.start_beat
            || score.end_beat != sounding_score.end_beat
            || score.bounded != sounding_score.bounded
            || score.tail_seconds != sounding_score.tail_seconds
        {
            return Err(CompileError::new(
                PATH,
                "Live Orchestra requires the same applied Score.",
            ));
        }
        Ok(())
    }

    fn check_fixed_program(&self, candidate: &Self) -> Result<(), CompileError> {
        // A metered startup never compares against an unmetered one.
        let same_writer = match (&self.writer, &candidate.writer) {
            (None, None) => true,
            (Some(left), Some(right)) => Arc::ptr_eq(left, right),
            _ => false,
        };
        let same_mixer = match (&self.mixer, &candidate.mixer) {
            (None, None) => true,
            (Some(left), Some(right)) => Arc::ptr_eq(left, right),
            _ => false,
        };
        if !same_writer
            || !same_mixer
            || self.metering != candidate.metering
            || self.owner != candidate.owner
            || self.assignment_mark != candidate.assignment_mark
            || self.target != candidate.target
            || self.builder != candidate.builder
            || !equal_outside(
                &self.score.startup.csd_text,
                &self.declaration,
                &candidate.score.startup.csd_text,
                &candidate.declaration,
            )
            || !equal_outside(
                &self.score.startup_dependency_signature,
                &self.dependency_declaration,
                &candidate.score.startup_dependency_signature,
                &candidate.dependency_declaration,
            )
        {
            return Err(CompileError::new(
                PATH,
                "Live Orchestra owner or startup dependencies changed. Replay to hear the edit.",
            ));
        }
        Ok(())
    }
}

fn equal_outside(
    left: &str,
    left_block: &Range<usize>,
    right: &str,
    right_block: &Range<usize>,
) -> bool {
    // Text ahead of the program holds the project's title, author and notes,
    // which the engine skips.
    let program = |text: &str| text.find("<CsoundSynthesizer>").unwrap_or(0);
    let (from_left, from_right) = (program(left), program(right));
    from_left <= left_block.start
        && from_right <= right_block.start
        && left[from_left..left_block.start] == right[from_right..right_block.start]
        && left[left_block.end..] == right[right_block.end..]
}

fn voice_block(text: &str, target: u32) -> Result<Range<usize>, CompileError> {
    let declaration = format!("\tinstr {target}\t;");
    let mut matches = text.match_indices(&declaration);
    let (start, _) = matches.next().ok_or_else(unavailable)?;
    if start == 0
        || text.as_bytes()[start - 1] != b'\n'
        || matches.next().is_some()
        || text.contains(MARKER)
    {
        return Err(unavailable());
    }
    let close = "\tendin\n\n";
    let end = text[start..].find(close).ok_or_else(unavailable)? + start + close.len();
    Ok(start..end)
}

fn unavailable() -> CompileError {
    CompileError::new(
        PATH,
        "Live Orchestra requires one eligible numeric GenericInstrument or BlueSynthBuilder with direct output.",
    )
}

fn voice_source(declaration: &str) -> Result<String, CompileError> {
    let (_, body) = declaration.split_once('\n').ok_or_else(unavailable)?;
    let body = body
        .strip_prefix(SHARED_VOICE_PREFIX)
        .and_then(|body| body.strip_suffix("\tendin\n\n"))
        .and_then(|body| body.strip_suffix(SHARED_VOICE_SUFFIX))
        .ok_or_else(unavailable)?;
    let source = statements(body).collect::<Vec<_>>().join("\n");
    // The existing oscillator profile admits deterministic seed writes.
    // Private versions must keep the entire running project's RNG intact.
    if source.is_empty()
        || !source.is_ascii()
        || source
            .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
            .any(reserved_name)
        || source
            .lines()
            .any(|line| line.split_ascii_whitespace().next() == Some("seed") || line.contains('\0'))
    {
        return Err(unavailable());
    }
    Ok(source)
}

// StockOrchestraRevision::lexicalSource checks every identifier, including
// signal names, case-insensitively. Only a-rate locals are authorable in
// this oscillator profile. Keep their exact and prefix exclusions aligned
// with native/blue-engine/src/csound/LiveOrchestraScope.h.
fn reserved_name(token: &str) -> bool {
    let lower = token.to_ascii_lowercase();
    lower.starts_with("blue")
        || lower
            .strip_prefix(['a', 'i', 'k', 'b', 's', 'f', 'w'])
            .is_some_and(|rest| rest.starts_with("blue"))
        || lower.starts_with("arduino")
        || lower.starts_with("ats")
        || matches!(
            lower.as_str(),
            "active"
                | "alwayson"
                | "assert"
                | "assert_false"
                | "assert_true"
                | "assertfalse"
                | "asserttrue"
        )
}

fn lower_voice(
    csd: &mut String,
    declaration: Range<usize>,
    target: u32,
    source: &str,
    route: String,
) {
    csd.replace_range(
        declaration,
        &format!(
            "{MARKER}v1\n{MARKER}source {target} 64 65 {LAST_PRIVATE_ADDRESS}\n{route}instr 64\n{VOICE_START}{source}\n{VOICE_END}endin\n\n",
        ),
    );
}
