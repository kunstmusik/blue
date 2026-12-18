//! BlueX7 voice and fixed controls. Based on MIT instruments/blue-x7.ts and
//! parameter-catalog.ts at d88265794. Java's six operators each carry sync
//! and pitch sensitivity, but the renderer shares operator 1's controls.
mod target;
use super::xml::{Element, Issue, Result, Writer};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug)]
pub(super) struct BlueX7 {
    pub name: String,
    pub enabled: bool,
    comment: String,
    post: String,
    params: Vec<Control>,
    sync: [i64; 6],
    pitch: [i64; 6],
}

#[derive(Clone, Debug)]
struct Control {
    id: String,
    key: String,
    label: String,
    min: i64,
    max: i64,
    value: i64,
    slot: Option<usize>,
}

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
            id: String::new(),
            key: key.into(),
            label: label.into(),
            min,
            max,
            value,
            slot,
        }
    }
    fn read_id(&mut self, p: &Element) -> Result<()> {
        p.shape(
            &[
                "uniqueId",
                "name",
                "label",
                "min",
                "max",
                "bdresolution",
                "curve",
                "automationEnabled",
                "value",
            ],
            &["line"],
            &[],
        )?;
        let id = p.require_attr("uniqueId")?;
        let line = p.required("line")?;
        line.shape(
            &[
                "name",
                "version",
                "max",
                "min",
                "bdresolution",
                "color",
                "rightBound",
                "endPointsLinked",
            ],
            &[],
            &[],
        )?;
        for node in [p, line] {
            if node.attr_number("min")? != self.min as f64
                || node.attr_number("max")? != self.max as f64
                || node.require_attr("bdresolution")? != "1"
            {
                return Err(node.unsupported("mismatched BlueX7 control domain"));
            }
        }
        if id.trim().is_empty()
            || p.require_attr("label")? != self.label
            || p.require_attr("curve")? != "LINEAR"
            || p.attr_bool("automationEnabled")?
            || p.attr_number("value")? != self.value as f64
            || !line.require_attr("name")?.is_empty()
            || line.require_attr("version")? != "2"
            || line.require_attr("color")? != "-8355712"
            || line.attr_bool("rightBound")?
            || line.attr_bool("endPointsLinked")?
        {
            return Err(p.unsupported("custom or automated BlueX7 parameters"));
        }
        self.id = id.into();
        Ok(())
    }

    fn write(&self, w: &mut Writer) {
        let min = format!("{}.0", self.min);
        let max = format!("{}.0", self.max);
        w.open(
            "parameter",
            &[
                ("uniqueId", &self.id),
                ("name", &self.key),
                ("label", &self.label),
                ("min", &min),
                ("max", &max),
                ("bdresolution", "1"),
                ("curve", "LINEAR"),
                ("automationEnabled", "false"),
                ("value", &format!("{}.0", self.value)),
            ],
        );
        w.empty(
            "line",
            &[
                ("name", ""),
                ("version", "2"),
                ("max", &max),
                ("min", &min),
                ("bdresolution", "1"),
                ("color", "-8355712"),
                ("rightBound", "false"),
                ("endPointsLinked", "false"),
            ],
        );
        w.close("parameter");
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
        let mut params = Vec::with_capacity(151);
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
        if let Some(list) = node.one("parameterList") {
            list.shape(&[], &["parameter"], &["parameter"])?;
            let mut by_key = HashMap::new();
            let mut ids = HashSet::new();
            for p in &list.children {
                if by_key.insert(p.require_attr("name")?, p).is_some()
                    || !ids.insert(p.require_attr("uniqueId")?)
                {
                    return Err(p.unsupported("duplicate BlueX7 parameter"));
                }
            }
            for param in &mut params {
                let Some(p) = by_key.remove(param.key.as_str()) else {
                    return Err(list.unsupported("incomplete BlueX7 parameter list"));
                };
                param.read_id(p)?;
            }
            if !by_key.is_empty() {
                return Err(list.unsupported("unknown BlueX7 parameter"));
            }
        } else {
            if prefix.trim().is_empty() || !super::xml::valid_text(prefix) {
                return Err(node.unsupported("missing BlueX7 parameter ID prefix"));
            }
            for (i, p) in params.iter_mut().enumerate() {
                p.id = format!("{prefix}-x7-{i}");
            }
        }
        Ok(Self {
            name: node.string_or("name", "BlueX7")?,
            comment: node.string_or("comment", "")?,
            enabled: node.attr("enabled").is_none() || node.attr_bool("enabled")?,
            post: node.required("csoundPostCode")?.text()?.into(),
            params,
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
        let v = |i: usize| self.params[i].value;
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
    pub(super) fn control_count(&self) -> usize {
        self.params.len()
    }

    pub fn parameters(&self, _start: f64) -> Vec<(String, String, f64)> {
        self.params
            .iter()
            .map(|p| (p.id.clone(), p.key.clone(), p.value as f64))
            .collect()
    }
    pub fn epoch(base: usize) -> String {
        format!("gk_blue_x7_epoch_{base}")
    }
}
