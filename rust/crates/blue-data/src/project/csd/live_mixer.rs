//! Fixed stereo Mixer playback using Blue Engine's reusable private racks.
//! The startup/processor contracts follow the native LiveMixerHost and the
//! corresponding @blue/data CSD generation (MIT).
mod routing;
use super::{BlueData, CompileError, ProjectDocument};
use crate::project::{
    EnginePlan, MixerTap,
    mixer::{Effect, Entry, Mixer, MixerChannelSlot},
    xml::number,
};
pub use routing::{
    LiveMixerRouteStrip, LiveMixerRoutingBinding, LiveMixerRoutingCandidate, LiveMixerRoutingGraph,
    LiveMixerRoutingStartup,
};
use std::{fmt::Write, sync::Arc};

const PATH: &str = "/blueData/mixer";
const COLD_SLOTS: usize = 16;
const MAX_SITES: usize = 512;
const COLD_INSTRUMENT_OFFSET: isize = -(COLD_SLOTS as isize + 2);

const BIND: &str = "iMixAttached blueMixerBind\nkMixColdOk = 1\n";
const COMPLETE: &str = "if kMixColdOk == 1 then\nkMixComplete blueMixerEnd\nendif\n";

/// Positions within generated stock text. Port boundaries are recorded by the
/// generator so that a similar comment or authored orchestra cannot match.
#[derive(Clone, Copy, Debug)]
pub(super) struct Layout {
    site_count: usize,
    insertions: [usize; 4],
    routing: Option<RoutingPositions>,
}

impl Layout {
    pub(super) fn new(
        site_count: usize,
        bind: usize,
        post: usize,
        complete: usize,
        routing: Option<RoutingPositions>,
    ) -> Self {
        Self {
            site_count,
            insertions: [0, bind, post, complete],
            routing,
        }
    }

    pub(super) fn offset(self, bytes: usize) -> Self {
        Self {
            insertions: self.insertions.map(|position| position + bytes),
            routing: self.routing.map(|positions| positions.offset(bytes)),
            ..self
        }
    }
}

/// Byte positions before each strip and before/after each static route write.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct RoutingPositions {
    pub(super) strips: [usize; 3],
    pub(super) routes: [[usize; 2]; 2],
    pub(super) output: usize,
}

impl RoutingPositions {
    pub(super) fn offset(self, bytes: usize) -> Self {
        Self {
            strips: self.strips.map(|position| position + bytes),
            routes: self
                .routes
                .map(|range| range.map(|position| position + bytes)),
            output: self.output + bytes,
        }
    }
}

/// Companion CSD for a negotiated native session. The original engine plan
/// still holds its stock CSD, control names, meters and score clock.
#[derive(Clone, Debug)]
pub struct LiveMixerStartup {
    pub csd_text: String,
    pub site_count: usize,
    pub post_site: usize,
    document: String,
    dependency: Arc<str>,
    binding_generation: Arc<()>,
}

impl LiveMixerStartup {
    /// This companion belongs to the exact compilation used for the pass.
    pub fn matches_plan(&self, plan: &EnginePlan) -> bool {
        Arc::ptr_eq(&self.binding_generation, &plan.binding_generation)
    }
}

