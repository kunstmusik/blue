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
pub use live_orchestra::{
    LiveOrchestraOwner, LiveOrchestraOwnerChange, LiveOrchestraPlan, SharedLiveOrchestraPlan,
    SharedOrchestraBank, SharedOrchestraMove, SharedOrchestraOwnerChange,
};
mod scheduled;
pub(in crate::project) use launcher::clip_requirements;
pub use launcher::{
    ClipHost, ClipUpdateBatch, ClipUpdateRefusal, CompiledClipGraph, CompiledInstrument,
    CompiledTrackInstrument, PreparedClip, PreparedClipEvent, PreparedClipScore,
    PreparedClipUpdate,
};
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

    /// Generate the shared timeline with an explicit metering request.
    pub fn to_runtime_score_csd_with(
        &self,
        shared: bool,
        metering: bool,
    ) -> Result<RuntimeScoreCsd, CompileError> {
        self.compilable()?
            .to_runtime_score_csd_with(shared, metering)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RuntimeScoreProfile {
    Stock,
    Shared,
    QualifiedScheduled,
    ScheduledTrack,
    LiveOnly,
    /// The launcher graph. The host schedules every note.
    Clips,
}

impl BlueData {
    /// Prepare the complete timeline separately from a persistent CSD.
    /// The host owns tempo conversion and scheduling. A shared session also
    /// publishes clip targets and maps each voice to the shared clock.
    pub fn to_runtime_score_csd(&self, shared: bool) -> Result<RuntimeScoreCsd, CompileError> {
        self.to_runtime_score_csd_with(shared, false)
    }

    /// Metering follows the ordinary realtime rule: an enabled mixer emits
    /// the same taps and binding map as `CsdOptions::emit_metering`.
    pub fn to_runtime_score_csd_with(
        &self,
        shared: bool,
        metering: bool,
    ) -> Result<RuntimeScoreCsd, CompileError> {
        self.runtime_score_csd(
            if shared {
                RuntimeScoreProfile::Shared
            } else {
                RuntimeScoreProfile::Stock
            },
            metering,
            None,
        )
    }

    fn runtime_score_csd(
        &self,
        profile: RuntimeScoreProfile,
        metering: bool,
        session: Option<&mut crate::project::host::Session<'_>>,
    ) -> Result<RuntimeScoreCsd, CompileError> {
        let shared = profile != RuntimeScoreProfile::Stock;
        let live_only = profile == RuntimeScoreProfile::LiveOnly;
        let clips = profile == RuntimeScoreProfile::Clips;
        // Whole projects: Track instruments, effects and no events of its own.
        let graph = live_only || clips;
        let track = profile == RuntimeScoreProfile::ScheduledTrack;
        let qualified = track || profile == RuntimeScoreProfile::QualifiedScheduled || graph;
        if self.mixer.enabled && !qualified {
            return Err(CompileError::new(
                "/blueData/mixer",
                "Scheduler mixer automation is not supported.",
            ));
        }
        if !graph
            && !track
            && self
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
        if self.mixer.enabled && self.mixer.panning && count > 2 {
            return Err(CompileError::new(
                "/blueData/projectProperties",
                format!(
                    "Unsupported project output channel count ({count}). Mixer panning requires mono or stereo output."
                ),
            ));
        }
        let mut arrangement = std::borrow::Cow::Borrowed(&self.assignment);
        if graph || track {
            self.prepare_track_instruments(&mut arrangement)?;
        }
        if clips {
            launcher::append_private_voices(self, &mut arrangement)?;
        }
        // Ordinary timeline generation resolves Track instrument numbers
        // from the expanded arrangement. Keep the independent event check.
        let track_events = if track {
            let tables = self.timeline_table_numbers(&arrangement);
            Some(
                self.score
                    .render_timeline(
                        0.,
                        -1.,
                        None,
                        Some((&mut arrangement, tables)),
                        &mut crate::project::host::Session::default(),
                        (count, 0.),
                    )?
                    .lines,
            )
        } else {
            None
        };
        let (arrangement, opcodes) = self.compile_opcodes(arrangement, session)?;
        self.validate_automation_bindings(&arrangement)?;
        let render = |opcodes, stub| {
            orchestra::render(
                &arrangement,
                &self.mixer,
                opcodes,
                orchestra::OutputLayout {
                    count,
                    mono_tracks: &Default::default(),
                    emit_metering: metering,
                    switches: graph,
                    stub,
                    definitions: &self.global_orc,
                },
                false,
                0.,
                shared,
            )
        };
        let original = opcodes.clone();
        let mut instruments = render(opcodes, false)?;
        let effect_opcodes = if graph {
            &instruments.effect_opcodes
        } else {
            ""
        };
        let opcodes = super::super::opcode_section(&instruments.opcodes.render(), effect_opcodes);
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
                if graph {
                    continue;
                }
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
                .filter(|&id| id > 0 && id.to_string() == a.id)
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
        if clips {
            launcher::qualify_statements("Global Score", &self.global_sco, true)?;
            launcher::qualify_statements(
                "an instrument's Global Score",
                &instruments.global_sco,
                false,
            )?;
            launcher::qualify_statements("Tables", &self.tables, false)?;
        }
        let events = if let Some(events) = track_events {
            events
        } else if graph {
            vec![]
        } else {
            self.score.render_notes(0., -1.)?.lines
        };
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
        if live_only {
            append_startup_tables(&mut score, &self.tables);
            append_startup_tables(&mut score, &self.global_sco);
            append_startup_tables(&mut score, &instruments.global_sco);
        } else if shared {
            score =
                tempo::global_score(&self.global_sco, &instruments.global_sco, &[], 0., -1., 0.)?;
            if !score.is_empty() {
                score.push('\n');
            }
        }
        let mut startup = RenderCsdResult::new(String::new());
        if !instruments.closed_effects.is_empty() {
            let stubbed = render(original, true)?;
            startup.stubbed = Some(super::Stubbed {
                from: opcodes.clone(),
                to: super::super::opcode_section(
                    &stubbed.opcodes.render(),
                    &stubbed.effect_opcodes,
                ),
                effects: std::mem::take(&mut instruments.closed_effects),
                applied: false,
            });
        }
        // Clips run no Score automation: every automated control starts at
        // its beat zero value, as the orchestra initializers do.
        let at_zero;
        let source = if clips && self.render_start != 0. {
            at_zero = BlueData {
                render_start: 0.,
                ..self.clone()
            };
            &at_zero
        } else {
            self
        };
        source.bind_playback(
            &mut startup,
            &arrangement,
            &instruments,
            if shared {
                Profile::Live
            } else {
                Profile::Playback
            },
        )?;
        if graph {
            let emitted_numbers: std::collections::HashSet<String> =
                enabled_targets.iter().map(u32::to_string).collect();
            let emitted_names: std::collections::HashSet<&str> = named.iter().copied().collect();
            startup.midi_instrument_targets.retain(|target| {
                emitted_numbers.contains(&target.runtime_instrument_id)
                    || emitted_names.contains(target.runtime_instrument_id.as_str())
            });
        }
        let reserved = (!live_only
            && !named.is_empty()
            && !self.properties.disk_entire
            && self.render_end > self.render_start)
            .then(|| instruments.reserve_id());
        let mut helpers = vec![];
        let mut duration = if shared { -1. } else { 0. };
        instruments.finish_mixer(&mut helpers, &mut duration)?;
        // The shared startup reuses the ordinary map for the same snapshot.
        startup.meter_binding_map = instruments.meter_binding_map;
        startup.string_channels = std::mem::take(&mut instruments.string_channels);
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
        structural.push_str(&instruments.string_init);
        let mut bindings = vec![];
        for param in &startup.parameters {
            let name = &param.compilation_var_name;
            writeln!(structural, "{name} chnexport \"{name}\", 3").unwrap();
            bindings.push(format!("{name}:{}", param.name));
        }
        let mut dependency_global = self.global_orc.clone();
        if !dependency_global.is_empty()
            && !dependency_global.ends_with('\n')
            && !structural.is_empty()
        {
            dependency_global.push('\n');
        }
        let mut csd_global = self.global_orc.clone();
        if !csd_global.is_empty() && !csd_global.ends_with('\n') && !instruments.prelude.is_empty()
        {
            csd_global.push('\n');
        }
        let tables = if live_only { "" } else { &self.tables };
        let mut sections = format!("\n\n{}\n\n{opcodes}\n\n", instruments.global_orc);
        let body_offset = sections.len();
        write!(
            sections,
            "{}\n\n</CsInstruments>\n\n<CsScore>\n\n{tables}\n\n{score}\n\n</CsScore>",
            instruments.body
        )
        .unwrap();
        let mut startup_dependency_signature = format!(
            "<StartupDependencies>\n<ParameterBindings>\n{}\n</ParameterBindings>\n<CsInstruments>\n{header}\n\n{dependency_global}{structural}{sections}\n</StartupDependencies>",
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
            "{}<CsoundSynthesizer>\n\n<CsInstruments>\n{header}{markers}\n\n{csd_global}{}",
            project_info(&self.properties),
            instruments.prelude
        );
        // The body follows the shared markers, channel seeds, globals and UDOs.
        // Keep the existing single non-Track catalog. A generated Track
        // number alone cannot prove ownership, even with only one strip.
        if clips
            && arrangement.iter().len() == self.mixer.sources.len()
            && match arrangement.iter().as_slice() {
                [writer] if writer.track.is_none() => true,
                [] => false,
                _ => {
                    super::super::live_mixer::shared_writers(self)
                        || super::super::live_mixer::shared_delay_writers(self)
                }
            }
        {
            let body = startup.csd_text.len() + body_offset;
            startup.live_mixer = instruments
                .live_mixer
                .take()
                .map(|layout| layout.offset(body));
        }
        startup.csd_text.push_str(&sections);
        startup.csd_text.push_str("\n\n</CsoundSynthesizer>");
        Ok(RuntimeScoreCsd {
            startup,
            events,
            enabled_targets,
            startup_dependency_signature,
        })
    }
}

impl ProjectDocument {
    /// An empty, parked transport publication with the project's live orchestra.
    pub fn prepare_live_input(&self) -> Result<ScheduledScore, CompileError> {
        self.prepare_live_input_with(false)
    }

    /// Park the live-input orchestra with an explicit metering request.
    pub fn prepare_live_input_with(&self, metering: bool) -> Result<ScheduledScore, CompileError> {
        let prepared =
            self.compilable()?
                .runtime_score_csd(RuntimeScoreProfile::LiveOnly, metering, None)?;
        Ok(ScheduledScore {
            source: std::sync::Arc::new(self.clone()),
            moved_body: None,
            document: self.document_id().into(),
            revision: self.revision(),
            startup: prepared.startup,
            startup_dependency_signature: prepared.startup_dependency_signature,
            instrument_numbers: prepared.enabled_targets,
            start_beat: 0.,
            // The parked shared wire requires a nonempty nominal beat range.
            // No Play command is issued for this publication.
            end_beat: 1.,
            bounded: false,
            tail_seconds: 0.,
            tempo: vec![ScheduledTempoPoint {
                beat: 0.,
                bpm: 60.,
                linear: false,
            }],
            events: vec![],
        })
    }

    /// Prepare the parked live-input orchestra together with its live control plan.
    pub fn prepare_live_input_plan(
        &self,
    ) -> Result<(ScheduledScore, crate::project::EnginePlan), CompileError> {
        self.prepare_live_input_plan_with(false)
    }

    /// Prepare the live-input plan with an explicit metering request.
    pub fn prepare_live_input_plan_with(
        &self,
        metering: bool,
    ) -> Result<(ScheduledScore, crate::project::EnginePlan), CompileError> {
        let score = self.prepare_live_input_with(metering)?;
        let plan = self.bind_live_input_plan(score.startup.clone())?;
        Ok((score, plan))
    }
}

fn append_startup_tables(destination: &mut String, source: &str) {
    use crate::project::opcode::{InactiveSpan, active_code_with_spans};

    let mut uncommented = source.as_bytes().to_vec();
    let active = active_code_with_spans(source, |range, kind| {
        if matches!(kind, InactiveSpan::BlockComment) {
            for byte in &mut uncommented[range] {
                if !matches!(*byte, b'\r' | b'\n') {
                    *byte = b' ';
                }
            }
        }
    });
    let uncommented = String::from_utf8(uncommented).expect("comment masking preserves UTF-8");
    for (active, original) in active.lines().zip(uncommented.lines()) {
        let active = active.trim_start();
        let Some(opcode) = active.chars().next() else {
            continue;
        };
        let fields = &active[opcode.len_utf8()..];
        if fields.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            continue;
        }
        if matches!(opcode, 's' | 'S' | 'e' | 'E') {
            break;
        }
        if matches!(opcode, 'f' | 'F') && !active.contains(['#', '$', '\\']) {
            let mut fields = fields.split_ascii_whitespace();
            if fields
                .next()
                .and_then(|id| id.parse::<i32>().ok())
                .is_some_and(|id| id > 0)
                && fields.next().and_then(|time| time.parse::<f64>().ok()) == Some(0.)
                && fields.next().is_some()
            {
                writeln!(destination, "{}", original.trim()).unwrap();
            }
        }
    }
}

