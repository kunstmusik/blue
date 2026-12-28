//! Live Mixer playback using Blue Engine's reusable private racks.
//! The startup/processor contracts follow the native LiveMixerHost and the
//! corresponding @blue/data CSD generation (MIT).
mod delay;
mod gain;
mod private_gain;
mod routing;
mod startup;
use super::{BlueData, CompileError, ProjectDocument};
use crate::project::{
    EnginePlan, MixerTap,
    mixer::{Channel, Effect, Entry, Mixer, MixerChannelSlot},
    xml::number,
};
pub use delay::{LiveMixerDelay, LiveMixerStateful};
pub use gain::{LiveMixerGain, LiveMixerGainAutomation};
pub(in crate::project) use routing::Strips;
pub use routing::{
    AutomatedLauncherBinding, DynamicMixerKind, DynamicMixerTarget, LiveMixerRouteSend,
    LiveMixerRouteStrip, LiveMixerRoutingBinding, LiveMixerRoutingCandidate, LiveMixerRoutingGraph,
    LiveMixerRoutingOwners, LiveMixerRoutingStartup, PreparedAutomatedLauncher,
};
pub(super) use routing::{shared_delay_writers, shared_writers};
use std::{fmt::Write, sync::Arc};

/// Opaque identity for comparing private gain projections on one pass.
/// Equal numeric lanes can originate from different authored opcodes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveMixerPrivateGainOwner(private_gain::Owner);

const PATH: &str = "/blueData/mixer";
const COLD_SLOTS: usize = 16;
const MAX_SITES: usize = 512;
/// Logical effect ordinals end where Send tokens begin. Startup ordinals
/// (including disabled gaps) do not consume the reusable installation bank.
pub const MAX_LIVE_MIXER_PROCESSORS: usize = 1024;
const MASTER_BUS: &str = "ga_bluesub_Master";
const COLD_INSTRUMENT_OFFSET: isize = -(COLD_SLOTS as isize + 2);

const BIND: &str = "iMixAttached blueMixerBind\nkMixColdOk = 1\n";
const COMPLETE: &str = "if kMixColdOk == 1 then\nkMixComplete blueMixerEnd\nendif\n";

/// Positions within generated stock text. Port boundaries are recorded by the
/// generator so that a similar comment or authored orchestra cannot match.
#[derive(Clone, Debug)]
pub(super) struct Layout {
    pub(super) requires_send_automation: bool,
    saved_level: Option<Arc<crate::project::EngineControl>>,
    pub(super) launcher: Option<std::sync::Arc<()>>,
    pub(super) uses_score_duration: bool,
    output_channels: u32,
    site_count: usize,
    insertions: [usize; 4],
    header: String,
    master_post: [usize; 2],
    routing: Option<RoutingPositions>,
}

impl Layout {
    pub(super) fn new(
        output_channels: u32,
        site_count: usize,
        master_post: [usize; 2],
        output: usize,
        complete: usize,
        routing: Option<RoutingPositions>,
    ) -> Self {
        Self {
            launcher: None,
            requires_send_automation: false,
            saved_level: None,
            uses_score_duration: false,
            output_channels,
            site_count,
            insertions: [0, 0, output, complete],
            header: String::new(),
            master_post,
            routing,
        }
    }

    pub(super) fn with_header(self, start: usize, header: &str) -> Self {
        let mut layout = self.offset(start + header.len());
        layout.insertions[0] = start;
        layout.header = header.to_owned();
        layout
    }

    pub(super) fn offset(self, bytes: usize) -> Self {
        Self {
            insertions: self.insertions.map(|position| position + bytes),
            master_post: self.master_post.map(|position| position + bytes),
            routing: self.routing.map(|positions| positions.offset(bytes)),
            ..self
        }
    }
}

// An in-process consistency check only, never an authorization boundary.
pub(super) fn source_version(source: &str) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut stamp = DefaultHasher::new();
    stamp.write(source.as_bytes());
    stamp.finish()
}

// Validate the entire generated pass, including the score event, before
// deriving either companion. A reduced retry modifies already prepared
// companions; it does not admit a different stock program.
fn validate_stock(plan: &EnginePlan) -> Result<(), CompileError> {
    if plan.stock_mixer_source.is_none()
        || plan.stock_mixer_source != plan.playback.mixer_source_version()
    {
        return Err(error(
            "Live Mixer definitions no longer match the playback compilation.",
        ));
    }
    Ok(())
}

impl EnginePlan {
    /// Check the prepared Score against the sealed launcher catalog before
    /// exchanging writers. The two passes have separate gate memory, but
    /// their ordered routes, controls and compiled bindings must agree.
    pub fn can_share_mixer_with_launcher(&self, doc: &ProjectDocument, launcher: &Self) -> bool {
        self.is_score_writer()
            && self.matches_document(doc)
            && self.render_start == 0.
            && doc
                .project()
                .is_some_and(|p| p.render_start == 0. && p.render_end == -1.)
            && validate_stock(self).is_ok()
            && self.playback.panner_bindings.is_none()
            && !launcher.requires_send_automation()
            && !doc.project().is_some_and(|p| shared_delay_layout(&p.mixer))
            && launcher.matches_document(doc)
            && launcher.matches_launcher_catalog()
            && launcher
                .shared_mixer
                .as_ref()
                .is_some_and(|catalog| catalog.preserves_score)
            && self
                .playback
                .live_mixer
                .as_ref()
                .is_some_and(|layout| layout.output_channels == 2 && !layout.uses_score_duration)
            && self.controls == launcher.controls
            && self.playback.parameters == launcher.playback.parameters
            && self.playback.meter_binding_map == launcher.playback.meter_binding_map
            && self
                .playback
                .mixer_gate_bindings
                .as_ref()
                .zip(launcher.playback.mixer_gate_bindings.as_ref())
                .is_some_and(|(a, b)| {
                    a.signature == b.signature
                        && a.gates == b.gates
                        && a.commit_channel == b.commit_channel
                        && a.applied_channel == b.applied_channel
                })
    }
}