/// Desired contents of the qualified Master post site.
#[derive(Clone, Debug, PartialEq)]
pub enum LiveMixerCandidate {
    Empty,
    Effect(LiveMixerGain),
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveMixerGain {
    pub key: String,
    pub enabled: bool,
    pub gains: [f64; 2],
}

impl LiveMixerGain {
    /// Opcode field and body for the native cold descriptor. The engine owns
    /// the private rack slot and rewrites the two input/output bus aliases.
    pub fn cold_definition(&self) -> (String, String) {
        let mut source = String::from(";@blue-live-mixer-instr-v1\n;@blue-live-mixer-body\n");
        for (index, gain) in self.gains.into_iter().enumerate() {
            let lane = index + 1;
            let gain = number(gain);
            writeln!(
                source,
                "gaBlueMixerColdOut{lane} = gaBlueMixerColdIn{lane} * {gain}"
            )
            .unwrap();
        }
        ("blueRustMixerGain".into(), source)
    }
}

// Only strip controls that the ordinary writer already reconciles on
// this pass. Keep identities, curves, routing and every other effect.
fn dependencies(project: &crate::project::BlueData) -> String {
    let mut mixer = project.mixer.clone();
    mixer.master.chains[MixerTap::Post.slot()].clear();
    for channel in mixer
        .sources
        .iter_mut()
        .chain(&mut mixer.subs)
        .chain(std::iter::once(&mut mixer.master))
    {
        channel.clear_live_level();
        channel.muted = false;
        channel.solo = false;
    }
    project.save_xml_with_mixer(&mixer)
}

impl ProjectDocument {
    /// Derive an alternate CSD from this exact ordinary Playback compile pass.
    /// No score hosts are called again and the stock plan stays available.
    pub fn prepare_live_mixer_startup(
        &self,
        plan: &EnginePlan,
    ) -> Result<LiveMixerStartup, CompileError> {
        let project = self.compilable()?;
        if !plan.matches_document(self) {
            return Err(error("Stale Mixer playback compilation."));
        }
        validate_sample_rate(project)?;
        let playback = &plan.playback;
        let layout = playback.live_mixer.ok_or_else(|| {
            error("Live inserts need an enabled stereo Mixer with panning off and empty chains at Play.")
        })?;
        if uses_reserved_names(&playback.csd_text) {
            return Err(error("Playback already uses reserved Blue Mixer names."));
        }
        let post_site = layout.site_count - 1;
        Ok(LiveMixerStartup {
            csd_text: build_startup(&playback.csd_text, layout, post_site)
                .ok_or_else(|| error("Playback Mixer layout no longer matches its CSD."))?,
            site_count: layout.site_count,
            post_site,
            document: self.document.clone(),
            dependency: dependencies(project).into(),
            binding_generation: plan.binding_generation.clone(),
        })
    }

    /// Admit only a single leaf gain on the reserved site. Independently
    /// reconciled levels and gates do not change the insert site.
    pub fn live_mixer_candidate(
        &self,
        startup: &LiveMixerStartup,
    ) -> Result<LiveMixerCandidate, CompileError> {
        let project = self.compilable()?;
        if self.document != startup.document || dependencies(project) != startup.dependency.as_ref()
        {
            return Err(error(
                "Project dependencies changed since live Mixer startup. Replay to apply this edit.",
            ));
        }
        self.master_post_gain(&project.mixer)
    }

