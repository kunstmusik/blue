//! A delay starts in one local Opcode or enters later as a private Instr.
//! Both own their feedback memory until the engine retires that token.
use super::{BIND, BlueData, Effect, EnginePlan, Entry, LiveMixerCandidate};
use crate::project::instrument::GENERIC;
use std::fmt::Write;

/// Generated effect names follow *position* on a fresh compile. Authored
/// references would keep calling the old processor after a live reorder.
/// Check the same authored sources for every projection, including voices
/// that the ordinary compiler appends to a temporary Arrangement.
pub(super) fn independent_sources(project: &BlueData) -> bool {
    independent_with(project, None)
}

// StockColdMixer::declarePorts remaps the logical gain port to a physical
// numeric rack channel before compiling its initializer. An existing channel
// would share that initializer, even when it was only read by the project.
pub(super) fn uses_private_gain_port(code: &str) -> bool {
    code.contains("gk_BlueMixerRack") || code.contains("gk_blueRustMixerGain_")
}

// A channel name can be assembled at performance time. Restrict only
// the numeric cold profile, checking authored sources rather than Blue's
// own generated channel exports. The sole effect is separately parsed.
pub(super) fn private_gain_ports_clear(project: &BlueData) -> bool {
    source_ports_clear(project, |code| {
        !uses_private_gain_port(code)
            && !["chn", "invalue", "outvalue"]
                .iter()
                .any(|op| code.contains(op))
    })
}

// A retained knob uses a generated global and a channel with that name.
// Check authored code only; the compiler itself must export the channel.
pub(super) fn bound_gain_ports_clear(project: &BlueData, channel: &str) -> bool {
    use crate::project::opcode::{OpcodeList, active_code};

    let clear = |code: &str| {
        let active = active_code(code);
        if active.contains(['#', '$', '\\']) {
            return false;
        }
        // Use the masked code to locate the argument separator, then read
        // the literal at the corresponding byte offset in the original.
        // Expressions, escapes and computed names remain unqualified.
        active
            .split(['\r', '\n'])
            .zip(code.split(['\r', '\n']))
            .all(|(line, raw)| {
                let mut words = line
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .filter(|w| !w.is_empty());
                let first = words.next();
                if first == Some("chnset") {
                    let Some((_, tail)) = line.split_once(',') else {
                        return false;
                    };
                    let literal = raw[raw.len() - tail.len()..].trim_start();
                    let Some((name, rest)) =
                        literal.strip_prefix('"').and_then(|s| s.split_once('"'))
                    else {
                        return false;
                    };
                    if name == channel
                        || name.contains(['\\', '$', '#'])
                        || !tail.trim().is_empty()
                        || !(rest.trim().is_empty() || rest.trim_start().starts_with([';', '/']))
                    {
                        return false;
                    }
                }
                first
                    .filter(|word| *word != "chnset")
                    .into_iter()
                    .chain(words)
                    .all(|word| {
                        word != channel
                            && !word.starts_with("chnset")
                            && !word.starts_with("chnexport")
                            && !word.starts_with("compile")
                            && !matches!(
                                word,
                                "chnclear" | "chnmix" | "chn_k" | "outvalue" | "evalstr"
                            )
                    })
            })
    };

    let opcodes_clear = |ops: &OpcodeList| ops.definitions().all(|op| clear(&op.code));
    clear(&project.global_orc)
        && opcodes_clear(&project.opcodes)
        && source_ports_clear(project, clear)
        && project
            .assignment
            .iter()
            .map(|item| &item.instrument)
            .chain(project.score.track_instruments().map(|(_, voice)| voice))
            .chain(project.machine_instruments())
            .all(|voice| clear(&voice.global_orc) && opcodes_clear(&voice.opcodes))
        && project.mixer.channels().all(|(_, channel)| {
            channel.chains.iter().flatten().all(|entry| match entry {
                Entry::Effect(effect) => clear(&effect.code) && opcodes_clear(&effect.opcodes),
                Entry::Send(_) => true,
            })
        })
}

fn source_ports_clear(project: &BlueData, clear: impl Fn(&str) -> bool + Copy) -> bool {
    project.audio_post_code().into_iter().all(clear)
        && project
            .assignment
            .iter()
            .map(|item| &item.instrument)
            .chain(project.score.track_instruments().map(|(_, voice)| voice))
            .chain(project.machine_instruments())
            .all(|voice| clear(&voice.text) && clear(&voice.always_on))
}

