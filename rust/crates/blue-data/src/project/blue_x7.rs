//! BlueX7 voice, descriptor reconciliation, and automation. Based on MIT instruments/blue-x7.ts and
//! parameter-catalog.ts at d88265794. Java's six operators each carry sync
//! and pitch sensitivity, but the renderer shares operator 1's controls.
mod editing;
mod sysex;
mod target;
pub(super) use editing::VoiceChange;
pub use editing::{BlueX7Control, BlueX7Edit, BlueX7View};
pub use sysex::{BlueX7SysexError, BlueX7SysexPreview, inspect_blue_x7_sysex};
#[cfg(test)]
mod tests;
use super::{
    mixer::{Parameter, Resolution},
    xml::{Element, Issue, Result, Writer},
};
use std::collections::{HashMap, HashSet};

#[derive(Retained, Clone, Debug)]
pub(super) struct BlueX7 {
    pub name: String,
    pub enabled: bool,
    pub(super) comment: String,
    pub(super) post: String,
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

pub(super) const BLUE_X7: &str = "blue.orchestra.BlueX7";
const CONTROL_COUNT: usize = 151;
const PITCH_START: usize = 11;
const OPERATOR_START: usize = 19;
const OPERATOR_CONTROLS: usize = 22;
const DEFAULT_POST: &str = "blueMixerOut aout, aout";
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

fn default_controls() -> Vec<Control> {
    let mut controls = Vec::with_capacity(CONTROL_COUNT);
    for (key, label, low, high, value, slot) in [
        ("common.algorithm", "Algorithm", 1, 32, 19, 134),
        ("common.feedback", "Feedback", 0, 7, 6, 135),
        ("common.transpose", "Key Transpose", 0, 48, 24, 144),
        (
            "common.oscillatorKeySync",
            "Oscillator Key Sync",
            0,
            1,
            1,
            136,
        ),
        ("lfo.speed", "Speed", 0, 99, 35, 137),
        ("lfo.delay", "Delay", 0, 99, 0, 138),
        (
            "lfo.pitchModulationDepth",
            "Pitch Modulation Depth",
            0,
            99,
            0,
            139,
        ),
        (
            "lfo.amplitudeModulationDepth",
            "Amplitude Modulation Depth",
            0,
            99,
            0,
            140,
        ),
        ("lfo.wave", "Wave", 0, 5, 0, 142),
        ("lfo.sync", "Key Sync", 0, 1, 0, 141),
        (
            "lfo.pitchModulationSensitivity",
            "Pitch Modulation Sensitivity",
            0,
            7,
            0,
            143,
        ),
    ] {
        controls.push(Control::new(key, label, low, high, value, Some(slot)));
    }
    add_envelope(&mut controls, "pitchEnvelope", "", 126, [50; 8]);

    // Default voice from createDefaultBlueX7Voice in the MIT TypeScript model.
    let operators = [
        (
            [81, 99, 25, 82, 20, 0, 48, 0],
            [0, 85, 0, 0, 3, 4, 0, 2, 99, 0, 0, 1, -3],
        ),
        (
            [99, 99, 0, 75, 25, 0, 0, 0],
            [0, 0, 13, 0, 0, 5, 0, 0, 87, 0, 1, 0, 1],
        ),
        (
            [81, 99, 25, 99, 25, 99, 14, 0],
            [47, 28, 74, 0, 3, 5, 0, 0, 57, 0, 3, 0, -1],
        ),
        (
            [81, 99, 23, 78, 22, 0, 45, 0],
            [0, 0, 0, 0, 0, 5, 0, 2, 99, 0, 1, 0, 1],
        ),
        (
            [81, 99, 58, 14, 36, 0, 39, 0],
            [48, 0, 65, 0, 0, 5, 0, 0, 93, 0, 1, 58, -1],
        ),
        (
            [99, 99, 67, 50, 95, 50, 60, 50],
            [0, 0, 10, 0, 0, 5, 0, 0, 82, 0, 1, 0, -1],
        ),
    ];
    for (i, (envelope, fields)) in operators.into_iter().enumerate() {
        let prefix = format!("operator.{}", i + 1);
        // DX7 transport slots count operators in reverse order.
        let base = 21 * (5 - i);
        add_envelope(
            &mut controls,
            &format!("{prefix}.envelope"),
            "Envelope ",
            base,
            envelope,
        );
        for (j, ((key, label, min, max), value)) in [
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
        .zip(fields)
        .enumerate()
        {
            controls.push(Control::new(
                format!("{prefix}.{key}"),
                label,
                min,
                max,
                value,
                Some(base + j + 8),
            ));
        }
        controls.push(Control::new(
            format!("{prefix}.enabled"),
            "Operator Enabled",
            0,
            1,
            1,
            None,
        ));
    }
    controls
}

fn add_envelope(
    controls: &mut Vec<Control>,
    prefix: &str,
    label: &str,
    slot: usize,
    values: [i64; 8],
) {
    for (i, [rate, level]) in values.as_chunks::<2>().0.iter().copied().enumerate() {
        controls.push(Control::new(
            format!("{prefix}.{}.rate", i + 1),
            format!("{label}Rate {}", i + 1),
            0,
            99,
            rate,
            Some(slot + i),
        ));
        controls.push(Control::new(
            format!("{prefix}.{}.level", i + 1),
            format!("{label}Level {}", i + 1),
            0,
            99,
            level,
            Some(slot + i + 4),
        ));
    }
}

fn read_envelope(controls: &mut [Control], node: &Element) -> Result<()> {
    if node.many(POINT).count() != 4 {
        return Err(node.unsupported("incomplete BlueX7 envelope"));
    }
    for (point, values) in node.many(POINT).zip(controls.as_chunks_mut::<2>().0) {
        point.shape(&["x", "y"], &[], &[])?;
        values[0].value = point.attr_int("x", 0, 99)?;
        values[1].value = point.attr_int("y", 0, 99)?;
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
        let mut params = default_controls();
        for (i, control) in params[..PITCH_START].iter_mut().enumerate() {
            control.value = match i {
                0..=2 => common
                    .required(COMMON[i])?
                    .integer(control.min, control.max)?,
                3 => sync[0],
                10 => pitch[0],
                _ => lfo
                    .required(LFO[i - 4])?
                    .integer(control.min, control.max)?,
            };
        }
        read_envelope(&mut params[PITCH_START..OPERATOR_START], node)?;
        for (i, (o, flag)) in node
            .many("operator")
            .zip(common.many("operator"))
            .enumerate()
        {
            let base = OPERATOR_START + OPERATOR_CONTROLS * i;
            read_envelope(&mut params[base..base + 8], o)?;
            for index in 8..21 {
                let tag = OPERATOR.iter().find(|field| field.1 == index).unwrap().0;
                let control = &mut params[base + index];
                control.value = o.required(tag)?.integer(control.min, control.max)?;
            }
            params[base + 21].value = flag.boolean()?.into();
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
            &[("type", BLUE_X7), ("enabled", &self.enabled.to_string())],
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
            w.leaf(
                "operator",
                v(OPERATOR_START + OPERATOR_CONTROLS * i + 21) != 0,
            );
        }
        w.close("algorithmCommonData");
        w.open("lfoData", &[]);
        for (i, tag) in LFO.iter().enumerate() {
            w.leaf(tag, v(i + 4));
        }
        w.close("lfoData");
        for i in 0..6 {
            let base = OPERATOR_START + OPERATOR_CONTROLS * i;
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
        points(w, PITCH_START);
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
            || ((OPERATOR_START..CONTROL_COUNT).contains(&index)
                && matches!((index - OPERATOR_START) % OPERATOR_CONTROLS, 16 | 21))
    }

    pub fn epoch(base: usize) -> String {
        format!("gk_blue_x7_epoch_{base}")
    }
}
