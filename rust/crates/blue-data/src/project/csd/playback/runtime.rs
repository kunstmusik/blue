//! Host-owned Score and shared Score/Clips startup.
//! No device ownership or scheduling takes place here. Mirrors the synchronous
//! buildRuntimeScoreCSD path in @blue/data with no optional host plans.
//! Event provenance and transport eligibility belong to higher-level callers.
use super::super::{audio_header, orchestra, project_info, tempo};
use super::{BlueData, CompileError, Profile, ProjectDocument, RenderCsdResult};
use serde::Serialize;
use std::fmt::Write;

mod launcher;
mod live_orchestra;
pub use live_orchestra::LiveOrchestraPlan;
mod scheduled;
pub use launcher::{PreparedClip, PreparedClipEvent, PreparedClipScore};
mod track_media;
pub use scheduled::{ScheduledNoteMove, ScheduledScore, ScheduledScoreEvent, ScheduledTempoPoint};
pub use track_media::{PreparedTrackEvent, PreparedTrackScore, PreparedTrackStretch};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeScoreCsd {
    pub startup: RenderCsdResult,
    /// Authored events in Csound beats, in Score generation order.
    pub events: Vec<String>,
    pub enabled_targets: Vec<u32>,
    pub startup_dependency_signature: String,
}

