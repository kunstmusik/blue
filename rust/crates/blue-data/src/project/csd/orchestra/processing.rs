//! One render-local allocator for ordered gate, parameter and effect numbers.
use super::{
    CompileError, Orchestra, manual,
    routing::{control, error},
};
use crate::project::{
    format::blue_number as number,
    mixer::{
        Automation, Channel, Effect, Entry,
        gates::{ChannelRoutes, compute_for_channels, target_name},
    },
    opcode::OpcodeCompilation,
};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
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
    pub fn plan(
        channels: &[&Channel],
        routes: &[ChannelRoutes],
        sources: usize,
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
        o.gates = compute_for_channels(channels, routes).gates;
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
    ) -> Result<usize, CompileError> {
        let mut post = String::new();
        for (index, chain) in c.chains.iter().enumerate() {
            let dst = if index == 0 { &mut *body } else { &mut post };
            for entry in chain {
                match entry {
                    Entry::Effect(fx) if fx.enabled && !fx.code.is_empty() => {
                        let id = self.effect;
                        self.effect += 1;
                        let udo = effect_udo(
                            fx,
                            id,
                            bus.len(),
                            &self.names,
                            &mut o.opcodes,
                            (!self.disk).then_some(&mut o.manual_channels),
                        )?;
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
                        let target = super::routing::alias(target_name(&send.target));
                        let gate = self.output_gate();
                        if !self.disk {
                            o.manual_channels.insert(amount.clone());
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
        if !self.disk {
            o.manual_channels.insert(param.clone());
        }
        writeln!(body, "ktempdb = ampdb({param})").unwrap();
        for v in bus {
            writeln!(body, "{v} *= ktempdb").unwrap();
        }
        let post_start = body.len();
        body.push_str(&post);
        Ok(post_start)
    }
}
fn effect_udo(
    fx: &Effect,
    id: usize,
    width: usize,
    names: &BTreeMap<String, String>,
    opcodes: &mut OpcodeCompilation,
    manual_channels: Option<&mut HashSet<String>>,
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
    if let Some(channels) = manual_channels
        && let Some(gains) = manual::effect_gains(&code, width)
    {
        channels.extend(
            gains
                .into_iter()
                .filter(|gain| bindings.values().any(|channel| channel.as_str() == *gain))
                .map(str::to_owned),
        );
    }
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
                None,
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