#[cfg(test)]
mod live_input_tests {
    use super::*;

    #[test]
    fn parked_graph_keeps_startup_tables_but_never_compiles_timeline_events() {
        let xml = include_str!("../../../../../../fixtures/scheduled-piano-roll.blue")
            .replace("</arrangement>", r#"<instrumentAssignment arrangementId="2" isEnabled="true">
                <instrument type="blue.orchestra.GenericInstrument">
                    <instrumentText>aTone poscil p5, p4
outs aTone, aTone</instrumentText>
                </instrument>
            </instrumentAssignment></arrangement>"#)
            .replace("<score>", "<mixer><enabled>true</enabled><extraRenderTime>8.01</extraRenderTime></mixer><tables>f1 0 1024 10 1\nf6 0\nf7 0 1024 \\\n10 1\nf8 0 $MACRO</tables><globalOrcSco><globalSco>/*\nf2 0 1024 10 1\n*/\nf3 0 1024 10 1\ni 2 0 1 440 0.8\nf4 1 1024 10 1\ns\nf5 0 1024 10 1</globalSco></globalOrcSco><score>");
        let mut document = ProjectDocument::default();
        let loaded = document.load_xml(&xml, "two-voices.blue", "live-input");
        assert!(loaded.ok, "{loaded:?}");
        assert!(document.prepare_scheduled_score().is_err());
        assert!(document.prepare_clip_score().is_err());
        let live = document.prepare_live_input().unwrap();
        assert!(live.events.is_empty());
        assert_eq!(live.instrument_numbers, [1, 2]);
        let (_, startup) = live.startup.csd_text.split_once("<CsScore>").unwrap();
        assert!(startup.contains("f1 0 1024 10 1"));
        assert!(startup.contains("f3 0 1024 10 1"));
        assert!(startup.contains("i\"BlueMixer\"\t0.0\t-1\n"));
        for excluded in ["f2 ", "f4 ", "f5 ", "f6 ", "f7 ", "f8 ", "i 2 ", "i1"] {
            assert!(!startup.contains(excluded), "{startup}");
        }
    }

    #[test]
    fn live_input_rejects_zero_instrument_id_and_multichannel_panning() {
        let base = include_str!("../../../../../../fixtures/scheduled-piano-roll.blue");

        let zero_id = base.replace("arrangementId=\"1\"", "arrangementId=\"0\"");
        let mut document = ProjectDocument::default();
        assert!(document.load_xml(&zero_id, "zero.blue", "live-input").ok);
        assert!(document.prepare_live_input().is_err());

        let multichannel = base
            .replace("<channels>2</channels>", "<channels>4</channels>")
            .replace(
                "<score>",
                "<mixer panningEnabled=\"true\"><enabled>true</enabled></mixer><score>",
            );
        let mut document = ProjectDocument::default();
        assert!(
            document
                .load_xml(&multichannel, "quad.blue", "live-input")
                .ok
        );
        let err = document.prepare_live_input().unwrap_err();
        assert!(err.message.contains("Mixer panning"), "{err:?}");
    }

    #[test]
    fn live_input_plan_includes_tracks_and_named_targets_excluding_empty_bodies() {
        let xml = include_str!("../../../../../../fixtures/scheduled-piano-roll.blue")
            .replace(
                "</arrangement>",
                r#"<instrumentAssignment arrangementId="Lead" isEnabled="true">
                    <instrument type="blue.orchestra.GenericInstrument">
                        <name>Lead</name>
                        <instrumentText>aTone poscil p5, p4
outs aTone, aTone</instrumentText>
                    </instrument>
                </instrumentAssignment>
                <instrumentAssignment arrangementId="Empty" isEnabled="true">
                    <instrument type="blue.orchestra.GenericInstrument">
                        <name>Empty</name>
                        <instrumentText></instrumentText>
                    </instrument>
                </instrumentAssignment></arrangement>"#,
            )
            .replace(
                "</score>",
                r#"<trackLayerGroup name="Tracks" uniqueId="tg">
                    <tracks><track name="T1" uniqueId="t1">
                        <instrument type="blue.orchestra.GenericInstrument" enabled="true">
                            <instrumentText>outs p5, p5</instrumentText>
                        </instrument>
                    </track>
                    <track name="T2" uniqueId="t2">
                        <instrument type="blue.orchestra.GenericInstrument" enabled="true">
                            <instrumentText></instrumentText>
                        </instrument>
                    </track></tracks>
                </trackLayerGroup></score>"#,
            );
        let mut document = ProjectDocument::default();
        let loaded = document.load_xml(&xml, "targets.blue", "live-input");
        assert!(loaded.ok, "{loaded:?}");
        let (score, _plan) = document.prepare_live_input_plan().unwrap();
        let targets = &score.startup.midi_instrument_targets;
        assert!(
            targets
                .iter()
                .any(|t| t.kind == "orchestra" && t.runtime_instrument_id == "1")
        );
        assert!(
            targets
                .iter()
                .any(|t| t.kind == "orchestra" && t.runtime_instrument_id == "Lead")
        );
        assert!(
            targets
                .iter()
                .any(|t| t.kind == "track" && t.track_id.as_deref() == Some("t1"))
        );
        assert!(!targets.iter().any(|t| t.runtime_instrument_id == "Empty"));
        assert!(!targets.iter().any(|t| t.track_id.as_deref() == Some("t2")));
        assert!(
            score
                .startup
                .csd_text
                .contains(";@blue-project-performance-targets Lead")
        );
        let rows = document.instrument_targets();
        let lead_key = document
            .assignment_key(&rows.iter().find(|r| r.arrangement_id == "Lead").unwrap().id)
            .unwrap();
        assert_eq!(
            document.orchestra_input_target(&lead_key),
            Some(crate::project::OrchestraInputTarget::Named("Lead".into()))
        );
        let empty_key = document
            .assignment_key(
                &rows
                    .iter()
                    .find(|r| r.arrangement_id == "Empty")
                    .unwrap()
                    .id,
            )
            .unwrap();
        assert_eq!(document.orchestra_input_target(&empty_key), None);
    }

    #[test]
    fn live_input_plan_supports_bsb_mixer_controls_and_gates_with_automated_isolation() {
        use crate::project::{BsbEdit, MixerEdit, ProjectOperation};

        let xml = include_str!("../../../../../../fixtures/scheduled-parameter-mixer.blue")
            .replace(
                "uniqueId=\"source-pan\" min=\"0\" max=\"1\" value=\"0.25\" bdresolution=\"-1\"/>",
                "uniqueId=\"source-pan\" min=\"0\" max=\"1\" value=\"0.25\" bdresolution=\"-1\" automationEnabled=\"true\"><line version=\"2\" min=\"0\" max=\"1\" bdresolution=\"-1\" rightBound=\"false\"><linePoint x=\"0\" y=\"0.25\"/><linePoint x=\"4\" y=\"0.75\"/></line></parameter>",
            )
            .replace(
                "<score>",
                "<globalOrcSco><globalSco>t 0 120 4 60</globalSco></globalOrcSco><score>",
            );
        let mut document = ProjectDocument::default();
        let loaded = document.load_xml(&xml, "controls.blue", "live-input");
        assert!(loaded.ok, "{loaded:?}");
        let (_score, plan) = document.prepare_live_input_plan().unwrap();
        let pan = plan
            .controls
            .iter()
            .find(|c| c.parameter_id == "source-pan")
            .unwrap();
        assert!(pan.manual_locked);
        assert!(pan.automation.is_none());
        let gain = plan
            .controls
            .iter()
            .find(|c| c.parameter_id == "voice-gain")
            .unwrap();
        assert!(!gain.manual_locked);
        let initial = plan.live_state(&document).unwrap();

        let owner = document.instrument_targets()[0].id.clone();
        document
            .submit(ProjectOperation::Arrangement(document.arrangement_patch(
                crate::project::ArrangementEdit::Bsb {
                    target: owner,
                    edit: BsbEdit::SetValue {
                        widget: "voice-knob".into(),
                        value: 0.25,
                    },
                },
            )))
            .unwrap();
        let after_bsb = plan.live_state(&document).unwrap();
        let delta = initial.update_to(&after_bsb).unwrap();
        assert_eq!(delta.values.len(), 1);
        assert_eq!(delta.values[0].parameter_id, "voice-gain");
        assert_eq!(delta.values[0].value, 0.25);

        let source_channel = document
            .mixer_snapshot()
            .channels
            .into_iter()
            .find(|c| c.name == "1")
            .unwrap()
            .id;
        document
            .submit(ProjectOperation::Mixer(document.mixer_patch(
                MixerEdit::SetChannelLevel {
                    target: source_channel.clone(),
                    level: -12.0,
                },
            )))
            .unwrap();
        let after_fader = plan.live_state(&document).unwrap();
        let delta = after_bsb.update_to(&after_fader).unwrap();
        assert_eq!(delta.values.len(), 1);
        assert_eq!(delta.values[0].parameter_id, "source-level");
        assert_eq!(delta.values[0].value, -12.0);

        document
            .submit(ProjectOperation::Mixer(document.mixer_patch(
                MixerEdit::SetChannelGates {
                    target: source_channel,
                    muted: Some(true),
                    solo: Some(false),
                },
            )))
            .unwrap();
        let after_mute = plan.live_state(&document).unwrap();
        let delta = after_fader.update_to(&after_mute).unwrap();
        assert!(delta.values.is_empty());
        assert!(delta.gates.is_some());
    }
}