    fn master_post_gain(&self, mixer: &Mixer) -> Result<LiveMixerCandidate, CompileError> {
        let tap = MixerTap::Post;
        let chain = &mixer.master.chains[tap.slot()];
        let [entry] = chain.as_slice() else {
            return if chain.is_empty() {
                Ok(LiveMixerCandidate::Empty)
            } else {
                Err(error(
                    "Live insertion supports one Master Post gain effect.",
                ))
            };
        };
        let Entry::Effect(fx) = entry else {
            return Err(error(
                "Live insertion supports a gain effect in Master Post.",
            ));
        };
        let gains = gains(fx).ok_or_else(|| {
            error(format!(
                "{} is outside the supported live stereo gain format. Replay to hear this effect.",
                fx.name
            ))
        })?;
        let [key] = self
            .identities
            .mixer_entry_keys(MixerChannelSlot::Master, tap)
        else {
            return Err(error("Live Mixer gain identity is unavailable."));
        };
        Ok(LiveMixerCandidate::Effect(LiveMixerGain {
            key: self.mixer_entry_id(*key),
            enabled: fx.enabled,
            gains,
        }))
    }
}

pub(super) fn startup_site_count(mixer: &Mixer, count: u32) -> Option<usize> {
    let count_channels = mixer.sources.len() + mixer.subs.len() + 1;
    let sites = count_channels * 2;
    (count == 2
        && mixer.enabled
        && !mixer.panning
        && sites <= MAX_SITES
        && mixer
            .channels()
            .all(|(_, channel)| channel.chains.iter().all(Vec::is_empty)))
    .then_some(sites)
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

fn gains(fx: &Effect) -> Option<[f64; 2]> {
    if fx.inputs != 2
        || fx.outputs != 2
        || !fx.parameters.is_empty()
        || fx.opcodes.len() != 0
        || fx.interface.requires_string_channels()
    {
        return None;
    }
    let mut gains = [None; 2];
    for line in fx.code.lines() {
        let line = line.split(';').next()?.trim();
        if line.is_empty() {
            continue;
        }
        let (output, expression) = line.split_once('=')?;
        let (lane, input) = match output.trim() {
            "aout1" => (0, "ain1"),
            "aout2" => (1, "ain2"),
            _ => return None,
        };
        let expression = expression.trim();
        let gain = if expression == input {
            1.0
        } else {
            let (left, right) = expression.split_once('*')?;
            let literal = match (left.trim(), right.trim()) {
                (left, right) if left == input => right,
                (left, right) if right == input => left,
                _ => return None,
            };
            literal
                .parse::<f64>()
                .ok()
                .filter(|number| number.is_finite())?
        };
        if gains[lane].replace(gain).is_some() {
            return None;
        }
    }
    Some([gains[0]?, gains[1]?])
}

fn uses_reserved_names(csd: &str) -> bool {
    csd.contains(";@blue-live-mixer-") || csd.contains("blueMixerCold")
}

fn build_startup(stock: &str, layout: Layout, post_site: usize) -> Option<String> {
    let [bank, bind, post, complete] = layout.insertions;
    let header = stock.get(bank..bind)?;
    if !header.starts_with("\tinstr BlueMixer\t") || !header.ends_with('\n') {
        return None;
    }
    let mut output = String::with_capacity(stock.len() + 20_000);
    output.push_str(stock.get(..bank)?);
    emit_bank(&mut output, layout.site_count);
    output.push_str(header);
    output.push_str(BIND);
    output.push_str(stock.get(bind..post)?);
    emit_post(&mut output, post_site);
    output.push_str(stock.get(post..complete)?);
    output.push_str(COMPLETE);
    output.push_str(stock.get(complete..)?);
    Some(output)
}

fn emit_bank(out: &mut String, sites: usize) {
    out.push_str(
        ";@blue-live-mixer-v1\n;@blue-live-mixer-cold-bank-v1\n;@blue-live-mixer-instr-v1\n",
    );
    for _ in 0..sites {
        out.push_str(";@blue-live-mixer-site\n");
    }
    for slot in 0..COLD_SLOTS {
        writeln!(
            out,
            "blueMixerCold{slot}@global:Opcode = create(opcoderef(\"abs\"))\n\
            gaBlueMixerColdIn1_{slot} init 0\n\
            gaBlueMixerColdIn2_{slot} init 0\n\
            gaBlueMixerColdOut1_{slot} init 0\n\
            gaBlueMixerColdOut2_{slot} init 0\n\
            instr +blueMixerColdRunner{slot}\nendin\n\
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

fn emit_post(out: &mut String, site: usize) {
    let last = COLD_INSTRUMENT_OFFSET - COLD_SLOTS as isize + 1;
    writeln!(
        out,
        "kMixCount blueMixerCount {site}\n\
        kMixOrdinal = 0\n\
        while kMixOrdinal < kMixCount do\n\
        kMixEntry, kMixMode, kMixElapsed, kMixHeldGain blueMixerEntry {site}, kMixOrdinal\n\
        if kMixEntry <= {COLD_INSTRUMENT_OFFSET} && kMixEntry >= {last} then\n\
        kMixColdSlot = {COLD_INSTRUMENT_OFFSET} - kMixEntry"
    )
    .unwrap();
    for slot in 0..COLD_SLOTS {
        let branch = if slot == 0 { "if" } else { "elseif" };
        writeln!(
            out,
            "{branch} kMixColdSlot == {slot} then\n\
            gaBlueMixerColdIn1_{slot} = ga_bluesub_Master_0\n\
            gaBlueMixerColdIn2_{slot} = ga_bluesub_Master_1\n\
            kMixColdStatus perf blueMixerColdInstr{slot}\n\
            aMixWet1 = gaBlueMixerColdOut1_{slot}\n\
            aMixWet2 = gaBlueMixerColdOut2_{slot}"
        )
        .unwrap();
    }
    out.push_str(
        "endif\n\
        if kMixColdStatus != 0 then\n\
        kMixColdOk = 0\n\
        elseif kMixMode == 0 then\n\
        ga_bluesub_Master_0 = aMixWet1\n\
        ga_bluesub_Master_1 = aMixWet2\n\
        else\n\
        aMixGain blueMixerGain kMixMode, kMixElapsed, kMixHeldGain\n\
        ga_bluesub_Master_0 += (aMixWet1 - ga_bluesub_Master_0) * aMixGain\n\
        ga_bluesub_Master_1 += (aMixWet2 - ga_bluesub_Master_1) * aMixGain\n\
        endif\n\
        endif\n\
        kMixOrdinal += 1\n\
        od\n",
    );
}
