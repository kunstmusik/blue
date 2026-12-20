//! Disposable playback state. The TS reference is blue-data/csd-policy.ts
//! (MIT). Java CSDRender also omits the timeline for Blue Live, but adds
//! arrangement Global Score and expands macros where TypeScript uses raw text.
use super::{
    BlueData, CompileError, CsdOptions, MeterBindingMap, Profile, ProjectDocument,
    orchestra::Orchestra,
};
use serde::Serialize;
use std::fmt::Write;
mod gates;
mod runtime;
pub use gates::{GateLocator, MixerGate, MixerGateBindings};
pub use runtime::RuntimeScoreCsd;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderCsdResult {
    pub csd_text: String,
    pub parameters: Vec<PlaybackParameter>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub live_only_always_on_notes: Vec<String>,
    pub midi_instrument_targets: Vec<MidiInstrumentTarget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mixer_gate_bindings: Option<MixerGateBindings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meter_binding_map: Option<MeterBindingMap>,
    // No supported source emits these yet.
    pub string_channels: [(); 0],
    #[serde(rename = "blueX7Bindings")]
    pub blue_x7_bindings: Vec<BlueX7Binding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panner_bindings: Option<PannerBindings>,
}

impl RenderCsdResult {
    pub(super) fn new(csd_text: String) -> Self {
        Self {
            csd_text,
            parameters: vec![],
            live_only_always_on_notes: vec![],
            midi_instrument_targets: vec![],
            mixer_gate_bindings: None,
            meter_binding_map: None,
            string_channels: [],
            blue_x7_bindings: vec![],
            panner_bindings: None,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackParameter {
    pub unique_id: String,
    pub name: String,
    pub compilation_var_name: String,
    pub value: f64,
    pub automation_enabled: bool,
    pub curve: &'static str,
    pub resolution: f64,
    /// Ordered (beat, value) points. These are disposable copies.
    pub points: Vec<(f64, f64)>,
}

impl PlaybackParameter {
    fn control(
        index: usize,
        id: &str,
        name: &str,
        fixed: f64,
        automation: &crate::project::mixer::Automation,
        start: f64,
    ) -> Self {
        Self {
            unique_id: id.into(),
            name: name.into(),
            compilation_var_name: format!("gk_blue_auto{index}"),
            automation_enabled: automation.enabled,
            curve: automation.curve_name(),
            resolution: automation.resolution(),
            points: automation.points.clone(),
            value: if automation.enabled {
                automation.value_at(start)
            } else {
                fixed
            },
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiInstrumentTarget {
    pub kind: &'static str,
    pub assignment_id: String,
    pub runtime_instrument_id: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueX7Binding {
    pub owner_identity: String,
    pub runtime_instrument_id: String,
    pub parameter_channels: std::collections::BTreeMap<String, String>,
    pub direct_global_channels: std::collections::BTreeMap<String, String>,
    pub domain_epoch: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PannerBindings {
    pub signature: &'static str,
    pub score_law_channel: &'static str,
    pub score_boost_channel: &'static str,
    pub channels: Vec<ChannelPannerBinding>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelPannerBinding {
    pub channel_identity: String,
    pub channel_ordinal: usize,
    pub channel_kind: &'static str,
    pub mode_channel: String,
}

impl ProjectDocument {
    /// Generate a disposable timeline CSD with its host control bindings.
    pub fn to_realtime_playback_csd(&self) -> Result<RenderCsdResult, CompileError> {
        self.to_realtime_playback_csd_with_options(CsdOptions::default())
    }

    /// Generate the timeline with host control bindings and optional meters.
    pub fn to_realtime_playback_csd_with_options(
        &self,
        options: CsdOptions,
    ) -> Result<RenderCsdResult, CompileError> {
        self.compilable()?
            .to_realtime_playback_csd_with_options(options)
    }
    /// Generate Blue Live startup, including MIDI targets and all-notes-off.
    /// The timeline and individual Live triggers are not scheduled here.
    pub fn to_blue_live_csd(&self) -> Result<RenderCsdResult, CompileError> {
        self.to_blue_live_csd_with_options(CsdOptions::default())
    }

    /// Generate Blue Live startup with optional meters.
    pub fn to_blue_live_csd_with_options(
        &self,
        options: CsdOptions,
    ) -> Result<RenderCsdResult, CompileError> {
        self.compilable()?.to_blue_live_csd_with_options(options)
    }
}

impl BlueData {
    /// Generate a disposable timeline CSD with its host control bindings.
    pub fn to_realtime_playback_csd(&self) -> Result<RenderCsdResult, CompileError> {
        self.to_realtime_playback_csd_with_options(CsdOptions::default())
    }

    /// Generate the timeline with host control bindings and optional meters.
    pub fn to_realtime_playback_csd_with_options(
        &self,
        options: CsdOptions,
    ) -> Result<RenderCsdResult, CompileError> {
        self.compile(Profile::Playback, options)
    }
    /// Generate Blue Live startup, including MIDI targets and all-notes-off.
    /// The timeline and individual Live triggers are not scheduled here.
    pub fn to_blue_live_csd(&self) -> Result<RenderCsdResult, CompileError> {
        self.to_blue_live_csd_with_options(CsdOptions::default())
    }

    /// Generate Blue Live startup with optional meters.
    pub fn to_blue_live_csd_with_options(
        &self,
        options: CsdOptions,
    ) -> Result<RenderCsdResult, CompileError> {
        self.compile(Profile::Live, options)
    }

    fn live_ids(&self) -> impl Iterator<Item = &str> {
        self.assignment
            .iter()
            .filter(|a| a.enabled && !a.id.is_empty())
            .map(|a| a.id.as_str())
    }

    pub(super) fn live_score(&self, instruments: &mut Orchestra) -> Result<String, CompileError> {
        let mut score = format!("{}\n", self.global_sco);
        instruments.finish_live_mixer(&mut score)?;
        score.push_str("e 36000");
        let body = &mut instruments.body;
        body.push_str("\n\n\tinstr ");
        body.push_str(crate::project::instrument::ALL_NOTES_OFF_ID);
        body.push_str("\nkoff init 0\nif (koff == 0) then\n");
        for (i, id) in self.live_ids().enumerate() {
            for (j, label) in id
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .enumerate()
            {
                if let Ok(num) = label.parse::<u32>() {
                    writeln!(body, "turnoff2 {num}, 0, 1").unwrap();
                } else {
                    writeln!(
                        body,
                        "insno{i}{j} nstrnum \"{label}\"\nturnoff2 insno{i}{j}, 0, 1"
                    )
                    .unwrap();
                }
            }
        }
        body.push_str("koff = 1\nelse\nturnoff\nendif\n\n\tendin\n");
        Ok(score)
    }

    pub(super) fn bind_playback(
        &self,
        result: &mut RenderCsdResult,
        arrangement: &crate::project::instrument::Arrangement,
        gates: &[u8],
        profile: Profile,
    ) -> Result<(), CompileError> {
        if profile == Profile::Live {
            result.midi_instrument_targets = self
                .live_ids()
                .map(|id| MidiInstrumentTarget {
                    kind: "orchestra",
                    assignment_id: id.into(),
                    runtime_instrument_id: id.into(),
                })
                .collect();
        }
        for a in arrangement.iter().filter(|a| a.enabled && !a.private) {
            for p in a.instrument.parameters() {
                result.parameters.push(PlaybackParameter::control(
                    result.parameters.len(),
                    &p.id,
                    &p.name,
                    p.automation.fixed,
                    &p.automation,
                    self.render_start,
                ));
            }
            let Some(voice) = &a.instrument.blue_x7 else {
                continue;
            };
            let base = result.parameters.len();
            let mut channels = std::collections::BTreeMap::new();
            for (unique_id, name, value) in voice.parameters(self.render_start) {
                let compilation_var_name = format!("gk_blue_auto{}", result.parameters.len());
                channels.insert(name.clone(), compilation_var_name.clone());
                result.parameters.push(PlaybackParameter {
                    unique_id,
                    name,
                    compilation_var_name,
                    value,
                    automation_enabled: false,
                    curve: "LINEAR",
                    resolution: 1.,
                    points: vec![],
                });
            }
            result.blue_x7_bindings.push(BlueX7Binding {
                owner_identity: format!("arrangement:{}", a.id),
                runtime_instrument_id: a.id.clone(),
                parameter_channels: channels.clone(),
                direct_global_channels: channels,
                domain_epoch: crate::project::blue_x7::BlueX7::epoch(base),
            });
        }
        if self.mixer.enabled
            && self.mixer.panning
            && self.properties.channels.trim().parse::<u32>() == Ok(2)
        {
            let channels = self
                .mixer
                .sources
                .iter()
                .map(|c| ("source", c))
                .chain(self.mixer.render_subs().into_iter().map(|c| ("sub", c)))
                .chain([("master", &self.mixer.master)])
                .enumerate()
                .map(
                    |(channel_ordinal, (channel_kind, c))| ChannelPannerBinding {
                        channel_identity: c.ids[0].clone(),
                        channel_ordinal,
                        channel_kind,
                        mode_channel: format!("gk_blue_pan_mode_{channel_ordinal}"),
                    },
                )
                .collect();
            result.panner_bindings = Some(PannerBindings {
                signature: "panner-signature",
                score_law_channel: "gk_blue_score_pan_law",
                score_boost_channel: "gk_blue_score_pan_boost",
                channels,
            });
        }
        if self.mixer.enabled {
            result.mixer_gate_bindings = Some(gates::build(
                &self.mixer,
                gates,
                self.render_start,
                &mut result.parameters,
            )?);
        }
        // Each copy gets a render-local identifier. The same template may
        // appear twice or carry an ID already used by an authored control.
        let mut used = result
            .parameters
            .iter()
            .map(|p| p.unique_id.clone())
            .collect::<std::collections::BTreeSet<_>>();
        for a in arrangement.iter().filter(|a| a.private) {
            for p in a.instrument.parameters() {
                let index = result.parameters.len();
                let mut id = format!("private:{index}");
                while !used.insert(id.clone()) {
                    id.push('_');
                }
                result.parameters.push(PlaybackParameter::control(
                    index,
                    &id,
                    &p.name,
                    p.automation.fixed,
                    &p.automation,
                    self.render_start,
                ));
            }
        }
        Ok(())
    }
}

// Only an isolated numeric tempo table can override a project tempo map.
pub(super) fn standalone_tempo(score: &str) -> bool {
    parse_tempo(score, |_, _| {}).is_some()
}

// Only a single, fully numeric Csound tempo statement is unambiguous here.
pub(in crate::project) fn authored_tempo(score: &str) -> Option<crate::time::TempoMap> {
    use crate::time::{Curve, TempoMap, TempoPoint};
    let mut points = Vec::new();
    parse_tempo(score, |beat, bpm| {
        points.push(TempoPoint {
            beat,
            bpm,
            curve: Curve::Linear,
        })
    })?;
    TempoMap::new(true, points).ok()
}

fn parse_tempo(score: &str, mut emit: impl FnMut(f64, f64)) -> Option<()> {
    let table = score.trim().strip_prefix('t')?;
    if !table.starts_with([' ', '\t']) || table.contains(['\r', '\n']) {
        return None;
    }
    let mut fields = table.split([' ', '\t']).filter(|s| !s.is_empty());
    let mut previous = None;
    while let Some(field) = fields.next() {
        let beat = field.parse::<f64>().ok()?;
        let bpm = fields.next()?.parse::<f64>().ok()?;
        if !beat.is_finite()
            || previous.map_or(beat != 0., |p| beat < p)
            || !bpm.is_finite()
            || bpm <= 0.
        {
            return None;
        }
        emit(beat, bpm);
        previous = Some(beat);
    }
    previous.map(|_| ())
}