impl ProjectDocument {
    pub fn to_runtime_score_csd(&self, shared: bool) -> Result<RuntimeScoreCsd, CompileError> {
        self.compilable()?.to_runtime_score_csd(shared)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RuntimeScoreProfile {
    Stock,
    Shared,
    QualifiedScheduled,
}

impl BlueData {
    /// Prepare the complete timeline separately from a persistent CSD.
    /// The host owns tempo conversion and scheduling. A shared session also
    /// publishes clip targets and maps each voice to the shared clock.
    pub fn to_runtime_score_csd(&self, shared: bool) -> Result<RuntimeScoreCsd, CompileError> {
        self.runtime_score_csd(if shared {
            RuntimeScoreProfile::Shared
        } else {
            RuntimeScoreProfile::Stock
        })
    }

    fn runtime_score_csd(
        &self,
        profile: RuntimeScoreProfile,
    ) -> Result<RuntimeScoreCsd, CompileError> {
        let shared = profile != RuntimeScoreProfile::Stock;
        let qualified = profile == RuntimeScoreProfile::QualifiedScheduled;
        if self.mixer.enabled && !qualified {
            return Err(CompileError::new(
                "/blueData/mixer",
                "Scheduler mixer automation is not supported.",
            ));
        }
        if self
            .score
            .track_instruments()
            .any(|(_, voice)| voice.enabled())
        {
            return Err(CompileError::new(
                "/blueData/score/trackLayerGroup",
                "Scheduler Track instruments are not supported.",
            ));
        }
        let (header, count) = audio_header(&self.properties, Profile::Realtime)?;
        let (arrangement, opcodes) =
            self.compile_opcodes(std::borrow::Cow::Borrowed(&self.assignment), None)?;
        self.validate_automation_bindings(&arrangement)?;
        let mut instruments = orchestra::render(
            &arrangement,
            &self.mixer,
            opcodes,
            orchestra::OutputLayout {
                count,
                mono_tracks: &Default::default(),
                emit_metering: false,
            },
            false,
            0.,
            shared,
        )?;
        let opcodes = super::super::opcode_section(&instruments.opcodes.render(), "");
        let mut enabled_targets = vec![];
        let mut named = vec![];
        let mut markers = String::from("\n;@blue-score-host-v1");
        if shared {
            markers.push_str("\n;@blue-score-clips-v2\n;@blue-clip-targets");
        }
        for a in arrangement.iter().filter(|a| a.enabled) {
            if !qualified && !a.instrument.parameters().is_empty() {
                return Err(CompileError::new(
                    "/blueData/arrangement",
                    "Scheduler targets with builder automation are unsupported.",
                ));
            }
            if a.instrument.blue_x7.is_none() && a.instrument.text.is_empty() {
                return Err(CompileError::new(
                    "/blueData/arrangement",
                    "Scheduler targets need a nonempty body.",
                ));
            }
            if shared && a.id.starts_with(|c: char| c.is_ascii_alphabetic()) {
                named.push(a.id.as_str());
                continue;
            }
            let id = a
                .id
                .parse::<u32>()
                .ok()
                .filter(|id| id.to_string() == a.id)
                .ok_or_else(|| {
                    CompileError::new(
                        "/blueData/arrangement",
                        "Scheduler targets require nonempty instruments and canonical numeric IDs.",
                    )
                })?;
            enabled_targets.push(id);
            if shared {
                write!(markers, " {id}").unwrap();
            }
        }
        if shared {
            markers.push_str("\n;@blue-score-shared-v1");
            if !named.is_empty() {
                write!(
                    markers,
                    "\n;@blue-project-performance-targets {}",
                    named.join(" ")
                )
                .unwrap();
            }
        }
        let events = self.score.render_notes(0., -1.)?.lines;
        // Scheduled-only startup has no Global Score. Reject authored material
        // with independent events instead of silently omitting music.
        if !shared
            && [&self.global_sco, &instruments.global_sco]
                .into_iter()
                .any(|s| {
                    s.lines().any(|line| {
                        let code = line.trim();
                        !code.is_empty() && !code.starts_with(';') && !super::standalone_tempo(code)
                    })
                })
        {
            return Err(CompileError::new(
                "/blueData/globalOrcSco/globalSco",
                "Use shared playback for Global Score statements.",
            ));
        }
        let mut score = String::new();
        if shared {
            score =
                tempo::global_score(&self.global_sco, &instruments.global_sco, &[], 0., -1., 0.)?;
            if !score.is_empty() {
                score.push('\n');
            }
        }
        let mut startup = RenderCsdResult::new(String::new());
        self.bind_playback(
            &mut startup,
            &arrangement,
            &instruments.gates,
            if shared {
                Profile::Live
            } else {
                Profile::Playback
            },
        )?;
        let reserved = (!named.is_empty()
            && !self.properties.disk_entire
            && self.render_end > self.render_start)
            .then(|| instruments.reserve_id());
        let mut helpers = vec![];
        let mut duration = if shared { -1. } else { 0. };
        instruments.finish_mixer(&mut helpers, &mut duration)?;
        if let Some(id) = reserved {
            write!(
                instruments.body,
                "\ninstr {id} ; reserved disk render end\nendin\n"
            )
            .unwrap();
        }
        score.push_str("f 0 z\n\n");
        for line in &helpers {
            writeln!(score, "{line}").unwrap();
        }
        if shared {
            startup.live_only_always_on_notes = helpers;
        }
        score.push('e');
        // The dependency signature describes channel layout, not initial
        // values. Changing a parameter alone must not force a restart.
        let mut structural = String::new();
        let mut bindings = vec![];
        for param in &startup.parameters {
            let name = &param.compilation_var_name;
            writeln!(structural, "{name} chnexport \"{name}\", 3").unwrap();
            bindings.push(format!("{name}:{}", param.name));
        }
        let mut global = self.global_orc.clone();
        if !global.is_empty() && !global.ends_with('\n') && !structural.is_empty() {
            global.push('\n');
        }
        let sections = format!(
            "\n\n{}\n\n{opcodes}\n\n{}\n\n</CsInstruments>\n\n<CsScore>\n\n{}\n\n{score}\n\n</CsScore>",
            instruments.global_orc, instruments.body, self.tables
        );
        let mut startup_dependency_signature = format!(
            "<StartupDependencies>\n<ParameterBindings>\n{}\n</ParameterBindings>\n<CsInstruments>\n{header}\n\n{global}{structural}{sections}\n</StartupDependencies>",
            bindings.join("\n")
        );
        if qualified && (!startup.parameters.is_empty() || startup.mixer_gate_bindings.is_some()) {
            // Detached Score edits can reuse this performer only with the same
            // channel owners, graph and seeds. The ordinary runtime signature
            // remains layout-only so its own host can reconcile control writes.
            let bindings = serde_json::to_string(&(
                &startup.parameters,
                &startup.mixer_gate_bindings,
                &startup.panner_bindings,
                // Panner bindings name channels, while the actual law, boost
                // and mode seeds are emitted only in the orchestra prelude.
                &instruments.prelude,
            ))
            .map_err(|error| CompileError::new("/blueData/arrangement", error.to_string()))?;
            write!(
                startup_dependency_signature,
                "\n<ScheduledBindings>\n{bindings}\n</ScheduledBindings>"
            )
            .unwrap();
        }
        startup.csd_text = format!(
            "{}<CsoundSynthesizer>\n\n<CsInstruments>\n{header}{markers}\n\n{global}{}{sections}\n\n</CsoundSynthesizer>",
            project_info(&self.properties),
            instruments.prelude
        );
        Ok(RuntimeScoreCsd {
            startup,
            events,
            enabled_targets,
            startup_dependency_signature,
        })
    }
}
