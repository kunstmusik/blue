//! Ordered assignments and render-local temporary instruments.
mod always;
mod automation;
#[cfg(test)]
mod java_automation;
mod mixer_address;
pub(super) use mixer_address::MixerAddress;
mod processing;
mod routing;
use super::{CompileError, MeterBindingMap};
use crate::project::{
    format::blue_number, instrument::Arrangement, mixer::Mixer, opcode::OpcodeCompilation,
};
pub(in crate::project) use processing::runs_once;
pub(in crate::project) use routing::{calls as mixer_calls, track_clip_output};

/// A private voice and the instrument generated for it.
#[derive(Clone, Debug)]
pub(in crate::project) struct CompiledVoice {
    pub id: String,
    pub site: crate::project::instrument::VoiceSite,
    pub block: String,
}

const PATH: &str = "/blueData/arrangement/instrumentAssignment";

#[derive(Default)]
pub(super) struct Orchestra {
    always: Vec<(String, String)>,
    pub prelude: String,
    pub parameter_base: usize,
    pub parameter_init: String,
    pub live_parameter_init: String,
    pub string_channel_base: usize,
    pub string_init: String,
    pub live_string_init: String,
    pub string_channels: Vec<super::playback::StringChannelBinding>,
    pub live_global_orc: String,

    pub opcodes: OpcodeCompilation,
    pub effect_opcodes: String,
    pub live_prelude: String,
    pub gates: Vec<u8>,
    /// Engine passes compile what is switched off behind a closed gate.
    /// Holds what had to be left out all the same.
    pub switches: Option<std::collections::BTreeSet<String>>,
    /// Effects that are off become passthroughs, for a pass whose start
    /// failed with their own code in it.
    stub: bool,
    /// The effects that are off and have code in this pass.
    pub closed_effects: Vec<String>,
    pub meter_binding_map: Option<MeterBindingMap>,
    mixer_body: String,
    mixer_prefix: &'static str,
    order: mixer_address::Order,
    pub(super) live_mixer: Option<super::live_mixer::Layout>,
    extra: f64,
    start: f64,
    shared: bool,
    curves: Vec<(String, String, crate::project::mixer::Automation)>,
    pub body: String,
    pub voices: Vec<CompiledVoice>,
    pub global_orc: String,
    pub global_sco: String,
    next_id: u64,
}

impl Orchestra {
    pub fn reserve_id(&mut self) -> u64 {
        let id = if self.mixer_body.is_empty() {
            self.next_id
        } else {
            self.order.allocate(self.next_id, 1)
        };
        self.next_id = id + 1;
        id
    }
    /// Whether the pass has code for an effect or Send.
    pub fn compiled(&self, identity: &str, enabled: bool) -> bool {
        enabled
            || self
                .switches
                .as_ref()
                .is_some_and(|excluded| !excluded.contains(identity))
    }

    pub fn append_end_marker(&mut self) -> u64 {
        let id = self.reserve_id();
        self.body.push_str(&instrument(
            &id.to_string(),
            "untitled",
            "event \"e\", 0, 0, 0.1",
        ));
        id
    }
}

impl Orchestra {
    fn register_parameters(
        &mut self,
        parameters: &[crate::project::mixer::Parameter],
        disk: bool,
        private: bool,
    ) {
        for p in parameters {
            let control = &p.automation;
            let symbol = format!("gk_blue_auto{}", self.parameter_base);
            self.parameter_base += 1;
            let value = if control.enabled {
                control.value_at(self.start)
            } else {
                control.fixed
            };
            if disk && control.enabled && control.points.len() > 1 {
                self.curves
                    .push((symbol.clone(), p.name.clone(), control.clone()));
            }
            let destination = if private {
                &mut self.prelude
            } else {
                routing::control(
                    &mut self.live_parameter_init,
                    &symbol,
                    &blue_number(control.fixed),
                    true,
                );
                &mut self.parameter_init
            };
            routing::control(destination, &symbol, &blue_number(value), !disk);
        }
    }

