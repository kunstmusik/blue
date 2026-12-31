//! One render-local allocator for ordered gate, parameter and effect numbers.
use super::{
    CompileError, Orchestra,
    routing::{control, error},
};
use crate::project::{
    csd::{EFFECT_FAILED, LiveMixerGain, playback::gates},
    format::blue_number as number,
    mixer::{
        Automation, Channel, Effect, Entry, Mixer,
        gates::{ChannelRoutes, target_name},
    },
    opcode::OpcodeCompilation,
};
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap},
    fmt::Write,
};

#[derive(Default)]
pub(super) struct Processing {
    disk: bool,
    gate: usize,
    effect: usize,
    /// The next gate of an effect switch, after every route gate.
    switch: usize,
    /// Flags and one-shot instruments for effects that are off.
    pub flags: String,
    pub probes: String,
    parameter: usize,
    pub names: BTreeMap<String, String>,
    pub params: String,
    pub live_params: String,
}

impl Processing {
    pub fn plan(
        routes: &[ChannelRoutes],
        mixer: &Mixer,
        sources: usize,
        width: usize,
        definitions: &str,
        o: &mut Orchestra,
        disk: bool,
    ) -> Result<Self, CompileError> {
        for (i, routes) in routes.iter().enumerate() {
            for &target in &routes.sends {
                // Only submix and Master buses may receive emitted sends.
                let Some(target) = target.filter(|&target| target >= sources) else {
                    return Err(error("Missing send target."));
                };
                if target <= i {
                    return Err(error("Cyclic or backwards send."));
                }
            }
        }
        let channels = gates::ordered_channels(mixer);
        let definitions = format!("{definitions}\n{}\n{}", o.global_orc, o.opcodes.render());
        // A Send or effect that is off can't break Play. One the pass can't
        // compile is left out, so it only waits for the next Play.
        if let Some(excluded) = &mut o.switches {
            for (i, (kind, channel)) in channels.iter().enumerate() {
                let owner = gates::channel_identity(kind, channel);
                for (chain, tap) in channel.chains.iter().zip(["pre", "post"]) {
                    for (position, entry) in chain.iter().enumerate() {
                        match entry {
                            Entry::Send(send) if !send.enabled => {
                                let target = channels
                                    .iter()
                                    .position(|(_, c)| c.name == target_name(&send.target));
                                if !target.is_some_and(|t| t >= sources && t > i) {
                                    excluded.insert(gates::send_identity(&send.id));
                                }
                            }
                            Entry::Effect(fx)
                                if !fx.enabled && !fx.can_switch_on(width, &definitions) =>
                            {
                                excluded.insert(format!("effect:{owner}:{tap}:{position}"));
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        let (mut values, switch) =
            gates::initial(&channels, &|id, enabled| o.compiled(id, enabled));
        if o.switches.is_none() {
            values.truncate(switch);
        }
        o.gates = values;
        Ok(Self {
            disk,
            switch,
            parameter: o.parameter_base,
            ..Self::default()
        })
    }
    /// An effect that is off initializes nothing until its gate first
    /// opens. A one-shot instrument tries its init first, so a failure ends
    /// that instrument alone and the dry signal goes on.
    fn deferred_effect(
        &mut self,
        dst: &mut String,
        modern: bool,
        id: usize,
        gate: usize,
        bus: &[String],
        wet: &[String],
    ) {
        let (open, fade) = (format!("kBlueOpen{id}"), format!("kBlueFade{id}"));
        write!(
            dst,
            "{open} init 0\n{fade} init 0\nkBlueAsked{id} init 0\nkBlueTold{id} init 0\n\
             if kMixGateState_{gate} > 0 then\n\
             if kBlueAsked{id} == 0 then\n\
             kBlueAsked{id} = 1\n\
             schedulek \"BlueFxProbe{id}\", 0, 1\n\
             endif\n\
             if gkBlueFxTried{id} == 1 && gkBlueFxReady{id} == 0 && kBlueTold{id} == 0 then\n\
             kBlueTold{id} = 1\n\
             printsk \"{EFFECT_FAILED}\\n\"\n\
             endif\n\
             if {open} == 0 && gkBlueFxReady{id} == 1 then\n\
             {open} = 1\n\
             reinit BLUEOPEN{id}\n\
             endif\n\
             BLUEOPEN{id}:\n\
             if i({open}) == 0 igoto BLUESKIP{id}\n\
             if {open} == 0 kgoto BLUESKIP{id}\n"
        )
        .unwrap();
        write_call(dst, modern, id, &wet.join(", "), &bus.join(", "));
        write!(
            dst,
            "BLUESKIP{id}:\nrireturn\nendif\n\
             {fade} += limit(kMixGateState_{gate} * {open} - {fade}, -kMixGateStep, kMixGateStep)\n\
             if {fade} > 0 && kMixGateState_{gate} > 0 then\n"
        )
        .unwrap();
        crossfade(dst, bus, wet, &fade);
        dst.push_str("endif\n");
        writeln!(
            self.flags,
            "gkBlueFxTried{id} init 0\ngkBlueFxReady{id} init 0"
        )
        .unwrap();
        let silent = vec!["aBlueSilent"; bus.len()].join(", ");
        // `turnoff` ends the instance before it performs a single block.
        let mut probe = format!("turnoff\naBlueSilent = 0\ngkBlueFxTried{id} init 1\n");
        write_call(&mut probe, modern, id, &wet.join(", "), &silent);
        writeln!(probe, "gkBlueFxReady{id} init 1").unwrap();
        write!(self.probes, "\n\n\tinstr BlueFxProbe{id}\n{probe}\tendin").unwrap();
    }

    pub fn output_gate(&mut self) -> usize {
        let current = self.gate;
        self.gate += 1;
        current
    }
    fn parameter(&mut self, o: &mut Orchestra, id: &str, label: &str, a: &Automation, fixed: f64) {
        let name = format!("gk_blue_auto{}", self.parameter);
        self.parameter += 1;
        let value = if a.enabled {
            a.value_at(o.start)
        } else {
            fixed
        };
        if self.disk && a.enabled && a.points.len() > 1 {
            o.curves.push((name.clone(), label.to_owned(), a.clone()));
        }
        control(&mut self.params, &name, &number(value), !self.disk);
        // Blue Live ignores the time curve and initializes automated controls
        // from the parameter's fixed value. Manual mixer overrides are separate.
        let live = if a.enabled { a.fixed } else { fixed };
        control(&mut self.live_params, &name, &number(live), true);
        self.names.insert(id.into(), name);
    }
    pub fn register(&mut self, o: &mut Orchestra, c: &Channel, pan: bool) {
        c.visit_controls(pan, |id, label, fixed, automation| {
            self.parameter(o, id, label, automation, fixed);
        });
    }
    pub fn apply_channel(
        &mut self,
        o: &mut Orchestra,
        c: &Channel,
        owner: &str,
        bus: &[String],
        body: &mut String,
    ) -> Result<[usize; 2], CompileError> {
        let mut post = String::new();
        for (index, chain) in c.chains.iter().enumerate() {
            let dst = if index == 0 { &mut *body } else { &mut post };
            let tap = ["pre", "post"][index];
            for (position, entry) in chain.iter().enumerate() {
                match entry {
                    Entry::Effect(fx) if !fx.code.is_empty() => {
                        let identity = format!("effect:{owner}:{tap}:{position}");
                        if !o.compiled(&identity, fx.enabled) {
                            continue;
                        }
                        let id = self.effect;
                        let udo = if o.stub && !fx.enabled {
                            passthrough_udo(fx, id, bus.len(), &self.names)
                        } else {
                            effect_udo(fx, id, bus.len(), &self.names, &mut o.opcodes)
                        }?;
                        self.effect += 1;
                        if !fx.enabled {
                            o.closed_effects.push(identity);
                        }
                        o.effect_opcodes.push_str(&udo);
                        let args = bus.join(", ");
                        if o.switches.is_none() {
                            write_call(dst, fx.modern, id, &args, &args);
                            continue;
                        }
                        // Closed, the dry signal passes and the call is
                        // skipped. In between, the two are crossfaded.
                        let gate = self.switch;
                        self.switch += 1;
                        let wet: Vec<_> = (0..bus.len())
                            .map(|lane| format!("aBlueWet{id}_{lane}"))
                            .collect();
                        if fx.enabled {
                            writeln!(dst, "if kMixGateState_{gate} > 0 then").unwrap();
                            write_call(dst, fx.modern, id, &wet.join(", "), &args);
                            crossfade(dst, bus, &wet, &format!("kMixGateState_{gate}"));
                            dst.push_str("endif\n");
                        } else {
                            self.deferred_effect(dst, fx.modern, id, gate, bus, &wet);
                        }
                    }
                    Entry::Effect(_) => {}
                    Entry::Send(send) => {
                        let amount = self.names[&send.id].clone();
                        if !o.compiled(&gates::send_identity(&send.id), send.enabled) {
                            continue;
                        }
                        let target = super::routing::alias(target_name(&send.target));
                        let gate = self.output_gate();
                        if !self.disk {
                            writeln!(dst, "kMixSendGain = {amount} * kMixGateState_{gate}")
                                .unwrap();
                        }
                        for (j, var) in bus.iter().enumerate() {
                            let gain = if self.disk {
                                let suffix = if o.gates[gate] == 0 { " * 0" } else { "" };
                                format!("({var} * {amount}){suffix}")
                            } else {
                                format!("{var} * kMixSendGain")
                            };
                            writeln!(dst, "ga_bluesub_{target}_{j}\t+=\t{gain}").unwrap();
                        }
                    }
                }
            }
        }
        let pre_end = body.len();
        let param = &self.names[&c.ids[0]];
        writeln!(body, "ktempdb = ampdb({param})").unwrap();
        for v in bus {
            writeln!(body, "{v} *= ktempdb").unwrap();
        }
        let post_start = body.len();
        body.push_str(&post);
        Ok([pre_end, post_start])
    }
}
fn crossfade(dst: &mut String, dry: &[String], wet: &[String], amount: &str) {
    for (dry, wet) in dry.iter().zip(wet) {
        writeln!(dst, "{dry} = {dry} + ({wet} - {dry}) * {amount}").unwrap();
    }
}

/// Opcodes whose init acts outside the instrument, so running it once to try
/// it and again to sound it would do the thing twice or fail the second time.
/// Names are those of Csound 7.1, matched as it matches them, followed by the
/// older spellings it still accepts. Writes to global variables, channels and
/// tables are not listed.
const ONCE_ONLY: &[&str] = &[
    // Commands and code.
    "system",
    "systemi",
    "system_i",
    "exitnow",
    "exitnowk",
    "compileorc",
    "compilestr",
    "compilecsd",
    "evalstr",
    "readscore",
    // Instances, events and the running score.
    "create",
    "createinstr",
    "getinstance",
    "delete",
    "splice",
    "remove",
    "alwayson",
    "connect",
    "schedule",
    "nstance",
    "play",
    "eventi",
    "event_i",
    "scorelinei",
    "scoreline_i",
    "turnon",
    "turnoff2i",
    "turnoff2_i",
    "unschedule",
    "unscheduleall",
    "setscorepos",
    "rewindscore",
    "stmaddcondedge",
    "stmaddedge",
    "stmaddnode",
    "stmadvance",
    "stmcall",
    "stmcompile",
    "stmcreate",
    "stmdelete",
    "stmevent",
    "stminstance",
    "stmonenter",
    "stmonexit",
    "stmpause",
    "stmrecall",
    "stmreset",
    "stmresume",
    "stmtick",
    // Shared counters and stacks.
    "count",
    "counti",
    "count_i",
    "cntreset",
    "cntReset",
    "cntdelete",
    "cntDelete",
    "cntdeletei",
    "cntDelete_i",
    "push",
    "pop",
    "push_f",
    "pop_f",
    "stack",
    // Ports, devices, windows and one-time setup.
    "oscinit",
    "OSCinit",
    "oscinitm",
    "OSCinitM",
    "sockrecv",
    "sockrecvs",
    "stsend",
    "websocket",
    "remoteport",
    "insremot",
    "insglobal",
    "midremot",
    "midglobal",
    "serialbegin",
    "serialBegin",
    "serialend",
    "serialEnd",
    "serialflush",
    "serialFlush",
    "serialwritei",
    "serialWrite_i",
    "arduinostart",
    "arduinoStart",
    "arduinostop",
    "arduinoStop",
    "JackoInit",
    "FLpanel",
    "FLrun",
    "zakinit",
    "vco2init",
    "ftfree",
    "imagefree",
    // Output written at init.
    "fouti",
    "foutir",
    "fprints",
    "writescratch",
    // MIDI and other messages sent, and controllers set, at init.
    "midiouti",
    "midiout_i",
    "noteon",
    "noteoff",
    "noteondur",
    "noteondur2",
    "midion",
    "midion2",
    "mrtmsg",
    "outic",
    "outipb",
    "outiat",
    "outipat",
    "outipc",
    "outic14",
    "initc7",
    "initc14",
    "initc21",
    "ctrlinit",
    "setctrl",
    "midifileopen",
    "midifileplay",
    "midifilepause",
    "midifilerewind",
    "midifileloop",
    "midifilemute",
    "midifiletempo",
    "fluidNote",
    "fluidCCi",
];

/// Python opcodes come in many arities and rates, so match them by family.
const PYTHON: &[&str] = &[
    "pyinit", "pyrun", "pycall", "pyeval", "pyexec", "pyassign", "pyl",
];

impl Effect {
    /// A closed gate still needs the effect definition when it can safely
    /// initialize. Mixer moves must preserve that pass's UDO order too.
    pub(in crate::project) fn can_switch_on(&self, width: usize, definitions: &str) -> bool {
        effect_source(self, width).is_ok() && !repeats_harm(self, definitions)
    }
}

/// Whether the effect, or an opcode it uses, names one of `ONCE_ONLY` or runs
/// Python.
fn repeats_harm(fx: &Effect, definitions: &str) -> bool {
    let code = fx.interface.expand_bound(&fx.code, |_| None);
    once_only(&code, &format!("{definitions}\n{}", fx.opcodes.render())).is_some()
}

/// The first opcode of `ONCE_ONLY` or Python that `code` runs, itself or
/// through an opcode of `definitions`.
fn once_only(code: &str, definitions: &str) -> Option<String> {
    let mut bodies: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut current = None;
    for line in definitions.lines() {
        let words = identifiers(line);
        match words.first().map(String::as_str) {
            Some("opcode") => current = words.get(1).cloned(),
            Some("endop") => current = None,
            _ => {
                if let Some(name) = &current {
                    bodies.entry(name.clone()).or_default().extend(words);
                }
            }
        }
    }
    let mut pending: Vec<String> = code.lines().flat_map(identifiers).collect();
    while let Some(word) = pending.pop() {
        if runs_once(&word) {
            return Some(word);
        }
        pending.extend(bodies.remove(&word).unwrap_or_default());
    }
    None
}

/// Whether `word` names one of `ONCE_ONLY` or a Python opcode.
pub(in crate::project) fn runs_once(word: &str) -> bool {
    ONCE_ONLY.contains(&word) || PYTHON.iter().any(|family| word.starts_with(family))
}

/// The names on a line of Csound, outside strings and comments.
fn identifiers(line: &str) -> Vec<String> {
    let mut code = String::with_capacity(line.len());
    let mut quoted = false;
    let mut previous = ' ';
    for c in line.chars() {
        if quoted {
            quoted = c != '"' || previous == '\\';
        } else if c == ';' || (c == '/' && previous == '/') {
            break;
        } else if c == '"' {
            quoted = true;
            code.push(' ');
        } else {
            code.push(c);
        }
        previous = c;
    }
    code.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

fn passthrough_udo(
    fx: &Effect,
    id: usize,
    width: usize,
    names: &BTreeMap<String, String>,
) -> Result<String, CompileError> {
    let mut stub = fx.clone();
    stub.code = (1..=width)
        .map(|lane| format!("aout{lane} = ain{lane}"))
        .collect::<Vec<_>>()
        .join("\n");
    stub.opcodes = Default::default();
    effect_udo(&stub, id, width, names, &mut OpcodeCompilation::default())
}

fn write_call(dst: &mut String, modern: bool, id: usize, outputs: &str, inputs: &str) {
    if modern {
        writeln!(dst, "{outputs} = blueEffect{id}({inputs})").unwrap();
    } else {
        writeln!(dst, "{outputs}\tblueEffect{id}\t{inputs}").unwrap();
    }
}
fn effect_source(fx: &Effect, width: usize) -> Result<Cow<'_, str>, CompileError> {
    if fx.inputs != width as i64 || fx.outputs != width as i64 {
        return Err(error("Effect widths must match the mixer."));
    }
    if !fx.interface.requires_string_channels() {
        return Ok(Cow::Borrowed(&fx.code));
    }
    // Ordinary renders have no live Mixer selector port. Electron expands
    // the token as a bare filename, which strcmpk cannot compile. Quote only
    // the closed comparison's verified literal before generic BSB expansion.
    let (_, label) = LiveMixerGain::cold_selector(fx)
        .ok_or_else(|| error("Effect file selector requires a string channel."))?;
    Ok(Cow::Owned(
        fx.code.replace("<filePath>", &format!(r#""{label}""#)),
    ))
}

fn effect_udo(
    fx: &Effect,
    id: usize,
    width: usize,
    names: &BTreeMap<String, String>,
    opcodes: &mut OpcodeCompilation,
) -> Result<String, CompileError> {
    let source = effect_source(fx, width)?;
    let mut bindings = HashMap::with_capacity(fx.parameters.len());
    for p in &fx.parameters {
        if !p.name.is_empty() {
            bindings.entry(p.name.as_str()).or_insert(&names[&p.id]);
        }
    }
    let mut code = fx
        .interface
        .expand_bound(&source, |key| bindings.get(key).map(|name| (*name).clone()));
    if code.contains('<') {
        // The effect's stored parameters also supply tokens that no widget
        // replaced, including tokens introduced by text widgets.
        for p in &fx.parameters {
            if let Some(name) = bindings.get(p.name.as_str()) {
                code = code.replace(&format!("<{}>", p.name), name);
            }
        }
    }
    // Effect::compileProcessingCode applies aliases after widget and parameter
    // expansion, which can introduce a reference to a local opcode.
    opcodes.append_effect(&fx.opcodes, &mut code);
    let name = fx.name.replace("\r\n", " ").replace(['\r', '\n'], " ");
    let comment = if name.is_empty() {
        String::new()
    } else {
        format!(" ; {name}")
    };
    let inputs = (1..=width).map(|i| format!("ain{i}")).collect::<Vec<_>>();
    let outputs = (1..=width)
        .map(|i| format!("aout{i}"))
        .collect::<Vec<_>>()
        .join(",");
    if !fx.modern {
        let types = "a".repeat(width);
        return Ok(format!(
            "\topcode blueEffect{id},{types},{types}{comment}\n\n{}\txin\n\n{}\n\nxout\t{outputs}\n\n\n\n\tendop\n",
            inputs.join(","),
            code
        ));
    }
    let types = if width == 1 {
        "a".to_string()
    } else {
        format!("({})", vec!["a"; width].join(","))
    };
    let mut text = format!(
        "opcode blueEffect{id}({}):{types}{comment}\n",
        inputs.join(", ")
    );
    for line in code.split('\n') {
        if !line.is_empty() {
            text.push_str("    ");
        }
        text.push_str(line);
        text.push('\n');
    }
    writeln!(text, "\n\n    xout\t{outputs}\nendop").unwrap();
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::xml::Element;

    #[test]
    fn expands_effect_widgets_before_using_the_parameter_fallback() {
        let bank = r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSliderBank">
            <objectName>b</objectName>
            <bsbObject type="blue.orchestra.blueSynthBuilder.BSBHSlider"><value>0.4</value></bsbObject>
        </bsbObject>"#;
        let alias = r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBTextField">
            <objectName>alias</objectName><value>&lt;b_0&gt;</value>
        </bsbObject>"#;
        let override_widget = r#"<bsbObject type="blue.orchestra.blueSynthBuilder.BSBTextField">
            <objectName>b_0</objectName><value>77</value>
        </bsbObject>"#;
        let parameter_names = BTreeMap::from([
            ("bound".to_owned(), "gk_blue_auto14".to_owned()),
            ("fallback".to_owned(), "gk_blue_auto20".to_owned()),
        ]);

        for (widgets, alias_value, direct_value) in [
            (format!("{alias}{bank}"), "gk_blue_auto14", "gk_blue_auto14"),
            (format!("{bank}{alias}"), "gk_blue_auto14", "gk_blue_auto14"),
            (format!("{alias}{bank}{override_widget}"), "77", "77"),
        ] {
            let xml = format!(
                r#"<effect><graphicInterface>{widgets}</graphicInterface>
                    <parameterList>
                        <parameter name="b_0" uniqueId="bound"/>
                        <parameter name="unbacked" uniqueId="fallback"/>
                    </parameterList>
                    <code>aout1 = ain1 * &lt;alias&gt; + &lt;b_0&gt; + &lt;unbacked&gt;</code>
                </effect>"#
            );
            let effect =
                Effect::read(&Element::parse(&xml).unwrap(), &mut Vec::new(), "fx").unwrap();
            let udo = effect_udo(
                &effect,
                0,
                2,
                &parameter_names,
                &mut OpcodeCompilation::default(),
            )
            .unwrap();
            assert!(
                udo.contains(&format!(
                    "aout1 = ain1 * {alias_value} + {direct_value} + gk_blue_auto20"
                )),
                "{udo}"
            );
        }
    }
}
