//! Disposable playback state. The TS reference is blue-data/csd-policy.ts
//! (MIT). Java CSDRender also omits the timeline for Blue Live, but adds
//! arrangement Global Score and expands macros where TypeScript uses raw text.
use super::{
    BlueData, CompileError, CsdOptions, MeterBindingMap, Profile, ProjectDocument,
    orchestra::Orchestra,
};
use crate::project::instrument::VoiceSite;
use serde::Serialize;
use std::fmt::Write;
pub(super) mod gates;
mod runtime;
pub(in crate::project) use gates::running as running_gates;
pub use gates::{GateLocator, MixerGate, MixerGateBindings};
pub(in crate::project) use runtime::clip_requirements;
pub use runtime::{
    ClipHost, ClipUpdateBatch, ClipUpdateRefusal, CompiledClipGraph, CompiledInstrument,
    CompiledTrackInstrument, LiveOrchestraOwner, LiveOrchestraOwnerChange, LiveOrchestraPlan,
    PreparedClip, PreparedClipEvent, PreparedClipScore, PreparedClipUpdate, PreparedTrackEvent,
    PreparedTrackScore, PreparedTrackStretch, RuntimeScoreCsd, ScheduledNoteMove, ScheduledScore,
    ScheduledScoreEvent, ScheduledTempoPoint, SharedLiveOrchestraPlan, SharedOrchestraBank,
    SharedOrchestraMove, SharedOrchestraOwnerChange,
};

/// How to take the code of effects that are off out of a pass that would
/// not start with it. Gates, bindings and the graph stay as they are.
#[derive(Clone, Debug)]
pub(in crate::project) struct Stubbed {
    /// The opcode section as compiled, and with passthroughs.
    pub from: String,
    pub to: String,
    pub effects: Vec<String>,
    /// This pass runs the passthroughs.
    pub applied: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderCsdResult {
    pub csd_text: String,
    /// Present when effects that are off were compiled.
    #[serde(skip)]
    pub(in crate::project) stubbed: Option<Stubbed>,
    #[serde(skip)]
    pub(super) live_mixer: Option<super::live_mixer::Layout>,
    /// The private instruments and UDOs as compiled, for replacing them.
    #[serde(skip)]
    pub(in crate::project) voices: Vec<super::CompiledVoice>,
    #[serde(skip)]
    pub(in crate::project) udos: Vec<crate::project::opcode::Opcode>,
    pub parameters: Vec<PlaybackParameter>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub live_only_always_on_notes: Vec<String>,
    pub midi_instrument_targets: Vec<MidiInstrumentTarget>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mixer_gate_bindings: Option<MixerGateBindings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub meter_binding_map: Option<MeterBindingMap>,
    pub string_channels: Vec<StringChannelBinding>,
    #[serde(rename = "blueX7Bindings")]
    pub blue_x7_bindings: Vec<BlueX7Binding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub panner_bindings: Option<PannerBindings>,
}

impl RenderCsdResult {
    pub(in crate::project) fn mixer_source_version(&self) -> Option<u64> {
        self.live_mixer
            .as_ref()
            .map(|_| super::live_mixer::source_version(&self.csd_text))
    }