    fn register_string_channels(
        &mut self,
        channels: Vec<(String, String)>,
        disk: bool,
    ) -> Result<(), CompileError> {
        use std::fmt::Write;
        for (object_name, value) in channels {
            if value.contains(['\r', '\n']) {
                return Err(CompileError::new(
                    PATH,
                    "String channel value cannot contain newlines.",
                ));
            }
            let channel_name = format!("gS_blue_str{}", self.string_channel_base);
            self.string_channel_base += 1;
            let escaped = value.replace('"', r#"\""#);
            writeln!(self.string_init, "{channel_name} = \"{escaped}\"").unwrap();
            if !disk {
                writeln!(
                    self.string_init,
                    "{channel_name} chnexport \"{channel_name}\", 3"
                )
                .unwrap();
            }
            writeln!(self.live_string_init, "{channel_name} = \"{escaped}\"").unwrap();
            writeln!(
                self.live_string_init,
                "{channel_name} chnexport \"{channel_name}\", 3"
            )
            .unwrap();
            self.string_channels
                .push(super::playback::StringChannelBinding {
                    object_name,
                    value,
                    channel_name,
                });
        }
        Ok(())
    }

    pub fn finish_mixer(
        &mut self,
        lines: &mut Vec<String>,
        duration: &mut f64,
    ) -> Result<(), CompileError> {
        // Shared playback uses a negative p3 to keep helpers alive until
        // the engine stops. Only a finite render has a tail to extend.
        let helper_duration = if *duration < 0. {
            *duration
        } else {
            *duration + self.extra
        };
        if !helper_duration.is_finite() {
            return Err(CompileError::new(PATH, "Invalid mixer duration."));
        }
        let mixer = if self.mixer_body.is_empty() {
            None
        } else {
            Some(self.mixer_address(self.curves.len(), false)?)
        };
        self.finish_always(lines, helper_duration);
        if let Some(address) = mixer {
            *duration = helper_duration;
            lines.push(address.event(*duration));
        }
        self.emit_automation(lines, *duration)?;
        if let Some(address) = mixer {
            self.append_mixer(address);
        }
        Ok(())
    }
    pub fn finish_live_mixer(&mut self, score: &mut String) -> Result<(), CompileError> {
        if self.mixer_body.is_empty() {
            return self.live_always(score);
        }
        let address = self.mixer_address(0, true)?;
        self.live_always(score)?;
        score.push_str(&address.live_event());
        self.append_mixer(address);
        Ok(())
    }

    fn append_mixer(&mut self, address: MixerAddress) {
        self.body.push_str(self.mixer_prefix);
        let header = address.header();
        self.live_mixer = self
            .live_mixer
            .take()
            .map(|layout| layout.with_header(self.body.len(), &header));
        self.body.push_str(&header);
        self.body.push_str(&self.mixer_body);
    }
}
pub(super) struct OutputLayout<'a> {
    pub count: u32,
    pub mono_tracks: &'a std::collections::HashSet<String>,
    pub emit_metering: bool,
    /// Compile switched-off effects and Sends for an engine pass.
    pub switches: bool,
    /// Replace the code of effects that are off with passthroughs.
    pub stub: bool,
    /// The project's global orchestra, for the opcodes it defines.
    pub definitions: &'a str,
}

