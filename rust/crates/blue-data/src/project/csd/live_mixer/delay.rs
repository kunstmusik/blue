//! Startup delays own one local Opcode. New stateful processors enter
//! as a private Instr and own their memory until token retirement.
use super::private_gain;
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
// numeric or string rack channel before compiling its initializer. An existing channel
// would share that initializer, even when it was only read by the project.
pub(super) fn uses_private_gain_port(code: &str) -> bool {
    code.contains("gk_BlueMixerRack")
        || code.contains("gk_blueRustMixerGain_")
        || code.contains("gS_BlueMixerRack")
        || code.contains("gS_blueRustMixerGain_")
        || code.contains("gS_blueRustMixerSample_")
}

// A channel name can be assembled at performance time. Restrict only
// cold processors with private controls, checking authored sources rather than Blue's
// own generated channel exports. Each qualified effect is separately parsed.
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

/// One independently validated effect may own a private UDO or a stock
/// token. No other owner may mention its symbol or supply another insert.
pub(super) fn independent_with(project: &BlueData, private: Option<(&Effect, &str)>) -> bool {
    project.global_orc.trim().is_empty() && independent_body(project, private)
}

fn independent_body(project: &BlueData, private: Option<(&Effect, &str)>) -> bool {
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

/// Original name retained for callers that handled only stereo delays.
pub type LiveMixerDelay = LiveMixerStateful;

/// A closed program plus its clock. Equality also authenticates private
/// UDO ownership even when two definitions emit exactly the same source.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveMixerStateful {
    program: Program,
    sample_rate: u32,
    block_size: u32,
}

#[derive(Clone, Debug, PartialEq)]
enum Program {
    LowPass {
        owner: private_gain::Owner,
        cutoff: f64,
        macro_gain: Option<f64>,
    },
    StereoLowPass([f64; 2]),
    FourChannelGain([f64; 4]),
    StockPi,
    Sample {
        selector: crate::project::bsb::WidgetIdentity,
        path: String,
    },
    // Equal numeric coefficients do not imply interchangeable processors.
    CrossFeedback([Tap; 2]),
    Independent([Tap; 2]),
}

#[derive(Clone, Debug, PartialEq)]
struct Tap {
    gain: f64,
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

/// A single exception to the empty Global Orchestra rule, never a general
/// delay or private-port capability. Keep spelling as well as the clock:
/// a replacement definition in the editor cannot update a running macro.
#[derive(Debug)]
pub(super) struct NumericSource {
    source: String,
    name: String,
    value: f64,
    pub(super) clock: (u32, u32),
}

impl NumericSource {
    pub(super) fn capture(project: &BlueData, plan: &EnginePlan, startup: &str) -> Option<Self> {
        let source = &project.global_orc;
        let line = source.trim_matches([' ', '\t', '\r', '\n']);
        let (name, body) = line
            .strip_prefix("#define ")?
            .strip_suffix('#')?
            .split_once(" #")?;
        // Only M_PI has a qualified stock consumer. A private Classic
        // opcode may share its own name, never the stock M_ namespace.
        if !private_gain::valid_name(name)
            || (name.starts_with("M_") && name != "M_PI")
            || super::uses_reserved_names(name)
        {
            return None;
        }
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        // StockColdMixer::verifiedNumber accepts at most 128 bytes. Keep
        // our language narrower: positive integers and plain decimals.
        if body.len() > 128
            || !body
                .split_once('.')
                .map_or_else(|| digits(body), |(a, b)| digits(a) && digits(b))
        {
            return None;
        }
        let value = body.parse::<f64>().ok()?;
        if !value.is_finite()
            || value <= 0.
            || plan.playback.csd_text.contains("gaBlueMixerCold")
            || plan
                .controls
                .iter()
                .any(|c| c.manual_locked || c.automation.is_some())
            || !independent_body(project, None)
        {
            return None;
        }
        // validate_stock already checked the original plan. Require the
        // standalone definition in both the stock and routed orchestras.
        for csd in [plan.playback.csd_text.as_str(), startup] {
            let (_, rest) = csd.split_once("<CsInstruments>")?;
            let (orc, _) = rest.split_once("</CsInstruments>")?;
            if orc.matches(name).count() != 1
                || !orc.lines().any(|s| s.trim_matches([' ', '\t']) == line)
            {
                return None;
            }
        }
        Some(Self {
            source: source.clone(),
            name: name.to_owned(),
            value,
            clock: LiveMixerStateful::clock(project)?,
        })
    }

