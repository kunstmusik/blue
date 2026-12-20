//! BlueX7 voice, descriptor reconciliation, and automation. Based on MIT instruments/blue-x7.ts and
//! parameter-catalog.ts at d88265794. Java's six operators each carry sync
//! and pitch sensitivity, but the renderer shares operator 1's controls.
mod target;
#[cfg(test)]
mod tests;
use super::{
    mixer::{Parameter, Resolution},
    xml::{Element, Issue, Result, Writer},
};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub(super) struct BlueX7 {
    pub name: String,
    pub enabled: bool,
    comment: String,
    post: String,
    params: Vec<Parameter>,
    slots: [Option<usize>; 155],
    sync: [i64; 6],
    pitch: [i64; 6],
}

#[derive(Clone, Debug)]
struct Control {
    key: String,
    label: String,
    min: i64,
    max: i64,
    value: i64,
    slot: Option<usize>,
}

const CONTROL_COUNT: usize = 151;
const COMMON: &[&str] = &["algorithm", "feedback", "keyTranspose", "operator"];
const LFO: &[&str] = &["speed", "delay", "PMD", "AMD", "wave", "sync"];
// Ordered XML tag, index relative to the first parameter for each operator.
const OPERATOR: &[(&str, usize)] = &[
    ("mode", 17),
    ("sync", 22),
    ("freqCoarse", 18),
    ("freqFine", 19),
    ("detune", 20),
    ("breakpoint", 8),
    ("curveLeft", 11),
    ("curveRight", 12),
    ("depthLeft", 9),
    ("depthRight", 10),
    ("keyboardRateScaling", 13),
    ("outputLevel", 16),
    ("velocitySensitivity", 15),
    ("modulationAmplitude", 14),
    ("modulationPitch", 23),
];
const POINT: &str = "envelopePoint";

impl Control {
    fn new(
        key: impl Into<String>,
        label: impl Into<String>,
        min: i64,
        max: i64,
        value: i64,
        slot: Option<usize>,
    ) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            min,
            max,
            value,
            slot,
        }
    }
    fn read(&self, param: &Element, fallback_id: &str) -> Result<Parameter> {
        for (key, default, expected) in [("min", 0.0, self.min), ("max", 1.0, self.max)] {
            let actual = match param.attr(key) {
                None => default,
                Some(_) => param.attr_number(key)?,
            };
            if actual != expected as f64 {
                return Err(param.unsupported("mismatched BlueX7 control domain"));
            }
        }
        if Resolution::read(param)?.text != "1" {
            return Err(param.unsupported("mismatched BlueX7 control resolution"));
        }
        if let Some(line) = param.one("line")
            && Resolution::read(line)?.text != "1"
        {
            return Err(line.unsupported("mismatched BlueX7 control resolution"));
        }
        Parameter::read(param, fallback_id)
    }

    fn reconcile(&self, persisted: Option<Parameter>, id: String) -> Parameter {
        let min = self.min as f64;
        let max = self.max as f64;
        let fixed = self.value as f64;
        let mut parameter = persisted.unwrap_or_else(|| {
            Parameter::from_control(id, self.key.clone(), min, max, fixed, Resolution::unit())
        });
        // The XML voice is canonical. A stale fixed cache cannot change it.
        parameter.automation.fixed = fixed;
        parameter.set_label(self.label.clone());
        parameter
    }
}

fn envelope(
    params: &mut Vec<Control>,
    node: &Element,
    op: Option<usize>,
    slot: usize,
) -> Result<()> {
    if node.many(POINT).count() != 4 {
        return Err(node.unsupported("incomplete BlueX7 envelope"));
    }
    for (i, e) in node.many(POINT).enumerate() {
        e.shape(&["x", "y"], &[], &[])?;
        let (key, label) = op.map_or(("pitchEnvelope".into(), ""), |o| {
            (format!("operator.{o}.envelope"), "Envelope ")
        });
        for (attr, suffix, name, index) in [
            ("x", "rate", "Rate", slot + i),
            ("y", "level", "Level", slot + i + 4),
        ] {
            params.push(Control::new(
                format!("{key}.{}.{suffix}", i + 1),
                format!("{label}{name} {}", i + 1),
                0,
                99,
                e.attr_int(attr, 0, 99)?,
                Some(index),
            ));
        }
    }
    Ok(())
}