pub(super) fn render(
    arrangement: &Arrangement,
    mixer: &Mixer,
    opcodes: OpcodeCompilation,
    layout: OutputLayout<'_>,
    disk: bool,
    start: f64,
    shared: bool,
) -> Result<Orchestra, CompileError> {
    let count = layout.count;
    let mut orc = Orchestra {
        next_id: 1,
        shared,
        start,
        switches: layout.switches.then(Default::default),
        stub: layout.stub,
        opcodes,
        ..Default::default()
    };
    let mut globals = Vec::new();
    let mut first_blue_x7 = true;
    let mut scores = Vec::new();
    for assignment in arrangement.iter() {
        if !assignment.enabled {
            if mixer.enabled {
                orc.order.reserve(assignment.number(), &assignment.id);
            }
            continue;
        }
        let id = assignment.id.as_str();
        let number = assignment.number();
        let named = id.starts_with(|c: char| c.is_ascii_alphabetic())
            && id.chars().all(|c| c == '_' || c.is_ascii_alphanumeric());
        if number.is_none() && !named {
            return Err(CompileError::new(
                PATH,
                "Expected one numeric or named instrument ID.",
            ));
        }
        orc.next_id = orc.next_id.max(u64::from(number.unwrap_or(0)) + 1);

        let source = &assignment.instrument;
        if assignment.private && source.requires_string_channels() {
            return Err(CompileError::new(
                PATH,
                "File selector requires a string channel.",
            ));
        }
        if source.scripted() {
            return Err(CompileError::new(
                PATH,
                "Script instrument requires an external runtime.",
            ));
        }
        if mixer.enabled && id == "BlueMixer" {
            return Err(CompileError::new(PATH, "Reserved mixer instrument name."));
        }
        if !assignment.private {
            orc.register_string_channels(source.string_channels(), disk)?;
            orc.register_parameters(source.parameters(), disk, false);
        }
        if !source.global_sco.is_empty() {
            scores.push(assignment.expand_target(&source.global_sco));
        }
        if !source.global_orc.is_empty() {
            globals.push(assignment.expand_target(&source.global_orc));
        }
        orc.add_always(
            id,
            &source.always_on,
            assignment.track.as_deref(),
            mixer,
            count,
        )?;
        let generated;
        let body = if let Some(voice) = &source.blue_x7 {
            use crate::project::blue_x7::BlueX7;
            let base = orc.parameter_base;
            globals.push(BlueX7::global(base, first_blue_x7));
            first_blue_x7 = false;
            orc.register_parameters(voice.parameters(), disk, false);
            orc.add_always(
                id,
                &BlueX7::coordinator(base),
                assignment.track.as_deref(),
                mixer,
                count,
            )?;
            generated = voice.instrument(base);
            &generated
        } else {
            &source.text
        };
        if mixer.enabled {
            if body.is_empty() {
                orc.order.reserve(number, id);
            } else {
                orc.order.declare(number, id);
            }
        }
        if !body.is_empty() {
            let text = routing::rewrite(
                &assignment.expand_target(body),
                id,
                assignment.track.as_deref(),
                mixer,
                count,
            )?;
            let mut block = instrument(id, &source.name, &text);
            if shared {
                wrap_shared(&mut block);
            }
            orc.body.push_str(&block);
            if let Some(site) = assignment.voice {
                orc.voices.push(CompiledVoice {
                    id: id.to_owned(),
                    site,
                    block,
                });
            }
        }
    }
    orc.global_sco = scores.join("\n");
    orc.live_global_orc = globals.join("\n");
    orc.global_orc = process_globals(&orc.live_global_orc)?;
    if mixer.enabled {
        orc.order.globals(layout.definitions)?;
        orc.order.globals(&orc.global_orc)?;
        routing::generate(&mut orc, mixer, layout, disk)?;
    } else {
        orc.prelude = format!(
            "{}{}",
            orc.string_init,
            std::mem::take(&mut orc.parameter_init)
        );
        orc.live_prelude = format!(
            "{}{}",
            orc.live_string_init,
            std::mem::take(&mut orc.live_parameter_init)
        );
        if !orc.live_prelude.is_empty() {
            orc.live_prelude.insert(0, '\n');
        }
    }
    // CompileData allocates private controls after the complete mixer.
    orc.parameter_base += mixer.control_count();
    for assignment in arrangement.iter().filter(|a| a.private) {
        orc.register_parameters(assignment.instrument.parameters(), disk, true);
    }
    Ok(orc)
}

pub(super) const SHARED_VOICE_PREFIX: &str = "iBlueSharedClock = p2\niBlueSharedDuration = p3\np2, p3 blueSharedVoice p1, iBlueSharedClock, iBlueSharedDuration\n";
pub(super) const SHARED_VOICE_SUFFIX: &str =
    "p2, p3 blueSharedTime iBlueSharedClock, iBlueSharedDuration\n";

fn instrument(id: &str, name: &str, text: &str) -> String {
    let name = name.replace("\r\n", " ").replace(['\r', '\n'], " ");
    let mut out = format!("\tinstr {id}\t;{name}\n");
    append_body(&mut out, text);
    out
}

fn append_body(out: &mut String, text: &str) {
    out.push_str(text);
    if !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.ends_with("\n\n") {
        out.push('\n');
    }
    out.push_str("\tendin\n\n");
}

/// Instrument globals recognize Blue's pre and once sections. Project
/// globals are verbatim. An incomplete command cannot silently lose its body.
fn process_globals(input: &str) -> Result<String, CompileError> {
    let mut lines = input.split('\n');
    let mut pre = Vec::new();
    let mut ordinary = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    while let Some(line) = lines.next() {
        let Some(command) = line
            .trim()
            .strip_prefix(";[")
            .and_then(|s| s.strip_suffix("]{"))
        else {
            ordinary.push(line.to_string());
            continue;
        };
        let mut body = Vec::new();
        loop {
            let line = lines
                .next()
                .ok_or_else(|| CompileError::new(PATH, "Unterminated global orchestra command."))?;
            if line.trim_start().starts_with(";}") {
                break;
            }
            body.push(line);
        }
        let text = body.join("\n");
        match command {
            "pre" => pre.push(text),
            "once" => {
                if seen.insert(text.clone()) {
                    ordinary.push(text);
                }
            }
            _ => {
                return Err(CompileError::new(
                    PATH,
                    format!("Unknown global orchestra command {command:?}."),
                ));
            }
        }
    }
    pre.extend(ordinary);
    let mut out = pre.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    Ok(out)
}

fn wrap_shared(block: &mut String) {
    let prefix = block.find('\n').unwrap() + 1;
    block.insert_str(prefix, SHARED_VOICE_PREFIX);
    block.insert_str(block.len() - "\tendin\n\n".len(), SHARED_VOICE_SUFFIX);
}