    pub(super) fn matches(&self, project: &BlueData, owner: Option<&Effect>) -> bool {
        let symbol = if self.name == "M_PI" {
            "$M_PI"
        } else {
            self.name.as_str()
        };
        self.source == project.global_orc
            && LiveMixerStateful::clock(project) == Some(self.clock)
            && independent_body(project, owner.map(|fx| (fx, symbol)))
    }
}

impl LiveMixerStateful {
    pub(super) fn output_channels(&self) -> u32 {
        match self.program {
            Program::FourChannelGain(_) => 4,
            _ => 2,
        }
    }

    // No stereo fallback. Each assignment must consume exactly its own
    // input, and even a bypassed owner must describe all four signals.
    pub(super) fn four_channel_gain(project: &BlueData, fx: &Effect) -> Option<Self> {
        if !fx.modern
            || fx.inputs != 4
            || fx.outputs != 4
            || !fx.parameters.is_empty()
            || fx.opcodes.len() != 0
            || fx.interface.requires_string_channels()
        {
            return None;
        }
        // Compare the same parameter-free widget expansion used by effect_udo.
        // Even a token in a comment can introduce another line of Csound.
        if fx.code.contains('<') && fx.interface.expand_bound(&fx.code, |_| None) != fx.code {
            return None;
        }
        let (sample_rate, block_size) = Self::clock_for_width(project, 4)?;
        let mut gains = [None; 4];
        for line in fx.code.lines() {
            // lines() consumes CRLF. A bare CR can end a Csound comment.
            if line.contains('\r') {
                return None;
            }
            let line = line.split(';').next()?.trim();
            if line.is_empty() {
                continue;
            }
            let (output, expression) = line.split_once('=')?;
            let (lane, input) = match output.trim() {
                "aout1" => (0, "ain1"),
                "aout2" => (1, "ain2"),
                "aout3" => (2, "ain3"),
                "aout4" => (3, "ain4"),
                _ => return None,
            };
            let gain = if expression.trim() == input {
                1.
            } else {
                let (a, b) = expression.split_once('*')?;
                let literal = if a.trim() == input {
                    b.trim()
                } else if b.trim() == input {
                    a.trim()
                } else {
                    return None;
                };
                match literal.strip_prefix('-') {
                    Some(value) => -decimal(value)?,
                    None => decimal(literal)?,
                }
            };
            if gain.abs() > 16. || gains[lane].replace(gain).is_some() {
                return None;
            }
        }
        Some(Self {
            program: Program::FourChannelGain([gains[0]?, gains[1]?, gains[2]?, gains[3]?]),
            sample_rate,
            block_size,
        })
    }

    pub(super) fn requires_isolation(&self) -> bool {
        matches!(
            self.program,
            Program::LowPass { .. } | Program::StockPi | Program::Sample { .. }
        )
    }

    pub(super) fn sample(project: &BlueData, fx: &Effect) -> Option<Self> {
        use crate::project::BsbKind;

        let (sample_rate, block_size) = Self::clock(project)?;
        if !fx.enabled
            || fx.inputs != 2
            || fx.outputs != 2
            || !fx.parameters.is_empty()
            || fx.opcodes.len() != 0
            || fx.code.trim_ascii()
                != "aSample diskin2 <samplePath>, 1, 0, 1\naout1 = ain1 * 0.8 + aSample * 0.1\naout2 = ain2"
            || !project
                .mixer
                .master
                .chains
                .iter()
                .flatten()
                .all(|entry| matches!(entry, Entry::Effect(_)))
            || !independent_with(project, Some((fx, "samplePath")))
        {
            return None;
        }
        let root = &fx.interface.root;
        let interface = root
            .projection(&fx.parameters, None, vec![], fx.interface.grid())
            .ok()?;
        let [file] = interface.widgets.as_slice() else {
            return None;
        };
        let BsbKind::FileSelector {
            path,
            string_channel_enabled: true,
            lock: None,
            ..
        } = &file.kind
        else {
            return None;
        };
        if file.name != "samplePath" || path.trim().is_empty() {
            return None;
        }
        Some(Self {
            program: Program::Sample {
                selector: root.selector_control_identity(&file.id)?,
                path: path.clone(),
            },
            sample_rate,
            block_size,
        })
    }

    pub(super) fn sample_request(&self) -> Option<(&str, u32)> {
        match &self.program {
            Program::Sample { path, .. } => Some((path, self.sample_rate)),
            _ => None,
        }
    }