impl BlueX7 {
    pub(super) fn read(node: &Element, _warnings: &mut Vec<Issue>, prefix: &str) -> Result<Self> {
        node.shape(
            &["type", "enabled"],
            &[
                "name",
                "comment",
                "algorithmCommonData",
                "lfoData",
                "operator",
                POINT,
                "csoundPostCode",
                "parameterList",
            ],
            &["operator", POINT],
        )?;
        let common = node.required("algorithmCommonData")?;
        common.shape(&[], COMMON, &["operator"])?;
        let lfo = node.required("lfoData")?;
        lfo.shape(&[], LFO, &[])?;
        if common.many("operator").count() != 6 || node.many("operator").count() != 6 {
            return Err(node.unsupported("incomplete BlueX7 operators"));
        }
        let mut sync = [0; 6];
        let mut pitch = [0; 6];
        let mut tags: Vec<_> = OPERATOR.iter().map(|t| t.0).collect();
        tags.push(POINT);
        for (i, o) in node.many("operator").enumerate() {
            o.shape(&[], &tags, &[POINT])?;
            sync[i] = o.required("sync")?.integer(0, 1)?;
            pitch[i] = o.required("modulationPitch")?.integer(0, 7)?;
        }
        let mut params = Vec::with_capacity(CONTROL_COUNT);
        for (i, (key, label, low, high, slot)) in [
            ("common.algorithm", "Algorithm", 1, 32, 134),
            ("common.feedback", "Feedback", 0, 7, 135),
            ("common.transpose", "Key Transpose", 0, 48, 144),
            ("common.oscillatorKeySync", "Oscillator Key Sync", 0, 1, 136),
            ("lfo.speed", "Speed", 0, 99, 137),
            ("lfo.delay", "Delay", 0, 99, 138),
            (
                "lfo.pitchModulationDepth",
                "Pitch Modulation Depth",
                0,
                99,
                139,
            ),
            (
                "lfo.amplitudeModulationDepth",
                "Amplitude Modulation Depth",
                0,
                99,
                140,
            ),
            ("lfo.wave", "Wave", 0, 5, 142),
            ("lfo.sync", "Key Sync", 0, 1, 141),
            (
                "lfo.pitchModulationSensitivity",
                "Pitch Modulation Sensitivity",
                0,
                7,
                143,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let value = match i {
                0..=2 => common.required(COMMON[i])?.integer(low, high)?,
                3 => sync[0],
                10 => pitch[0],
                _ => lfo.required(LFO[i - 4])?.integer(low, high)?,
            };
            params.push(Control::new(key, label, low, high, value, Some(slot)));
        }
        envelope(&mut params, node, None, 126)?;
        for (i, (o, flag)) in node
            .many("operator")
            .zip(common.many("operator"))
            .enumerate()
        {
            // DX7 transport slots count operators in reverse order.
            let base = 21 * (5 - i);
            envelope(&mut params, o, Some(i + 1), base)?;
            for (j, (key, label, min, max)) in [
                ("breakpoint", "Breakpoint", 0, 99),
                ("depthLeft", "Depth Left", 0, 99),
                ("depthRight", "Depth Right", 0, 99),
                ("curveLeft", "Curve Left", 0, 3),
                ("curveRight", "Curve Right", 0, 3),
                ("keyboardRateScaling", "Keyboard Rate Scaling", 0, 7),
                (
                    "amplitudeModulationSensitivity",
                    "Amplitude Modulation Sensitivity",
                    0,
                    3,
                ),
                ("velocitySensitivity", "Velocity Sensitivity", 0, 7),
                ("outputLevel", "Output Level", 0, 99),
                ("oscillatorMode", "Oscillator Mode", 0, 1),
                ("frequencyCoarse", "Frequency Coarse", 0, 31),
                ("frequencyFine", "Frequency Fine", 0, 99),
                ("detune", "Detune", -7, 7),
            ]
            .into_iter()
            .enumerate()
            {
                let tag = OPERATOR.iter().find(|t| t.1 == j + 8).unwrap().0;
                let value = o.required(tag)?.integer(min, max)?;
                params.push(Control::new(
                    format!("operator.{}.{key}", i + 1),
                    label,
                    min,
                    max,
                    value,
                    Some(base + j + 8),
                ));
            }
            params.push(Control::new(
                format!("operator.{}.enabled", i + 1),
                "Operator Enabled",
                0,
                1,
                flag.boolean()?.into(),
                None,
            ));
        }
        let mut persisted = HashMap::new();
        let mut ids = HashSet::new();
        if let Some(list) = node.one("parameterList") {
            list.shape(&[], &["parameter"], &["parameter"])?;
            // Reserve saved IDs before filling any gaps in the list.
            for p in list.many("parameter") {
                if let Some(id) = p.attr("uniqueId")
                    && !ids.insert(id.to_owned())
                {
                    return Err(p.unsupported("duplicate BlueX7 parameter identity"));
                }
                if persisted.insert(p.require_attr("name")?, p).is_some() {
                    return Err(p.unsupported("duplicate BlueX7 parameter descriptor"));
                }
            }
        }
        let mut slots = [None; 155];
        let mut parameters = Vec::with_capacity(params.len());
        for (i, control) in params.into_iter().enumerate() {
            let saved = persisted.remove(control.key.as_str());
            let mut id = String::new();
            if saved.is_none_or(|p| p.attr("uniqueId").is_none()) {
                if prefix.trim().is_empty() || !super::xml::valid_text(prefix) {
                    return Err(node.unsupported("missing BlueX7 parameter ID prefix"));
                }
                id = format!("{prefix}-x7-{i}");
                while !ids.insert(id.clone()) {
                    id.push('_');
                }
            }
            let persisted_parameter = saved.map(|p| control.read(p, &id)).transpose()?;
            if let Some(slot) = control.slot {
                slots[slot] = Some(i);
            }
            parameters.push(control.reconcile(persisted_parameter, id));
        }
        if let Some(p) = persisted.into_values().min_by_key(|p| p.attr("name")) {
            return Err(p.unsupported("unknown BlueX7 parameter descriptor"));
        }
        Ok(Self {
            name: node.string_or("name", "BlueX7")?,
            comment: node.string_or("comment", "")?,
            enabled: node.attr("enabled").is_none() || node.attr_bool("enabled")?,
            post: node.required("csoundPostCode")?.text()?.into(),
            params: parameters,
            slots,
            sync,
            pitch,
        })
    }

    pub(super) fn write(&self, w: &mut Writer) {
        w.open(
            "instrument",
            &[
                ("type", "blue.orchestra.BlueX7"),
                ("enabled", &self.enabled.to_string()),
            ],
        );
        w.leaf("name", &self.name);
        w.leaf("comment", &self.comment);
        let v = |i: usize| self.params[i].automation.fixed as i64;
        let points = |w: &mut Writer, base| {
            for i in 0..4 {
                w.empty(
                    POINT,
                    &[
                        ("x", &v(base + 2 * i).to_string()),
                        ("y", &v(base + 2 * i + 1).to_string()),
                    ],
                );
            }
        };
        w.open("algorithmCommonData", &[]);
        for i in [2, 0, 1] {
            w.leaf(COMMON[i], v(i));
        }
        for i in 0..6 {
            w.leaf("operator", v(40 + 22 * i) != 0);
        }
        w.close("algorithmCommonData");
        w.open("lfoData", &[]);
        for (i, tag) in LFO.iter().enumerate() {
            w.leaf(tag, v(i + 4));
        }
        w.close("lfoData");
        for i in 0..6 {
            let base = 19 + 22 * i;
            w.open("operator", &[]);
            for &(tag, j) in OPERATOR {
                w.leaf(
                    tag,
                    match j {
                        22 if i == 0 => v(3),
                        23 if i == 0 => v(10),
                        22 => self.sync[i],
                        23 => self.pitch[i],
                        _ => v(base + j),
                    },
                );
            }
            points(w, base);
            w.close("operator");
        }
        points(w, 11);
        w.leaf("csoundPostCode", &self.post);
        w.open("parameterList", &[]);
        for p in &self.params {
            p.write(w);
        }
        w.close("parameterList");
        w.close("instrument");
    }
    pub(super) fn parameters(&self) -> &[Parameter] {
        &self.params
    }

    pub(super) fn parameters_mut(&mut self) -> &mut [Parameter] {
        &mut self.params
    }

    pub(super) fn active_note(index: usize) -> bool {
        matches!(index, 1 | 6 | 7)
            || ((19..CONTROL_COUNT).contains(&index) && matches!((index - 19) % 22, 16 | 21))
    }

    pub fn epoch(base: usize) -> String {
        format!("gk_blue_x7_epoch_{base}")
    }
}
