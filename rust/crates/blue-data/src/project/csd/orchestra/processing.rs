//! One render-local allocator for ordered gate, parameter and effect numbers.
use super::{
    CompileError, Orchestra,
    routing::{control, error},
};
use crate::project::{
    format::blue_number as number,
    mixer::{Automation, Channel, Effect, Entry},
    opcode::OpcodeCompilation,
};
use std::{
    collections::{BTreeMap, HashMap},
    fmt::Write,
};

#[derive(Default)]
pub(super) struct Processing {
    disk: bool,
    gate: usize,
    effect: usize,
    parameter: usize,
    pub names: BTreeMap<String, String>,
    pub params: String,
    pub live_params: String,
}

impl Processing {
    // A send precedes its owner's output in gate order, even at a post-fader tap.
    // Propagate each solo both up and down the routing DAG without opening siblings.
    pub fn plan(
        channels: &[&Channel],
        sources: usize,
        outputs: &[usize],
        o: &mut Orchestra,
        disk: bool,
    ) -> Result<Self, CompileError> {
        let last = channels.len() - 1;
        let mut targets = vec![Vec::new(); channels.len()];
        for (i, c) in channels.iter().enumerate() {
            for entry in c.chains.iter().flatten() {
                if let Entry::Send(send) = entry
                    && send.enabled
                {
                    let target = if send.target.is_empty() {
                        "Master"
                    } else {
                        &send.target
                    };
                    let Some(j) = (sources..=last).find(|&j| channels[j].name == target) else {
                        return Err(error("Missing send target."));
                    };
                    if j <= i {
                        return Err(error("Cyclic or backwards send."));
                    }
                    targets[i].push(j);
                }
            }
            if i != last {
                targets[i].push(outputs[i]);
            }
        }
        let mut selected = vec![!channels[..last].iter().any(|c| c.solo); channels.len()];
        let mut reaches_solo = vec![false; channels.len()];
        for i in 0..last {
            selected[i] |= channels[i].solo;
            if selected[i] && !channels[i].muted {
                for &j in &targets[i] {
                    selected[j] = true;
                }
            }
        }
        for i in (0..last).rev() {
            reaches_solo[i] = !channels[i].muted
                && (channels[i].solo || targets[i].iter().any(|&j| reaches_solo[j]));
        }
        for (i, list) in targets.iter().enumerate() {
            for &j in list {
                o.gates.push(u8::from(
                    !channels[i].muted && (selected[i] || reaches_solo[j]),
                ));
            }
        }
        o.gates
            .push(u8::from(!channels[last].muted && selected[last]));
        Ok(Self {
            disk,
            parameter: o.parameter_base,
            ..Self::default()
        })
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
        control(&mut self.live_params, &name, &number(fixed), true);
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
        bus: &[String],
        body: &mut String,
    ) -> Result<(), CompileError> {
        let mut post = String::new();
        for (index, chain) in c.chains.iter().enumerate() {
            let dst = if index == 0 { &mut *body } else { &mut post };
            for entry in chain {
                match entry {
                    Entry::Effect(fx) if fx.enabled && !fx.code.is_empty() => {
                        let id = self.effect;
                        self.effect += 1;
                        let udo = effect_udo(fx, id, bus.len(), &self.names, &mut o.opcodes)?;
                        o.effect_opcodes.push_str(&udo);
                        let args = bus.join(", ");
                        if fx.modern {
                            writeln!(dst, "{args} = blueEffect{id}({args})").unwrap();
                        } else {
                            writeln!(dst, "{args}\tblueEffect{id}\t{args}").unwrap();
                        }
                    }
                    Entry::Effect(_) => {}
                    Entry::Send(send) => {
                        let amount = self.names[&send.id].clone();
                        if !send.enabled {
                            continue;
                        }
                        let target = if send.target.is_empty() {
                            "Master"
                        } else {
                            &send.target
                        };
                        let target = super::routing::alias(target);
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
        let param = &self.names[&c.ids[0]];
        writeln!(body, "ktempdb = ampdb({param})").unwrap();
        for v in bus {
            writeln!(body, "{v} *= ktempdb").unwrap();
        }
        body.push_str(&post);
        Ok(())
    }
}
fn effect_udo(
    fx: &Effect,
    id: usize,
    width: usize,
    names: &BTreeMap<String, String>,
    opcodes: &mut OpcodeCompilation,
) -> Result<String, CompileError> {
    if fx.inputs != width as i64 || fx.outputs != width as i64 {
        return Err(error("Effect widths must match the mixer."));
    }
    if fx.interface.requires_string_channels() {
        return Err(error("Effect file selector requires a string channel."));
    }
    let mut bindings = HashMap::with_capacity(fx.parameters.len());
    for p in &fx.parameters {
        if !p.name.is_empty() {
            bindings.entry(p.name.as_str()).or_insert(&names[&p.id]);
        }
    }
    let mut code = fx.interface.expand_bound(&fx.code, |key| {
        bindings.get(key).map(|name| (*name).clone())
    });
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