    pub(super) fn stock_pi(
        project: &BlueData,
        fx: &Effect,
        source: Option<&NumericSource>,
    ) -> Option<Self> {
        let (sample_rate, block_size) = Self::stereo(project, fx)?;
        // Only this owner's exact two lines may use the token. Check every
        // other source with the same isolation proof as a private processor.
        if fx.code.trim_ascii() != "aout1 = ain1 * $M_PI\naout2 = ain2"
            || !fx
                .interface
                .root
                .projection(&fx.parameters, None, vec![], fx.interface.grid())
                .ok()?
                .widgets
                .is_empty()
            || !source.map_or_else(
                || independent_with(project, Some((fx, "$M_PI"))),
                |source| source.name == "M_PI" && source.matches(project, Some(fx)),
            )
        {
            return None;
        }
        Some(Self {
            program: Program::StockPi,
            sample_rate,
            block_size,
        })
    }

    // Only the literal differs. Keep equality strict so adoption must allocate
    // fresh state, even when restoring a prior cutoff through Undo.
    // Overlapping two scaled filters would briefly alter even the unchanged
    // right lane. Keep the serial retirement law for dry-right filters only.
    pub(super) fn changes_filter_cutoff(&self, next: &Self) -> bool {
        self.sample_rate == next.sample_rate
            && self.block_size == next.block_size
            && matches!((&self.program, &next.program),
                (Program::LowPass { owner, cutoff, macro_gain: None }, Program::LowPass { owner: other, cutoff: value, macro_gain: None })
                if owner == other && cutoff != value)
    }

    fn cutoff(literal: &str, sample_rate: u32) -> Option<f64> {
        // No signs, macros, expressions, exponents or ambiguous leading zeros.
        let literal = literal.trim_ascii();
        let (whole, fraction) = literal
            .split_once('.')
            .map_or((literal, None), |(w, f)| (w, Some(f)));
        if whole.is_empty()
            || (whole.len() > 1 && whole.starts_with('0'))
            || !whole.bytes().all(|b| b.is_ascii_digit())
            || fraction.is_some_and(|f| {
                f.is_empty() || f.len() > 12 || !f.bytes().all(|b| b.is_ascii_digit())
            })
        {
            return None;
        }
        let cutoff = literal.parse::<f64>().ok()?;
        (cutoff > 0.0 && cutoff < f64::from(sample_rate) / 2.0).then_some(cutoff)
    }

    pub(super) fn stereo_filter(project: &BlueData, fx: &Effect) -> Option<Self> {
        let (sample_rate, block_size) = Self::stereo(project, fx)?;
        let mut lines = private_gain::lines(&fx.code);
        let mut lane = |output: &str, input: &str| {
            let (call, literal) = lines.next()?.split_once(',')?;
            if !call
                .split_ascii_whitespace()
                .eq([output, "butterlp", input])
            {
                return None;
            }
            Self::cutoff(literal, sample_rate)
        };
        let cutoffs = [lane("aout1", "ain1")?, lane("aout2", "ain2")?];
        lines.next().is_none().then_some(Self {
            program: Program::StereoLowPass(cutoffs),
            sample_rate,
            block_size,
        })
    }

    pub(super) fn filter(
        project: &BlueData,
        fx: &Effect,
        owner: private_gain::Owner,
        source: Option<&NumericSource>,
    ) -> Option<Self> {
        let (sample_rate, block_size) = Self::clock(project)?;
        let op = private_gain::definition(fx, "ak")?;
        let name = op.name.as_str();
        if super::uses_reserved_names(name) {
            return None;
        }
        let mut body = private_gain::lines(&op.code);
        let mut lines = private_gain::lines(&fx.code);
        let (call, literal) = lines.next()?.split_once(',')?;
        if !call.split_ascii_whitespace().eq(["aout1", name, "ain1"])
            || body.next()? != "aInput, kCutoff xin"
            || body.next()? != "aWet butterlp aInput, kCutoff"
        {
            return None;
        }
        let output = body.next()?;
        let right = lines.next()?;
        if lines.next().is_some() || body.next().is_some() {
            return None;
        }
        let macro_gain = if let Some(source) = source {
            // The bare call binds the private opcode. Only the two explicit
            // dollar references may consume the original numeric definition.
            if name == "M_PI" || source.name != name || !source.matches(project, Some(fx)) {
                return None;
            }
            let token = format!("${name}");
            if !output
                .split_ascii_whitespace()
                .eq(["xout", "aWet", "*", &token])
                || !right
                    .split_ascii_whitespace()
                    .eq(["aout2", "=", "ain2", "*", &token])
            {
                return None;
            }
            Some(source.value)
        } else {
            if !independent_with(project, Some((fx, name)))
                || output != "xout aWet"
                || !right.split_ascii_whitespace().eq(["aout2", "=", "ain2"])
            {
                return None;
            }
            None
        };
        let cutoff = Self::cutoff(literal, sample_rate)?;
        Some(Self {
            program: Program::LowPass {
                owner,
                cutoff,
                macro_gain,
            },
            sample_rate,
            block_size,
        })
    }