// The first reduced retry still uses the original plan. Subsequent passes
// use the corresponding reduced plan. Neither may supply arbitrary CSD.
#[derive(Clone, Copy, Debug)]
struct StartupSource {
    original: u64,
    retry: Option<ReducedSource>,
}

#[derive(Clone, Copy, Debug)]
struct ReducedSource {
    stock: u64,
    companion: u64,
}

fn startup_source(
    project: &BlueData,
    plan: &EnginePlan,
    startup: &str,
    strict: bool,
) -> Result<StartupSource, CompileError> {
    let private = project.mixer.master.chains[MixerTap::Post.slot()]
        .iter()
        .find_map(|entry| match entry {
            Entry::Effect(fx) if fx.opcodes.len() != 0 => Some(fx),
            _ => None,
        });
    if private.is_some_and(|fx| !fx.enabled) {
        return Err(error("Live private gain needs an enabled startup effect."));
    }
    // Only ordinary closed effects qualify for a reduced startup.
    let retry = plan
        .playback
        .stubbed
        .as_ref()
        .filter(|_| !strict && private.is_none())
        .and_then(|_| {
            let mut reduced = plan.playback.csd_text.clone();
            plan.stub_closed_effects(&mut reduced);
            if reduced == plan.playback.csd_text {
                return None;
            }
            let mut companion = startup.to_owned();
            plan.stub_closed_effects(&mut companion);
            Some(ReducedSource {
                stock: source_version(&reduced),
                companion: source_version(&companion),
            })
        });
    Ok(StartupSource {
        original: source_version(startup),
        retry,
    })
}

fn valid_sources(plan: &EnginePlan, startup: &str, stamp: StartupSource, controls: bool) -> bool {
    let Some(stock) = plan.playback.mixer_source_version() else {
        return false;
    };
    let stock = match plan.machine_mixer_source {
        Some((admitted, current)) if controls && stock == current => admitted,
        Some(_) => return false,
        None => stock,
    };
    let companion = source_version(startup);
    let original = plan.stock_mixer_source == Some(stock);
    (original && companion == stamp.original)
        || stamp.retry.is_some_and(|retry| {
            companion == retry.companion
                && (original
                    || (stock == retry.stock
                        && plan
                            .playback
                            .stubbed
                            .as_ref()
                            .is_some_and(|stub| stub.applied)))
        })
}

/// PCM DSP regions captured in ordinary render order, tagged with the stable
/// slot in the stored strip order. Excludes the stock output routing writes.
#[derive(Clone, Debug)]
pub(super) struct RoutingPositions {
    pub(super) gate_start: usize,
    pub(super) strips: Vec<StripPositions>,
}

#[derive(Clone, Debug)]
pub(super) struct StripPositions {
    pub(super) slot: usize,
    pub(super) gate: usize,
    // Length of the stock mono pan span after Post, and the stereo
    // alternative using this compilation's parameter names.
    pub(super) mono_pan: Option<(usize, String)>,
    /// Boundaries of Pre, fader, Post, gated strip output and meter taps.
    pub(super) dsp: [usize; 6],
}

impl RoutingPositions {
    pub(super) fn offset(self, bytes: usize) -> Self {
        Self {
            gate_start: self.gate_start + bytes,
            strips: self
                .strips
                .into_iter()
                .map(|strip| StripPositions {
                    dsp: strip.dsp.map(|position| position + bytes),
                    ..strip
                })
                .collect(),
        }
    }
}

/// Companion CSD for a negotiated native session. The original engine plan
/// still holds its stock CSD, control names, meters and score clock.
#[derive(Clone, Debug)]
pub struct LiveMixerStartup {
    pub csd_text: String,
    startup_source: StartupSource,
    private_gain: Option<private_gain::Owner>,
    delay_layout: Option<(u32, u32)>,
    pub site_count: usize,
    pub post_site: usize,
    initial: LiveMixerCandidate,
    pre_owner: Option<String>,
    document: String,
    binding_generation: Arc<()>,
}

impl LiveMixerStartup {
    /// Sample rate and control block size for private delay admission.
    pub fn cold_delay_layout(&self) -> Option<(u32, u32)> {
        self.delay_layout
    }

    pub fn initial(&self) -> &LiveMixerCandidate {
        &self.initial
    }

    /// A processor compiled into Master Pre cannot also occupy a Post slot.
    pub fn master_pre_owner(&self) -> Option<&str> {
        self.pre_owner.as_deref()
    }

    /// This companion belongs to the exact compilation used for the pass.
    pub fn matches_plan(&self, plan: &EnginePlan) -> bool {
        Arc::ptr_eq(&self.binding_generation, &plan.binding_generation)
            && valid_sources(plan, &self.csd_text, self.startup_source, false)
    }
}

/// Desired ordered contents of the qualified Master Post site.
#[derive(Clone, Debug, Default)]
pub struct LiveMixerCandidate {
    pub processors: Vec<LiveMixerProcessor>,
    fixed: Option<Arc<FixedProjection>>,
}

// Keep a private copy of the bounded projection. Public fields are useful
// to editor comparisons but are not authority to install new processors.
#[derive(Debug)]
struct FixedProjection {
    pass: Arc<()>,
    revision: u32,
    processors: Box<[LiveMixerProcessor]>,
    outside_post: Box<[String]>,
}

impl PartialEq for LiveMixerCandidate {
    fn eq(&self, other: &Self) -> bool {
        self.processors == other.processors
    }
}

