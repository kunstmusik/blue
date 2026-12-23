//! Ordered assignments and render-local temporary instruments.
mod always;
mod automation;
mod manual;
mod processing;
mod routing;
use super::{CompileError, MeterBindingMap};
use crate::project::{
    format::blue_number, instrument::Arrangement, mixer::Mixer, opcode::OpcodeCompilation,
};
pub(in crate::project) use routing::{calls as mixer_calls, track_clip_output};

const PATH: &str = "/blueData/arrangement/instrumentAssignment";

#[derive(Default)]
pub(super) struct Orchestra {
    always: Vec<(String, String)>,
    pub prelude: String,
    pub parameter_base: usize,
    pub parameter_init: String,
    pub manual_channels: std::collections::HashSet<String>,
    pub live_parameter_init: String,
    pub live_global_orc: String,

    pub opcodes: OpcodeCompilation,
    pub effect_opcodes: String,
    pub live_prelude: String,
    pub gates: Vec<u8>,
    pub meter_binding_map: Option<MeterBindingMap>,
    mixer_body: String,
    pub(super) live_mixer: Option<super::live_mixer::Layout>,
    extra: f64,
    start: f64,
    shared: bool,
    curves: Vec<(String, String, crate::project::mixer::Automation)>,
    pub body: String,
    pub global_orc: String,
    pub global_sco: String,
    next_id: u64,
}

impl Orchestra {
    pub fn reserve_id(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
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
        self.finish_always(lines, helper_duration);
        if !self.mixer_body.is_empty() {
            *duration = helper_duration;
            lines.push(format!("i\"BlueMixer\"\t0.0\t{}", blue_number(*duration)));
        }
        self.emit_automation(lines, *duration)?;
        self.live_mixer = self
            .live_mixer
            .take()
            .map(|layout| layout.offset(self.body.len()));
        self.body.push_str(&self.mixer_body);
        Ok(())
    }
    pub fn finish_live_mixer(&mut self, score: &mut String) -> Result<(), CompileError> {
        self.live_always(score)?;
        if !self.mixer_body.is_empty() {
            score.push_str("i \"BlueMixer\" 0 36000\n");
            self.body.push_str(&self.mixer_body);
        }
        Ok(())
    }
}
pub(super) struct OutputLayout<'a> {
    pub count: u32,
    pub mono_tracks: &'a std::collections::HashSet<String>,
    pub emit_metering: bool,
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
        opcodes,
        ..Default::default()
    };
    let mut globals = Vec::new();
    let mut first_blue_x7 = true;
    let mut scores = Vec::new();
    for assignment in arrangement.iter() {
        if !assignment.enabled {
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
        if source.requires_string_channels() {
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
        let parameter_base = orc.parameter_base;
        if !assignment.private {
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
            if !disk && !assignment.private {
                orc.manual_channels.extend(
                    (base..)
                        .zip(voice.parameters())
                        .filter(|(_, parameter)| !parameter.automation.enabled)
                        .map(|(index, _)| format!("gk_blue_auto{index}")),
                );
            }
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
        if !disk
            && !assignment.private
            && source.has_widgets()
            && source.always_on.is_empty()
            && source.global_orc.is_empty()
            && source.global_sco.is_empty()
            && let Some(gains) = manual::oscillator_gains(body)
        {
            let owner_channels = parameter_base..parameter_base + source.parameters().len();
            orc.manual_channels.extend(
                gains
                    .into_iter()
                    .filter(|channel| {
                        channel
                            .strip_prefix("gk_blue_auto")
                            .and_then(|index| index.parse::<usize>().ok())
                            .is_some_and(|index| owner_channels.contains(&index))
                    })
                    .map(str::to_owned),
            );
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
        }
    }
    orc.global_sco = scores.join("\n");
    orc.live_global_orc = globals.join("\n");
    orc.global_orc = process_globals(&orc.live_global_orc)?;
    if mixer.enabled {
        routing::generate(&mut orc, mixer, layout, disk)?;
    } else {
        orc.prelude = std::mem::take(&mut orc.parameter_init);
        orc.live_prelude = std::mem::take(&mut orc.live_parameter_init);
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
    let mut out = format!("\tinstr {id}\t;{name}\n{text}");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.ends_with("\n\n") {
        out.push('\n');
    }
    out.push_str("\tendin\n\n");
    out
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