    pub(super) fn independent_taps(&self) -> bool {
        matches!(self.program, Program::Independent(_))
    }

    /// Generate only the recognized operation from validated numeric fields.
    /// Cross-feedback reads use the previous block before either lane is overwritten.
    pub(super) fn emit_cold(&self, out: &mut String) -> Option<&'static str> {
        let [left, right] = match &self.program {
            Program::LowPass {
                cutoff,
                macro_gain: Some(gain),
                ..
            } => {
                writeln!(out, "aWet butterlp gaBlueMixerColdIn1, {cutoff}\ngaBlueMixerColdOut1 = aWet * {gain}\ngaBlueMixerColdOut2 = gaBlueMixerColdIn2 * {gain}").unwrap();
                return Some("blueRustMixerFilter");
            }
            Program::LowPass { cutoff, .. } => {
                writeln!(out, "gaBlueMixerColdOut1 butterlp gaBlueMixerColdIn1, {cutoff}\ngaBlueMixerColdOut2 = gaBlueMixerColdIn2").unwrap();
                return Some("blueRustMixerFilter");
            }
            Program::FourChannelGain(gains) => {
                for (lane, gain) in (1..).zip(gains) {
                    writeln!(
                        out,
                        "gaBlueMixerColdOut{lane} = gaBlueMixerColdIn{lane} * {}",
                        super::number(*gain)
                    )
                    .unwrap();
                }
                return Some("blueRustMixerLane");
            }
            Program::StereoLowPass(cutoffs) => {
                for (lane, cutoff) in (1..=2).zip(cutoffs) {
                    writeln!(
                        out,
                        "gaBlueMixerColdOut{lane} butterlp gaBlueMixerColdIn{lane}, {cutoff}"
                    )
                    .unwrap();
                }
                return Some("blueRustMixerFilter");
            }
            // Only a host with a separate media grant may stage this reader.
            Program::Sample { .. } => return None,
            Program::StockPi => {
                // StockColdMixer resolves this fixed token against the running engine.
                out.push_str("gaBlueMixerColdOut1 = gaBlueMixerColdIn1 * $M_PI\ngaBlueMixerColdOut2 = gaBlueMixerColdIn2\n");
                return Some("blueRustMixerPi");
            }
            Program::CrossFeedback(pair) => pair,
            Program::Independent(pair) => {
                for (lane, tap) in (1..=2).zip(pair) {
                    writeln!(
                        out,
                        "gaBlueMixerColdOut{lane} delay gaBlueMixerColdIn{lane} * {}, {}",
                        tap.gain, tap.seconds
                    )
                    .unwrap();
                }
                return Some("blueRustMixerDelay");
            }
        };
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
            left.gain, left.seconds, right.gain, right.seconds
        )
        .unwrap();
        Some("blueRustMixerDelay")
    }

    fn stereo(project: &BlueData, fx: &Effect) -> Option<(u32, u32)> {
        if !fx.modern
            || fx.inputs != 2
            || fx.outputs != 2
            || !fx.parameters.is_empty()
            || fx.opcodes.len() != 0
            || fx.interface.requires_string_channels()
        {
            return None;
        }
        Self::clock(project)
    }

    fn clock(project: &BlueData) -> Option<(u32, u32)> {
        Self::clock_for_width(project, 2)
    }

    fn clock_for_width(project: &BlueData, width: u32) -> Option<(u32, u32)> {
        if !project.mixer.enabled
            || project.mixer.panning
            || crate::project::properties::channel_count(&project.properties.channels)
                != Some(width)
        {
            return None;
        }
        let rate = project.properties.sample_rate.trim().parse().ok()?;
        let block = project.properties.ksmps.trim().parse().ok()?;
        (block > 0 && rate > 0).then_some((rate, block))
    }

    /// The two-channel insert from the shared routing comparison. Only
    /// explicit numeric gain and time literals at the original UDO qualify.
    pub(super) fn qualify_shared(project: &BlueData, fx: &Effect) -> Option<Self> {
        Self::independent(project, fx, false)
    }

    pub(super) fn independent(
        project: &BlueData,
        fx: &Effect,
        implicit_unity: bool,
    ) -> Option<Self> {
        let (sample_rate, block_size) = Self::stereo(project, fx)?;
        let mut lines = fx.code.lines().map(str::trim).filter(|s| !s.is_empty());
        let taps = [
            Tap::independent(lines.next()?, "aout1", "ain1", implicit_unity)?,
            Tap::independent(lines.next()?, "aout2", "ain2", implicit_unity)?,
        ];
        if lines.next().is_some() || !valid_times(&taps, sample_rate, block_size) {
            return None;
        }
        Some(Self {
            program: Program::Independent(taps),
            sample_rate,
            block_size,
        })
    }

    /// A dry path plus cross-feedback taps. Both feedback reads must
    /// precede both writes, so each reads the preceding control block.
    pub(in crate::project) fn qualify(project: &BlueData, fx: &Effect) -> Option<Self> {
        let (sample_rate, block_size) = Self::stereo(project, fx)?;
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
        if lines.next().is_some() || !valid_times(&taps, sample_rate, block_size) {
            return None;
        }
        Some(Self {
            program: Program::CrossFeedback(taps),
            sample_rate,
            block_size,
        })
    }
}