impl From<Vec<LiveMixerProcessor>> for LiveMixerCandidate {
    fn from(processors: Vec<LiveMixerProcessor>) -> Self {
        Self {
            processors,
            fixed: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveMixerProcessor {
    pub key: String,
    pub enabled: bool,
    pub lanes: [LiveMixerLane; 2],
    /// A compiled writer or a qualified, owner-local cold control.
    /// A bound processor cannot emit a generic cold lane definition.
    pub binding: Option<LiveMixerGain>,
    /// A closed program supplies the complete definition. Stereo lanes must stay neutral.
    pub stateful: Option<LiveMixerStateful>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveMixerLane {
    pub input: LiveMixerInput,
    pub gain: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveMixerInput {
    Left,
    Right,
    Sum,
    LeftMinusRight,
    RightMinusLeft,
}

impl LiveMixerCandidate {
    fn bind_fixed(&mut self, pass: Arc<()>, revision: u32, outside_post: Box<[String]>) {
        self.fixed = Some(Arc::new(FixedProjection {
            pass,
            revision,
            processors: self.processors.clone().into_boxed_slice(),
            outside_post,
        }));
    }

    /// Validate the exact projection before publishing even an empty rack.
    /// A previously refused removal can leave an owner audible off its site.
    pub fn matches_fixed_projection<'a>(
        &self,
        startup: &Self,
        revision: u32,
        mut confirmed: impl Iterator<Item = &'a str>,
    ) -> bool {
        let (Some(proof), Some(initial)) = (&self.fixed, &startup.fixed) else {
            return false;
        };
        Arc::ptr_eq(&proof.pass, &initial.pass)
            && proof.revision == revision
            && self.processors.as_slice() == proof.processors.as_ref()
            && !confirmed.any(|key| proof.outside_post.iter().any(|away| key == away))
    }

    /// A removed processor can leave the rack, but moving the same key to a
    /// site this pass cannot install must not publish just the removal. Check
    /// the acknowledged rack too: a cold insert need not be a startup owner.
    pub fn check_post_placement(&self, doc: &ProjectDocument) -> Result<(), CompileError> {
        for processor in &self.processors {
            match doc.resolve_mixer_entry(&processor.key) {
                Ok((_, at))
                    if at.channel == MixerChannelSlot::Master && at.tap == MixerTap::Post => {}
                Err(crate::project::EditError::MissingMixerEntryTarget) => {}
                _ => {
                    return Err(error(
                        "Replay to move a Master Post effect to another chain.",
                    ));
                }
            }
        }
        Ok(())
    }
}

impl LiveMixerProcessor {
    /// Width of the compiled program, independent of bypass and placement.
    pub fn output_channels(&self) -> u32 {
        self.stateful
            .as_ref()
            .map_or(2, LiveMixerStateful::output_channels)
    }

    /// Enablement is the gate on an owner, not part of its definition.
    pub fn matches_owner(&self, other: &Self) -> bool {
        self.key == other.key
            && self.lanes == other.lanes
            && self.binding == other.binding
            && self.stateful == other.stateful
    }

    /// Authored sample reference and project sample rate, never a file grant.
    /// The host must authorize and stage the sample before installing a reader.
    pub fn sample_request(&self) -> Option<(&str, u32)> {
        if !self.enabled || self.binding.is_some() || self.lanes != LiveMixerGain::lanes() {
            return None;
        }
        self.stateful.as_ref()?.sample_request()
    }

    /// Opcode field and body for the native cold descriptor. The engine owns
    /// the private rack slot and rewrites the input/output bus aliases.
    pub fn cold_definition(&self) -> Option<(String, String)> {
        if self.binding.is_some() {
            return None;
        }
        let mut source = String::from(";@blue-live-mixer-instr-v1\n;@blue-live-mixer-body\n");
        if let Some(program) = &self.stateful {
            if self.lanes != LiveMixerGain::lanes() {
                return None;
            }
            let name = program.emit_cold(&mut source)?;
            return Some((name.into(), source));
        }
        self.emit(
            &mut source,
            ["gaBlueMixerColdIn1", "gaBlueMixerColdIn2"],
            ["gaBlueMixerColdOut1", "gaBlueMixerColdOut2"],
        );
        Some(("blueRustMixerLane".into(), source))
    }

    fn emit(&self, out: &mut String, inputs: [&str; 2], outputs: [&str; 2]) {
        for (lane, output) in self.lanes.iter().zip(outputs) {
            let [left, right] = inputs;
            let input = match lane.input {
                LiveMixerInput::Left => left,
                LiveMixerInput::Right => right,
                LiveMixerInput::Sum => &format!("({left} + {right})"),
                LiveMixerInput::LeftMinusRight => &format!("({left} - {right})"),
                LiveMixerInput::RightMinusLeft => &format!("({right} - {left})"),
            };
            writeln!(out, "{output} = {input} * {}", number(lane.gain)).unwrap();
        }
    }
}

impl ProjectDocument {
    fn effects_outside_post(&self, project: &BlueData) -> Box<[String]> {
        // A projected removal may have been refused. Preserve the distinction
        // between deletion and relocation until the host checks actual owners.
        let mut outside_post = Vec::new();
        for (slot, channel) in project.mixer.channels() {
            for tap in [MixerTap::Pre, MixerTap::Post] {
                if slot == MixerChannelSlot::Master && tap == MixerTap::Post {
                    continue;
                }
                let keys = self.identities.mixer_entry_keys(slot, tap);
                for (entry, key) in channel.chains[tap.slot()].iter().zip(keys) {
                    if matches!(entry, Entry::Effect(_)) {
                        outside_post.push(self.mixer_entry_id(*key));
                    }
                }
            }
        }
        outside_post.into_boxed_slice()
    }

    /// Derive an alternate CSD from this exact ordinary Playback compile pass.
    /// No score hosts are called again and the stock plan stays available.
    pub fn prepare_live_mixer_startup(
        &self,
        plan: &EnginePlan,
    ) -> Result<LiveMixerStartup, CompileError> {
        self.prepare_mixer_fallback(plan, false)
    }

    /// Fixed fallback for the initially empty panned routing profile.
    /// The host must admit the same ordinary panner writers on both paths.
    pub fn prepare_dynamic_mixer_fallback(
        &self,
        plan: &EnginePlan,
    ) -> Result<LiveMixerStartup, CompileError> {
        self.prepare_mixer_fallback(plan, true)
    }

    fn prepare_mixer_fallback(
        &self,
        plan: &EnginePlan,
        panned: bool,
    ) -> Result<LiveMixerStartup, CompileError> {
        let project = self.compilable()?;
        if !plan.is_score_writer() {
            return Err(error(
                "A shared launcher cannot start an ordinary Mixer rack.",
            ));
        }
        if project.mixer.panning != panned {
            return Err(error("Mixer panning does not match this playback profile."));
        }
        if !plan.matches_document(self) {
            return Err(error("Stale Mixer playback compilation."));
        }
        validate_sample_rate(project)?;
        let playback = &plan.playback;
        let layout = playback.live_mixer.as_ref().filter(|layout| startup_site_count(&project.mixer, layout.output_channels).is_some()).ok_or_else(|| {
            error("Live inserts need a compatible stereo Mixer. Start with empty chains when panning is enabled. Otherwise use only Sends outside Master and at most one manual Master Pre gain.")
        })?;
        if uses_reserved_names(&playback.csd_text) {
            return Err(error("Playback already uses reserved Blue Mixer names."));
        }
        // The desktop prepares this fixed-rack fallback before negotiating
        // routing. Keep its stock Pre writes only for qualified Pre projects.
        if project
            .mixer
            .sources
            .iter()
            .any(|source| !source.chains[MixerTap::Pre.slot()].is_empty())
        {
            routing::authored_graph(&project.mixer, true)?;
        }
        validate_send_profile(self, &project.mixer)?;
        let pre_owner = self.master_pre_owner(&project.mixer, plan)?;
        let mut initial = self.startup_post_chain(project, 2)?;
        initial.bind_fixed(Arc::new(()), self.revision, Box::default());
        let post_site = layout.site_count - 1;
        validate_stock(plan)?;
        let csd_text = build_startup(plan, layout, post_site, &initial, pre_owner.is_some())
            .ok_or_else(|| error("Playback Mixer layout no longer matches its CSD."))?;
        let delay_layout = delay::startup_layout(project, plan);
        Ok(LiveMixerStartup {
            delay_layout,
            private_gain: private_gain::owner(self, project)?,
            startup_source: startup_source(
                project,
                plan,
                &csd_text,
                initial.has_delay() || delay_layout.is_some(),
            )?,
            csd_text,
            site_count: layout.site_count,
            post_site,
            initial,
            pre_owner,
            document: self.document.clone(),
            binding_generation: plan.binding_generation.clone(),
        })
    }

    /// Qualify the complete ordered Master Post chain. It alone occupies the
    /// insert site; control, code and level edits elsewhere don't change it.
    pub fn live_mixer_candidate(
        &self,
        startup: &LiveMixerStartup,
    ) -> Result<LiveMixerCandidate, CompileError> {
        let project = self.compilable()?;
        if self.document != startup.document {
            return Err(error(
                "Project dependencies changed since live Mixer startup. Replay to apply this edit.",
            ));
        }
        startup.initial.check_post_placement(self)?;
        let mut candidate = self.qualified_post_chain(project, startup.private_gain.as_ref())?;
        if candidate
            .processors
            .iter()
            .any(|p| Some(&p.key) == startup.pre_owner.as_ref())
        {
            return Err(error(
                "Master Pre already owns this effect. Replay to change taps.",
            ));
        }
        if !candidate.matches_delay_layout(startup.delay_layout)
            || !candidate.preserves_stateful_owners(&startup.initial)
        {
            return Err(error(
                "Live delay dependencies or a surviving processor changed. Replay to hear this edit.",
            ));
        }
        if !candidate.retains_writers(&startup.initial) {
            return Err(error(
                "Live Mixer gain bindings changed. Replay to hear this chain.",
            ));
        }
        let Some(binding) = &startup.initial.fixed else {
            return Err(error("Missing live Mixer playback binding."));
        };
        candidate.bind_fixed(
            binding.pass.clone(),
            self.revision,
            self.effects_outside_post(project),
        );
        Ok(candidate)
    }

    /// The Master Post chain as the fixed Mixer's rack would take it now.
    pub fn live_master_rack(&self) -> Result<LiveMixerCandidate, CompileError> {
        self.master_post_chain(self.compilable()?)
    }

    // The fixed companion preserves the stock call, gate and fader verbatim.
    // Only qualify the writer. Never allocate another processor for it.
    fn master_pre_owner(
        &self,
        mixer: &Mixer,
        plan: &EnginePlan,
    ) -> Result<Option<String>, CompileError> {
        let tap = MixerTap::Pre;
        let chain = &mixer.master.chains[tap.slot()];
        if chain.is_empty() {
            return Ok(None);
        }
        let keys = self
            .identities
            .mixer_entry_keys(MixerChannelSlot::Master, tap);
        let ([Entry::Effect(fx)], [key]) = (chain.as_slice(), keys) else {
            return Err(error("Master Pre requires one stereo gain."));
        };
        let owner = self.mixer_entry_id(*key);
        let writer = stereo_lanes(fx)
            .and_then(|(_, gain)| gain)
            .is_some_and(|gain| gain.channel(plan, &owner).is_some());
        let gate = plan.playback.mixer_gate_bindings.as_ref().is_some_and(|bank| {
            let mut gates = bank.gates.iter().enumerate().filter(|(_, gate)| {
                let at = &gate.locator;
                at.route == "effect" && at.channel_kind == "master" && at.chain_kind == Some("pre")
            });
            matches!(gates.next(), Some((index, gate)) if gate.ordinal == index && gate.initial == 1 && gate.locator.chain_index == Some(0))
                && gates.next().is_none()
        });
        if !fx.enabled || !writer || !gate {
            return Err(error(
                "Master Pre needs an enabled manual stereo gain with its compiled writer and gate.",
            ));
        }
        Ok(Some(owner))
    }

    fn startup_post_chain(
        &self,
        project: &BlueData,
        width: u32,
    ) -> Result<LiveMixerCandidate, CompileError> {
        // Initially bypassed entries have no warm owner. Later bypasses
        // keep that owner alive and only change the native gate token.
        let chain = self.post_chain_for_width(project, width)?;
        if chain.has_delay() && chain.processors.iter().any(|p| !p.enabled) {
            return Err(error(if width == 4 {
                "Four-channel routing requires all startup gains enabled."
            } else {
                "Live delay chains need all startup effects enabled."
            }));
        }
        Ok(chain)
    }

    fn qualified_post_chain(
        &self,
        project: &BlueData,
        startup: Option<&private_gain::Owner>,
    ) -> Result<LiveMixerCandidate, CompileError> {
        let chain = self.master_post_chain(project)?;
        if let Some(owner) = private_gain::owner(self, project)?
            && Some(&owner) != startup
        {
            return Err(error(
                "The private gain owner changed. Replay to hear this effect.",
            ));
        }
        Ok(chain)
    }

    fn master_post_chain(&self, project: &BlueData) -> Result<LiveMixerCandidate, CompileError> {
        self.post_chain_for_width(project, 2)
    }

    fn post_chain_for_width(
        &self,
        project: &BlueData,
        width: u32,
    ) -> Result<LiveMixerCandidate, CompileError> {
        let mixer = &project.mixer;
        let tap = MixerTap::Post;
        let chain = &mixer.master.chains[tap.slot()];
        if chain.len() > MAX_LIVE_MIXER_PROCESSORS {
            return Err(error(format!(
                "Live Master Post supports up to {MAX_LIVE_MIXER_PROCESSORS} processors. Replay to hear this chain."
            )));
        }
        let keys = self
            .identities
            .mixer_entry_keys(MixerChannelSlot::Master, tap);
        if chain.len() != keys.len() {
            return Err(error("Live Mixer chain identities are unavailable."));
        }
        let processors: Vec<_> = chain.iter().zip(keys).map(|(entry, key)| {
            let Entry::Effect(fx) = entry else {
                return Err(error("Live Master Post supports effects only."));
            };
            let stateful = match width {
                2 => LiveMixerDelay::qualify(project, fx),
                4 => Some(LiveMixerStateful::four_channel_gain(project, fx)
                    .ok_or_else(|| error(FOUR_CHANNEL_GAIN_REQUIRED))?),
                _ => return Err(error("Unsupported Mixer processor width.")),
            };
            let (lanes, binding) = if stateful.is_some() {
                (LiveMixerGain::lanes(), None)
            } else {
                stereo_lanes(fx).or_else(|| private_gain::lanes(project, fx).map(|lanes| (lanes, None))).ok_or_else(|| {
                    error(format!(
                        "{} is outside the supported live stereo lane format. Replay to hear this effect.",
                        fx.name
                    ))
                })?
            };
            Ok(LiveMixerProcessor {
                stateful,
                key: self.mixer_entry_id(*key),
                enabled: fx.enabled,
                lanes,
                binding,
            })
        }).collect::<Result<_, _>>()?;
        let chain = LiveMixerCandidate::from(processors);
        if chain.has_delay() && !delay::independent_sources(project) {
            return Err(error(
                "Live Mixer processing requires independent instrument and effect definitions. Replay to hear this edit.",
            ));
        }
        Ok(chain)
    }
}

// A separate shared companion retains exactly one Subchannel Pre processor.
// Here we only qualify positions. Admission also authenticates the effect
// definition, actual generated UDO, bus, and persistent owner.
pub(super) fn shared_delay_layout(mixer: &Mixer) -> bool {
    let [sub] = mixer.subs.as_slice() else {
        return false;
    };
    if !(1..=2).contains(&mixer.sources.len())
        || !mixer.enabled
        || mixer.panning
        || mixer
            .channels()
            .any(|(_, ch)| ch.output != "Master" || ch.automation.iter().any(|p| p.enabled))
        || !mixer.master.chains.iter().all(Vec::is_empty)
        || !matches!(
            sub.chains[MixerTap::Pre.slot()].as_slice(),
            [Entry::Effect(_)]
        )
        || !sub.chains[MixerTap::Post.slot()].is_empty()
        || mixer
            .sources
            .iter()
            .any(|s| !s.chains[MixerTap::Pre.slot()].is_empty())
    {
        return false;
    }
    let mut post = mixer
        .sources
        .iter()
        .flat_map(|s| &s.chains[MixerTap::Post.slot()]);
    matches!(post.next(), Some(Entry::Send(send)) if send.enabled && !send.automation.enabled && send.target == sub.name)
        && post.next().is_none()
}

// Every manual Send has its own token in stored strip and Pre/Post
// order, independent of the order in which its owning strip runs.
pub(super) fn shared_manual_layout(mixer: &Mixer) -> bool {
    shared_layout(mixer, None, None)
}

fn shared_strip_capacity(mixer: &Mixer) -> bool {
    // Pre and Post each reserve a site, including on Master.
    !mixer.sources.is_empty() && mixer.sources.len() + mixer.subs.len() < MAX_SITES / 2
}

fn shared_layout(mixer: &Mixer, attached: Option<&[String]>, saved_level: Option<&str>) -> bool {
    if !shared_strip_capacity(mixer)
        || !mixer.enabled
        // The launcher retains its compiled stereo matrices. Only an empty
        // rack can add native Balance strips after these fixed writers.
        || (mixer.panning && !bare_panned_mixer(mixer))
        || mixer.master.output != "Master"
        || mixer.master.chains.iter().any(|chain| !chain.is_empty())
        || mixer.channels().any(|(slot, channel)| {
            channel.automation.iter().enumerate().any(|(index, lane)| {
                lane.enabled
                    && !(slot == MixerChannelSlot::Submix(0)
                        && index == crate::project::mixer::LEVEL_INDEX
                        && saved_level == Some(channel.ids[index].as_str()))
            })
        })
    {
        return false;
    }
    // Walk the stock DSP schedule backwards. Even a disabled Send must
    // target an already proven downstream bus. Stock may recover from a
    // bypassed cycle, but a live switch must never close a feedback loop.
    let mut downstream = std::collections::HashSet::new();
    let mut remaining = usize::from(routing::SEND_OFFSET);
    for index in mixer.render_sub_slots().into_iter().rev() {
        let sub = &mixer.subs[index];
        if sub.name == "Master"
            || attached.is_some() && sub.chains.iter().any(|chain| !chain.is_empty())
            || !shared_routes(sub, &downstream, &mut remaining, None)
            || !downstream.insert(sub.name.as_str())
        {
            return false;
        }
    }
    mixer
        .sources
        .iter()
        .all(|source| shared_routes(source, &downstream, &mut remaining, attached))
}

fn shared_routes(
    channel: &Channel,
    downstream: &std::collections::HashSet<&str>,
    remaining: &mut usize,
    attached: Option<&[String]>,
) -> bool {
    if channel.output != "Master" && !downstream.contains(channel.output.as_str()) {
        return false;
    }
    for entry in channel.chains.iter().flatten() {
        let Entry::Send(send) = entry else {
            return false;
        };
        if *remaining == 0
            || !downstream.contains(send.target.as_str())
            || send.automation.enabled && !attached.is_some_and(|ids| ids.contains(&send.id))
        {
            return false;
        }
        *remaining -= 1;
    }
    true
}

fn bare_panned_mixer(mixer: &Mixer) -> bool {
    mixer.subs.is_empty()
        && mixer.channels().all(|(_, channel)| {
            channel.chains.iter().all(Vec::is_empty)
                && channel.automation.iter().all(|lane| !lane.enabled)
        })
}

const FOUR_CHANNEL_GAIN_REQUIRED: &str = "Keep fixed four-channel routing and use only Master Post effects with 4 inputs and 4 outputs. Assign each aout1 through aout4 once from its matching input, optionally multiplied by a literal gain between -16 and 16. Replay for other layouts.";

// Ordinary Score only. Capture the stock spans without admitting processors.
// Startup and subsequent edits qualify every Master Post entry separately.
pub(super) fn four_channel_sites(mixer: &Mixer, count: u32) -> Option<usize> {
    let sites = 2 * (mixer.sources.len() + mixer.subs.len() + 1);
    (count == 4
        && sites <= MAX_SITES
        && mixer.enabled
        && !mixer.panning
        && !mixer.subs.is_empty()
        && mixer.channels().all(|(slot, channel)| {
            channel.chains[MixerTap::Pre.slot()].is_empty()
                && (slot == MixerChannelSlot::Master
                    || channel.chains[MixerTap::Post.slot()].is_empty())
                && channel.automation.iter().all(|lane| !lane.enabled)
        }))
    .then_some(sites)
}

// Verify definitions and ordinals against the compiler's own effect section
// before it is combined with authored orchestra text. The gain parser also
// rejects changed bodies during live edits, which skip stock compilation.
pub(super) fn four_channel_definitions(mixer: &Mixer, definitions: &str) -> bool {
    let mut lines = definitions.lines();
    for (id, entry) in mixer.master.chains[MixerTap::Post.slot()]
        .iter()
        .enumerate()
    {
        let Entry::Effect(fx) = entry else {
            return false;
        };
        let Some(header) = lines.next() else {
            return false;
        };
        if header.split_once(" ; ").map_or(header, |(head, _)| head)
            != format!("opcode blueEffect{id}(ain1, ain2, ain3, ain4):(a,a,a,a)")
        {
            return false;
        }
        for raw in fx.code.split('\n') {
            let Some(line) = lines.next() else {
                return false;
            };
            let raw = raw.strip_suffix('\r').unwrap_or(raw);
            if raw.contains('\r') || line.trim_start() != raw.trim_start() {
                return false;
            }
        }
        if !lines
            .by_ref()
            .take(4)
            .eq(["", "", "    xout\taout1,aout2,aout3,aout4", "endop"])
        {
            return false;
        }
    }
    lines.next().is_none()
}

pub(super) fn startup_site_count(mixer: &Mixer, count: u32) -> Option<usize> {
    let count_channels = mixer.sources.len() + mixer.subs.len() + 1;
    let sites = count_channels * 2;
    (count == 2
        && mixer.enabled
        && (!mixer.panning || bare_panned_mixer(mixer))
        && sites <= MAX_SITES
        && mixer
            .channels()
            .all(|(slot, channel)| fixed_taps(slot, channel)))
    .then_some(sites)
}

// Keep strip spans for the ordered Score companion without widening
// admission to either legacy path. The full walk authenticates each entry.
pub(super) fn ordered_site_count(mixer: &Mixer, count: u32) -> Option<usize> {
    let sites = 2 * (mixer.sources.len() + mixer.subs.len() + 1);
    (count == 2
        && mixer.enabled
        && !mixer.panning
        && sites <= MAX_SITES
        && (mixer.channels().any(|(_, c)| {
            c.chains
                .iter()
                .flatten()
                .any(|e| matches!(e, Entry::Effect(_)))
        }) || ordered_subchannel_sends(mixer)))
    .then_some(sites)
}

const MAX_SOURCE_PRE_SENDS: usize = 2;

// A Subchannel can feed another before its own fader. The ordered
// companion walks these sites even when there are no processors. Keep
// fixed admission unchanged and let the graph check gates and feedback.
fn ordered_subchannel_sends(mixer: &Mixer) -> bool {
    let pre = MixerTap::Pre.slot();
    mixer.subs.iter().any(|c| !c.chains[pre].is_empty())
        && mixer.channels().all(|(slot, c)| {
            let max = match slot {
                MixerChannelSlot::Source(_) => MAX_SOURCE_PRE_SENDS,
                MixerChannelSlot::Submix(_) => 1,
                MixerChannelSlot::Master => 0,
            };
            c.chains[pre].len() <= max
                && c.chains
                    .iter()
                    .flatten()
                    .all(|e| matches!(e, Entry::Send(s) if !s.automation.enabled))
        })
}

// Source Pre Sends share a site. Routing checks automation separately.
fn fixed_taps(slot: MixerChannelSlot, channel: &Channel) -> bool {
    let pre = &channel.chains[MixerTap::Pre.slot()];
    if slot == MixerChannelSlot::Master {
        return matches!(pre.as_slice(), [] | [Entry::Effect(_)]);
    }
    (pre.is_empty()
        || (matches!(slot, MixerChannelSlot::Source(_)) && pre.len() <= MAX_SOURCE_PRE_SENDS))
        && channel
            .chains
            .iter()
            .flatten()
            .all(|entry| matches!(entry, Entry::Send(_)))
}

fn validate_send_profile(doc: &ProjectDocument, mixer: &Mixer) -> Result<(), CompileError> {
    let has_send = mixer.sources.iter().chain(&mixer.subs).any(|channel| {
        channel
            .chains
            .iter()
            .flatten()
            .any(|entry| matches!(entry, Entry::Send(_)))
    });
    if has_send
        && doc
            .automation_parameters()
            .iter()
            .any(|parameter| parameter.kind != "mixer" && parameter.eligible && parameter.live)
    {
        // Send candidates authenticate project dependencies against their
        // startup. An independent instrument control edit changes that image.
        return Err(error(
            "This combination of instrument controls and Sends uses ordinary Mixer playback.",
        ));
    }
    Ok(())
}

fn validate_sample_rate(project: &BlueData) -> Result<(), CompileError> {
    if project
        .properties
        .sample_rate
        .trim()
        .parse::<f64>()
        .is_ok_and(|rate| (1_000.0..=1_000_000.0).contains(&rate) && rate.fract() == 0.0)
    {
        Ok(())
    } else {
        Err(error(
            "Live Mixer requires a whole sample rate between 1000 and 1000000 Hz.",
        ))
    }
}

fn error(message: impl Into<String>) -> CompileError {
    CompileError::new(PATH, message)
}

fn stereo_lanes(fx: &Effect) -> Option<([LiveMixerLane; 2], Option<LiveMixerGain>)> {
    if fx.inputs != 2
        || fx.outputs != 2
        || fx.opcodes.len() != 0
        || fx.interface.requires_string_channels()
    {
        return None;
    }
    if !fx.parameters.is_empty() {
        return Some((LiveMixerGain::lanes(), Some(LiveMixerGain::qualify(fx)?)));
    }
    let mut lanes = [None; 2];
    for line in fx.code.lines() {
        let line = line.split(';').next()?.trim();
        if line.is_empty() {
            continue;
        }
        let (output, expression) = line.split_once('=')?;
        let output = match output.trim() {
            "aout1" => 0,
            "aout2" => 1,
            _ => return None,
        };
        let expression = expression.trim();
        let (input, gain) =
            if let Some(input) = stereo_input(expression).or_else(|| stereo_pair(expression)) {
                (input, 1.0)
            } else {
                let (left, right) = expression.split_once('*')?;
                let (left, right) = (left.trim(), right.trim());
                let (input, literal) = if let Some(input) = stereo_input(left) {
                    (input, right)
                } else {
                    (stereo_input(right)?, left)
                };
                let gain = literal
                    .parse::<f64>()
                    .ok()
                    .filter(|gain| gain.is_finite())?;
                (input, gain)
            };
        if lanes[output]
            .replace(LiveMixerLane { input, gain })
            .is_some()
        {
            return None;
        }
    }
    Some(([lanes[0]?, lanes[1]?], None))
}

// Only group a sum or difference before scaling if the authored
// parentheses do so. For example, ain1 + ain2 * 0.5 is not a mono fold.
fn stereo_pair(value: &str) -> Option<LiveMixerInput> {
    for (op, sum) in [('+', true), ('-', false)] {
        if let Some((a, b)) = value.split_once(op) {
            return match (a.trim(), b.trim(), sum) {
                ("ain1", "ain2", true) | ("ain2", "ain1", true) => Some(LiveMixerInput::Sum),
                ("ain1", "ain2", false) => Some(LiveMixerInput::LeftMinusRight),
                ("ain2", "ain1", false) => Some(LiveMixerInput::RightMinusLeft),
                _ => None,
            };
        }
    }
    None
}

fn stereo_input(value: &str) -> Option<LiveMixerInput> {
    match value {
        "ain1" => Some(LiveMixerInput::Left),
        "ain2" => Some(LiveMixerInput::Right),
        _ => stereo_pair(value.strip_prefix('(')?.strip_suffix(')')?),
    }
}

fn uses_reserved_names(csd: &str) -> bool {
    csd.contains(";@blue-live-mixer-")
        || csd.contains("blueMixerRoute")
        || csd.contains("blueMixerCold")
        || csd.contains("gaBlueMixerCold")
}

fn build_startup(
    plan: &EnginePlan,
    layout: &Layout,
    post_site: usize,
    initial: &LiveMixerCandidate,
    has_pre: bool,
) -> Option<String> {
    let stock = &plan.playback.csd_text;
    let [bank, bind, output_bus, complete] = layout.insertions;
    let [post_start, post_end] = layout.master_post;
    let header = stock.get(bank..bind)?;
    if header.is_empty() || header != layout.header {
        return None;
    }
    let mut output = String::with_capacity(stock.len() + 20_000);
    output.push_str(stock.get(..bank)?);
    let mut rows = vec![Vec::new(); layout.site_count];
    rows[post_site].extend(initial_owners(initial).map(|(slot, _)| slot as u16));
    emit_bank(&mut output, &rows, layout.output_channels);
    startup::definitions(&mut output, initial, plan)?;
    output.push_str(header);
    initial.emit_bind(&mut output, plan, has_pre)?;
    output.push_str("kBlueSmoothTopology blueMixerTopologyChanged\n");
    output.push_str(stock.get(bind..post_start)?);
    emit_post(&mut output, post_site, initial, 2);
    output.push_str(stock.get(post_end..output_bus)?);
    smooth_master(&mut output, MASTER_BUS, layout.output_channels);
    output.push_str(stock.get(output_bus..complete)?);
    output.push_str(COMPLETE);
    output.push_str(stock.get(complete..)?);
    Some(output)
}

fn initial_owners(
    initial: &LiveMixerCandidate,
) -> impl Iterator<Item = (usize, &LiveMixerProcessor)> {
    initial
        .processors
        .iter()
        .enumerate()
        .filter(|(_, processor)| processor.enabled)
}

fn emit_bank(out: &mut String, rows: &[Vec<u16>], output_channels: u32) {
    out.push_str(
        ";@blue-live-mixer-v1\n;@blue-live-mixer-cold-bank-v1\n;@blue-live-mixer-instr-v1\n",
    );
    for row in rows {
        out.push_str(";@blue-live-mixer-site");
        for token in row {
            write!(out, " {token}").unwrap();
        }
        out.push('\n');
    }
    for slot in 0..COLD_SLOTS {
        writeln!(
            out,
            "blueMixerCold{slot}@global:Opcode = create(opcoderef(\"abs\"))"
        )
        .unwrap();
        for direction in ["In", "Out"] {
            for channel in 1..=output_channels {
                writeln!(out, "gaBlueMixerCold{direction}{channel}_{slot} init 0").unwrap();
            }
        }
        writeln!(
            out,
            "instr +blueMixerColdRunner{slot}\nendin\n\
            blueMixerColdDef{slot}:InstrDef init nstrnum(\"blueMixerColdRunner{slot}\")\n\
            blueMixerColdInstr{slot}@global:Instr = create(blueMixerColdDef{slot})\n\
            iBlueMixerColdReady{slot} init blueMixerColdInstr{slot}\n\
            instr +blueMixerColdCleanup{slot}\n\
            xtratim 0\n\
            delete blueMixerColdInstr{slot}\n\
            blueMixerColdReleased {slot}\n\
            endin"
        )
        .unwrap();
    }
}

fn emit_post(out: &mut String, site: usize, initial: &LiveMixerCandidate, width: u32) {
    writeln!(
        out,
        "kMixCount blueMixerCount {site}\n\
        kMixOrdinal = 0\n\
        while kMixOrdinal < kMixCount do\n\
        kMixEntry, kMixMode, kMixElapsed, kMixHeldGain blueMixerEntry {site}, kMixOrdinal"
    )
    .unwrap();
    out.push_str("kMixColdStatus = 0\n");
    let branch = if initial_owners(initial).next().is_some() {
        startup::dispatch(out, "kMixEntry", "kMixMode", MASTER_BUS, width);
        "elseif"
    } else {
        "if"
    };
    emit_cold_mix(out, branch, MASTER_BUS, width);
    out.push_str("kMixOrdinal += 1\nod\n");
}

// Keep the original inline Master Post path. The opt-in companion uses
// one additional opcode definition for every other site, including new
// Subchannels. Processor state stays on the global Instr, not the caller.
fn emit_cold_opcode(out: &mut String) {
    out.push_str(
        "opcode blueMixerColdApply, aak, aakkkk\n\
        aMixIn1, aMixIn2, kMixEntry, kMixMode, kMixElapsed, kMixHeldGain xin\n\
        aMixBus_0 = aMixIn1\n\
        aMixBus_1 = aMixIn2\n\
        kMixColdStatus = 0\n\
        kMixColdOk = 1\n",
    );
    emit_cold_mix(out, "if", "aMixBus", 2);
    out.push_str("xout aMixBus_0, aMixBus_1, kMixColdOk\nendop\n");
}

fn emit_cold_mix(out: &mut String, branch: &str, bus: &str, width: u32) {
    let last = COLD_INSTRUMENT_OFFSET - COLD_SLOTS as isize + 1;
    writeln!(
        out,
        "{branch} kMixEntry <= {COLD_INSTRUMENT_OFFSET} && kMixEntry >= {last} then\n\
        kMixColdSlot = {COLD_INSTRUMENT_OFFSET} - kMixEntry"
    )
    .unwrap();
    for slot in 0..COLD_SLOTS {
        let branch = if slot == 0 { "if" } else { "elseif" };
        writeln!(out, "{branch} kMixColdSlot == {slot} then").unwrap();
        for lane in 0..width {
            writeln!(out, "gaBlueMixerColdIn{}_{slot} = {bus}_{lane}", lane + 1).unwrap();
        }
        writeln!(out, "kMixColdStatus perf blueMixerColdInstr{slot}").unwrap();
        for signal in 1..=width {
            writeln!(out, "aMixWet{signal} = gaBlueMixerColdOut{signal}_{slot}").unwrap();
        }
    }
    // The engine returns -1 for a drained entry still in the current render row.
    out.push_str(
        "endif\n\
        elseif kMixEntry != -1 then\n\
        kMixColdStatus = -1\n\
        endif\n\
        if kMixColdStatus != 0 then\n\
        kMixColdOk = 0\n\
        elseif kMixEntry != -1 then\n\
        if kMixMode == 0 then\n",
    );
    for lane in 0..width {
        writeln!(out, "{bus}_{lane} = aMixWet{}", lane + 1).unwrap();
    }
    out.push_str("else\naMixGain blueMixerGain kMixMode, kMixElapsed, kMixHeldGain\n");
    for lane in 0..width {
        writeln!(
            out,
            "{bus}_{lane} += (aMixWet{} - {bus}_{lane}) * aMixGain",
            lane + 1
        )
        .unwrap();
    }
    out.push_str("endif\nendif\n");
}

fn smooth_master(out: &mut String, bus: &str, output_channels: u32) {
    // The engine marks an adopted topology change once. Cross the output to
    // the newly processed signal over ten milliseconds using the last sample.
    out.push_str(
        "iBlueRouteRampLast = max(1, round(sr * 0.010) - 1)\n\
        kBlueRouteRampAge init iBlueRouteRampLast\n\
        aBlueRouteRampPhase phasor sr / ksmps\n",
    );
    for lane in 0..output_channels {
        writeln!(
            out,
            "kBlueRouteLast{lane} init 0\nkBlueRouteOffset{lane} init 0"
        )
        .unwrap();
    }
    out.push_str("if kBlueSmoothTopology == 1 then\nkBlueRouteRampAge = 0\n");
    for lane in 0..output_channels {
        writeln!(
            out,
            "kBlueRouteOffset{lane} = kBlueRouteLast{lane} - {bus}_{lane}[0]"
        )
        .unwrap();
    }
    out.push_str(
        "endif\n\
        if kBlueRouteRampAge < iBlueRouteRampLast then\n\
        aBlueRouteRampIndex = int(aBlueRouteRampPhase * ksmps + 0.5) % ksmps\n\
        aBlueRouteRamp = limit((iBlueRouteRampLast - kBlueRouteRampAge - aBlueRouteRampIndex) / iBlueRouteRampLast, 0, 1)\n",
    );
    for lane in 0..output_channels {
        writeln!(
            out,
            "{bus}_{lane} += kBlueRouteOffset{lane} * aBlueRouteRamp"
        )
        .unwrap();
    }
    out.push_str("kBlueRouteRampAge += ksmps\nendif\n");
    for lane in 0..output_channels {
        writeln!(out, "kBlueRouteLast{lane} = {bus}_{lane}[ksmps - 1]").unwrap();
    }
}