    pub(super) fn new(csd_text: String) -> Self {
        Self {
            csd_text,
            stubbed: None,
            live_mixer: None,
            voices: vec![],
            udos: vec![],
            parameters: vec![],
            live_only_always_on_notes: vec![],
            midi_instrument_targets: vec![],
            mixer_gate_bindings: None,
            meter_binding_map: None,
            string_channels: vec![],
            blue_x7_bindings: vec![],
            panner_bindings: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StringChannelBinding {
    pub object_name: String,
    pub value: String,
    pub channel_name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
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
    #[serde(skip)]
    pub(in crate::project) private: Option<PrivateControl>,
    /// Manual range, recorded on shared startups to check their catalog.
    #[serde(skip)]
    pub(in crate::project) bounds: Option<(f64, f64)>,
}

/// Qualified only for the generated pass. These domains come from the
/// compiled instrument copies, after their private lines are transformed.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::project) struct PrivateControl {
    pub(in crate::project) bounds: (f64, f64),
    pub(in crate::project) resolution: String,
    /// The authored parameter and the voice it was placed for.
    pub(in crate::project) parameter: String,
    pub(in crate::project) voice: Option<VoiceSite>,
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
            private: None,
            bounds: None,
            value: if automation.enabled {
                automation.value_at(start)
            } else {
                fixed
            },
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MidiInstrumentTarget {
    pub kind: &'static str,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub assignment_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_id: Option<String>,
    pub runtime_instrument_id: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlueX7Binding {
    pub owner_identity: String,
    pub runtime_instrument_id: String,
    pub parameter_channels: std::collections::BTreeMap<String, String>,
    pub direct_global_channels: std::collections::BTreeMap<String, String>,
    pub domain_epoch: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PannerBindings {
    pub signature: &'static str,
    pub score_law_channel: &'static str,
    pub score_boost_channel: &'static str,
    pub channels: Vec<ChannelPannerBinding>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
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

    pub(super) fn live_score(
        &self,
        instruments: &mut Orchestra,
        arrangement: &super::super::instrument::Arrangement,
    ) -> Result<String, CompileError> {
        let mut score = format!("{}\n", self.global_sco);
        instruments.finish_live_mixer(&mut score)?;
        score.push_str("e 36000");
        let body = &mut instruments.body;
        body.push_str("\n\n\tinstr ");
        body.push_str(crate::project::instrument::ALL_NOTES_OFF_ID);
        body.push_str("\nkoff init 0\nif (koff == 0) then\n");
        for (i, assignment) in arrangement
            .iter()
            .filter(|a| a.enabled && !a.id.is_empty())
            .enumerate()
        {
            let id = &assignment.id;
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

    pub(in crate::project::csd) fn validate_automation_bindings(
        &self,
        arrangement: &crate::project::instrument::Arrangement,
    ) -> Result<(), CompileError> {
        use std::collections::HashMap;

        let mut bindings = HashMap::<&str, (usize, bool)>::new();
        let mut record = |id, enabled| {
            let entry = bindings.entry(id).or_default();
            entry.0 += 1;
            entry.1 |= enabled;
        };
        for assignment in arrangement.iter().filter(|a| a.enabled && !a.private) {
            for param in assignment.instrument.automation_parameters() {
                record(param.id.as_str(), param.automation.enabled);
            }
        }
        if self.mixer.enabled {
            for channel in self
                .mixer
                .sources
                .iter()
                .chain(&self.mixer.subs)
                .chain([&self.mixer.master])
            {
                channel.visit_controls(self.mixer.panning, |id, _, _, automation| {
                    record(id, automation.enabled);
                });
            }
        }
        let assigned = self.automation_ids();
        if let Some(id) = bindings
            .into_iter()
            .filter(|(id, (count, enabled))| *count > 1 && (*enabled || assigned.contains(id)))
            .map(|(id, _)| id)
            .min()
        {
            return Err(CompileError::new(
                "/blueData",
                format!("Unqualified automation parameter binding: {id}."),
            ));
        }
        Ok(())
    }

    pub(super) fn bind_playback(
        &self,
        result: &mut RenderCsdResult,
        arrangement: &crate::project::instrument::Arrangement,
        instruments: &Orchestra,
        profile: Profile,
    ) -> Result<(), CompileError> {
        if profile == Profile::Live {
            result.midi_instrument_targets = arrangement
                .iter()
                .filter(|a| a.enabled && !a.private && !a.id.is_empty())
                .map(|a| MidiInstrumentTarget {
                    kind: if a.track.is_some() {
                        "track"
                    } else {
                        "orchestra"
                    },
                    assignment_id: if a.track.is_some() {
                        String::new()
                    } else {
                        a.id.clone()
                    },
                    track_id: a.track.clone(),
                    runtime_instrument_id: a.id.clone(),
                })
                .collect();
        }
        let groups: std::collections::HashMap<_, _> = self
            .score
            .track_addresses()
            .map(|(group, track)| (track, group))
            .collect();
        for a in arrangement.iter().filter(|a| a.enabled && !a.private) {
            let base = result.parameters.len();
            let mut channels = std::collections::BTreeMap::new();
            for p in a.instrument.automation_parameters() {
                let parameter = PlaybackParameter::control(
                    result.parameters.len(),
                    &p.id,
                    &p.name,
                    p.automation.fixed,
                    &p.automation,
                    self.render_start,
                );
                if a.instrument.blue_x7.is_some() {
                    channels.insert(p.name.clone(), parameter.compilation_var_name.clone());
                }
                result.parameters.push(parameter);
            }
            if a.instrument.blue_x7.is_some() {
                let owner_identity = match &a.track {
                    None => format!("arrangement:{}", a.id),
                    Some(track) => {
                        let group = groups.get(track.as_str()).copied().ok_or_else(|| {
                            CompileError::new(
                                "/blueData/score",
                                "Unqualified BlueX7 Track binding.",
                            )
                        })?;
                        format!("track:{group}:{track}")
                    }
                };
                result.blue_x7_bindings.push(BlueX7Binding {
                    owner_identity,
                    runtime_instrument_id: a.id.clone(),
                    parameter_channels: channels.clone(),
                    direct_global_channels: channels,
                    domain_epoch: crate::project::blue_x7::BlueX7::epoch(base),
                });
            }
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
                &instruments.gates,
                &|identity, enabled| instruments.compiled(identity, enabled),
                instruments.switches.is_some(),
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
                let source = p.control();
                let mut parameter = PlaybackParameter::control(
                    index,
                    &id,
                    source.name,
                    source.automation.fixed,
                    source.automation,
                    self.render_start,
                );
                parameter.private = Some(PrivateControl {
                    bounds: source.bounds,
                    resolution: source.automation.resolution_text().into(),
                    parameter: p.id.clone(),
                    voice: a.voice,
                });
                result.parameters.push(parameter);
            }
        }
        Ok(())
    }
}

// Electron's project-map override and scheduled startup policies require
// a separate opcode token, even though ordinary score clocks accept t0.
pub(super) fn standalone_tempo(score: &str) -> bool {
    score
        .trim_start()
        .strip_prefix('t')
        .is_some_and(|rest| rest.starts_with([' ', '\t']))
        && parse_tempo(score, |_, _| {}).is_some()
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
    if table.contains(['\r', '\n']) {
        return None;
    }
    // Csound 7 getpfld(type=1) can flush the rest of a t statement
    // when a literal starts with a sign or decimal point. Qualify each
    // new compact field without changing legacy separated-table policy.
    let compact = !table.starts_with([' ', '\t']);
    let number = |field: &str| {
        if compact && !field.as_bytes().first()?.is_ascii_digit() {
            return None;
        }
        field.parse::<f64>().ok()
    };
    let mut fields = table.split([' ', '\t']).filter(|s| !s.is_empty());
    let mut previous = None;
    while let Some(field) = fields.next() {
        let beat = number(field)?;
        let bpm = number(fields.next()?)?;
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