fn valid_times(taps: &[Tap; 2], rate: u32, block: u32) -> bool {
    taps.iter()
        .all(|tap| tap.seconds * f64::from(rate) >= f64::from(block))
}

fn decimal(s: &str) -> Option<f64> {
    let s = s.trim();
    if !s.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return None;
    }
    s.parse::<f64>().ok().filter(|n| n.is_finite())
}

impl Tap {
    fn independent(line: &str, output: &str, input: &str, implicit_unity: bool) -> Option<Self> {
        let (signal, seconds) = line.split_once(',')?;
        let (source, literal) = match signal.split_once('*') {
            Some(product) => product,
            None if implicit_unity => (signal, "1"),
            None => return None,
        };
        if !source.split_ascii_whitespace().eq([output, "delay", input]) {
            return None;
        }
        let gain = match literal.trim().strip_prefix('-') {
            Some(value) => -decimal(value)?,
            None => decimal(literal)?,
        };
        let seconds = decimal(seconds)?;
        (gain.abs() <= 1.0 && seconds > 0.0 && seconds <= 1.0).then_some(Self { gain, seconds })
    }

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
        let feedback = decimal(feedback)?;
        let seconds = decimal(seconds)?;
        (feedback > 0.0 && feedback < 1.0 && seconds > 0.0 && seconds <= 1.0).then_some(Self {
            gain: feedback,
            seconds,
        })
    }
}

impl LiveMixerCandidate {
    pub(super) fn has_delay(&self) -> bool {
        self.processors.iter().any(|p| p.stateful.is_some())
    }

    /// A live processor cannot change its clock or turn into a lane program.
    pub fn matches_delay_layout(&self, layout: Option<(u32, u32)>) -> bool {
        self.matches_processor_layout(2, layout)
    }

    /// Even disabled processors must match the width of the running rack.
    pub fn matches_processor_layout(
        &self,
        output_channels: u32,
        layout: Option<(u32, u32)>,
    ) -> bool {
        matches!(output_channels, 2 | 4)
            && self.processors.iter().all(|p| {
                p.output_channels() == output_channels
                    && p.stateful.as_ref().is_none_or(|delay| {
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
            super::startup::storage(out, self, 0);
            return Some(());
        }
        // The generated span contains only stock Master Post calls. The
        // optional Master Pre effect takes blueEffect0 before the Post chain.
        let layout = plan.playback.live_mixer.as_ref()?;
        if plan.stock_mixer_source != plan.playback.mixer_source_version() {
            return None;
        }
        self.emit_verified_bind(
            out,
            plan,
            layout.master_post,
            "ga_bluesub_Master",
            usize::from(has_pre),
        )
    }

    fn emit_verified_bind(
        &self,
        out: &mut String,
        plan: &EnginePlan,
        [start, end]: [usize; 2],
        bus: &str,
        first: usize,
    ) -> Option<()> {
        let calls = plan.playback.csd_text.get(start..end)?;
        let width = plan.playback.live_mixer.as_ref()?.output_channels;
        for (slot, processor) in self.processors.iter().enumerate() {
            if processor.stateful.is_none() {
                continue;
            }
            if processor.output_channels() != width {
                return None;
            }
            super::startup::verify_call(calls, bus, first + slot, width)?;
        }
        super::startup::storage(out, self, first);
        Some(())
    }
}