/// A private local gain may carry one UDO. Its name must not occur in
/// any other owner, and it cannot coexist with a delay or other insert.
pub(super) fn independent_with(project: &BlueData, private: Option<(&Effect, &str)>) -> bool {
    let plain = |code: &str| {
        private.is_none_or(|(_, name)| !code.contains(name))
            && !super::uses_reserved_names(code)
            && !code.contains(['#', '$', '\\'])
            && ![
                "blueEffect",
                "blueWarm",
                "<INSTR_",
                "opcode",
                "compile",
                "evalstr",
                "opcoderef",
                "OpcodeDef",
            ]
            .iter()
            .any(|word| code.contains(word))
    };
    project.opcodes.len() == 0
        && project.global_orc.trim().is_empty()
        && project.audio_post_code().into_iter().all(plain)
        && project.mixer.channels().all(|(_, channel)| {
            channel.chains.iter().flatten().all(|entry| match entry {
                Entry::Effect(fx) => match private {
                    Some((owner, _)) => std::ptr::eq(owner, fx.as_ref()),
                    None => fx.opcodes.len() == 0 && plain(&fx.code),
                },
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

/// Capture the original compilation even for an empty rack. Removing a
/// shadowing UDO in the editor cannot remove it from a running orchestra.
pub(super) fn startup_layout(project: &BlueData, plan: &EnginePlan) -> Option<(u32, u32)> {
    if !independent_sources(project)
        || plan.playback.csd_text.contains("gaBlueMixerCold")
        || plan.stock_mixer_source != plan.playback.mixer_source_version()
    {
        return None;
    }
    Some((
        project.properties.sample_rate.trim().parse().ok()?,
        project.properties.ksmps.trim().parse().ok()?,
    ))
}

impl LiveMixerDelay {
    /// Rebuild this closed form from numeric fields. Both feedback reads
    /// consume the previous block before either return lane is overwritten.
    pub(super) fn emit_cold(&self, out: &mut String) {
        let [left, right] = &self.taps;
        writeln!(
            out,
            "aLeft init 0\n\
             aRight init 0\n\
             aTapL delay gaBlueMixerColdIn1 + aRight * {}, {}\n\
             aTapR delay gaBlueMixerColdIn2 + aLeft * {}, {}\n\
             aLeft = aTapL\n\
             aRight = aTapR\n\
             gaBlueMixerColdOut1 = gaBlueMixerColdIn1 + aLeft\n\
             gaBlueMixerColdOut2 = gaBlueMixerColdIn2 + aRight",
            left.feedback, left.seconds, right.feedback, right.seconds
        )
        .unwrap();
    }

    /// A dry path plus independent delayed taps. Both feedback reads must
    /// precede both writes, so each reads the preceding control block.
    pub(in crate::project) fn qualify(project: &BlueData, fx: &Effect) -> Option<Self> {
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

    /// A live processor cannot change its clock or turn into a lane program.
    pub fn matches_delay_layout(&self, layout: Option<(u32, u32)>) -> bool {
        self.processors.iter().all(|p| {
            p.stateful.as_ref().is_none_or(|delay| {
                Some((delay.sample_rate, delay.block_size)) == layout
                    && p.binding.is_none()
                    && p.lanes == super::LiveMixerGain::lanes()
            })
        })
    }

    /// New identities can enter and old ones can retire. A surviving key
    /// must still denote its original definition, regardless of bypass.
    pub fn preserves_stateful_owners(&self, previous: &Self) -> bool {
        self.preserves_confirmed_owners(previous.processors.iter())
    }

    pub(super) fn preserves_confirmed_owners<'a>(
        &self,
        previous: impl Iterator<Item = &'a super::LiveMixerProcessor> + Clone,
    ) -> bool {
        if !self.has_delay() && !previous.clone().any(|p| p.stateful.is_some()) {
            return true;
        }
        self.processors.iter().enumerate().all(|(index, p)| {
            !self.processors[..index].iter().any(|q| q.key == p.key)
                && previous
                    .clone()
                    .all(|owner| owner.key != p.key || owner.matches_owner(p))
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
