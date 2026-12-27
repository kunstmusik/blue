//! Stateful processors are admitted at startup only. The engine token stays
//! attached to one local Opcode for the lifetime of the Mixer instrument.
use super::{BIND, BlueData, Effect, EnginePlan, Entry, LiveMixerCandidate};
use crate::project::instrument::GENERIC;
use std::fmt::Write;

/// Generated effect names follow *position* on a fresh compile. Authored
/// references would keep calling the old processor after a live reorder.
/// Check the same authored sources for every projection, including voices
/// that the ordinary compiler appends to a temporary Arrangement.
pub(super) fn independent_sources(project: &BlueData) -> bool {
    let plain = |code: &str| {
        !code.contains(['#', '$', '\\'])
            && ![
                "blueEffect",
                "blueWarm",
                "<INSTR_",
                "opcode",
                "compile",
                "evalstr",
            ]
            .iter()
            .any(|word| code.contains(word))
    };
    project.opcodes.len() == 0
        && project.global_orc.trim().is_empty()
        && project.audio_post_code().into_iter().all(plain)
        && project.mixer.channels().all(|(_, channel)| {
            channel.chains.iter().flatten().all(|entry| match entry {
                Entry::Effect(fx) => fx.opcodes.len() == 0 && plain(&fx.code),
                Entry::Send(_) => true,
            })
        })
        && project
            .assignment
            .iter()
            .map(|item| &item.instrument)
            .chain(project.score.track_instruments().map(|(_, voice)| voice))
            .chain(project.machine_instruments())
            .all(|voice| {
                voice.kind == GENERIC
                    && voice.opcodes.len() == 0
                    && voice.global_orc.trim().is_empty()
                    && plain(&voice.text)
                    && plain(&voice.always_on)
            })
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveMixerDelay {
    taps: [Tap; 2],
    sample_rate: u32,
    block_size: u32,
}

#[derive(Clone, Debug, PartialEq)]
struct Tap {
    feedback: f64,
    seconds: f64,
}

impl LiveMixerDelay {
    /// A dry path plus independent delayed taps. Both feedback reads must
    /// precede both writes, so each reads the preceding control block.
    pub(super) fn qualify(project: &BlueData, fx: &Effect) -> Option<Self> {
        if !fx.modern
            || fx.inputs != 2
            || fx.outputs != 2
            || !fx.parameters.is_empty()
            || fx.opcodes.len() != 0
            || fx.interface.requires_string_channels()
            || !project.mixer.enabled
            || project.mixer.panning
            || crate::project::properties::channel_count(&project.properties.channels) != Some(2)
        {
            return None;
        }
        let mut lines = fx.code.lines().map(str::trim).filter(|s| !s.is_empty());
        for var in ["aLeft", "aRight"] {
            if !lines
                .next()?
                .split_ascii_whitespace()
                .eq([var, "init", "0"])
            {
                return None;
            }
        }
        let taps = [
            Tap::parse(lines.next()?, "aTapL", "ain1", "aRight")?,
            Tap::parse(lines.next()?, "aTapR", "ain2", "aLeft")?,
        ];
        for (output, operands) in [
            ("aLeft", &["aTapL"][..]),
            ("aRight", &["aTapR"]),
            ("aout1", &["ain1", "aLeft"]),
            ("aout2", &["ain2", "aRight"]),
        ] {
            let (name, sum) = lines.next()?.split_once('=')?;
            if name.trim() != output || !sum.split('+').map(str::trim).eq(operands.iter().copied())
            {
                return None;
            }
        }
        let sample_rate = project.properties.sample_rate.trim().parse().ok()?;
        let block_size = project.properties.ksmps.trim().parse().ok()?;
        if lines.next().is_some()
            || block_size == 0
            || taps
                .iter()
                .any(|tap| tap.seconds * f64::from(sample_rate) < f64::from(block_size))
        {
            return None;
        }
        Some(Self {
            taps,
            sample_rate,
            block_size,
        })
    }
}

impl Tap {
    fn parse(line: &str, tap: &str, input: &str, return_lane: &str) -> Option<Self> {
        let (signal, seconds) = line.split_once(',')?;
        let (sum, feedback) = signal.split_once('*')?;
        let (source, returned) = sum.split_once('+')?;
        if !source.split_ascii_whitespace().eq([tap, "delay", input])
            || returned.trim() != return_lane
        {
            return None;
        }
        // Plain positive decimal constants only. Bound storage to one second
        // per lane and keep the feedback loop strictly below unity.
        let decimal = |s: &str| {
            let s = s.trim();
            if !s.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
                return None;
            }
            s.parse::<f64>().ok()
        };
        let feedback = decimal(feedback)?;
        let seconds = decimal(seconds)?;
        (feedback > 0.0 && feedback < 1.0 && seconds > 0.0 && seconds <= 1.0)
            .then_some(Self { feedback, seconds })
    }
}

impl LiveMixerCandidate {
    pub(super) fn has_delay(&self) -> bool {
        self.processors.iter().any(|p| p.stateful.is_some())
    }

    /// Removing a delay and undoing that removal would need fresh state.
    /// Allow only a permutation of the same owners and changes to their gates.
    pub fn preserves_stateful_owners(&self, previous: &Self) -> bool {
        if !self.has_delay() && !previous.has_delay() {
            return true;
        }
        self.processors.len() == previous.processors.len()
            && self.processors.iter().enumerate().all(|(index, p)| {
                !self.processors[..index].iter().any(|q| q.key == p.key)
                    && previous
                        .processors
                        .iter()
                        .any(|owner| owner.matches_owner(p))
            })
    }

    pub(super) fn emit_bind(
        &self,
        out: &mut String,
        plan: &EnginePlan,
        has_pre: bool,
    ) -> Option<()> {
        out.push_str(BIND);
        if !self.has_delay() {
            return Some(());
        }
        // The generated span contains only stock Master Post calls. The
        // optional Master Pre effect takes blueEffect0 before the Post chain.
        let layout = plan.playback.live_mixer.as_ref()?;
        if plan.stock_mixer_source != plan.playback.mixer_source_version() {
            return None;
        }
        let [start, end] = layout.master_post;
        let post = plan.playback.csd_text.get(start..end)?;
        let first = usize::from(has_pre);
        out.push_str(
            "igoto BlueWarmInit\nkgoto BlueWarmReady\nBlueWarmInit:\naBlueWarmZero init 0\n",
        );
        for (slot, processor) in self.processors.iter().enumerate() {
            if processor.stateful.is_none() {
                continue;
            }
            let id = first + slot;
            let call = format!(
                "aBlueWet{id}_0, aBlueWet{id}_1 = blueEffect{id}(ga_bluesub_Master_0, ga_bluesub_Master_1)"
            );
            if !post.lines().any(|line| line == call) {
                return None;
            }
            writeln!(
                out,
                "blueWarm{slot}:Opcode = create(opcoderef(\"blueEffect{id}\"))\n\
                aMixWet1, aMixWet2 init blueWarm{slot}, aBlueWarmZero, aBlueWarmZero"
            )
            .unwrap();
        }
        out.push_str("BlueWarmReady:\n");
        Some(())
    }
}
