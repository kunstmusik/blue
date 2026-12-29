//! One explicit Play request owns its document, host access and render range.
use crate::engine::{MeterLayout, MeterStrip, meter_layout_supported};
use blue_data::project::{
    CsdOptions, EngineLiveState, EnginePlan, LiveControlError, MeterBindingMap, MeterChannelKind,
    MixerChannelKind, ProjectDocument, ScheduledScore, StockScore, TransportPatch,
};
use blue_host::{Options, PreparedTrackMedia, TrackMediaPreparationError, engine::EngineError};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PlaybackScope {
    pub(super) transport: TransportPatch,
    pub(super) directory: Option<PathBuf>,
}

impl PlaybackScope {
    pub(crate) fn directory(&self) -> Option<&Path> {
        self.directory.as_deref()
    }

    pub(crate) fn looping(&self) -> bool {
        self.transport.range.looping
    }

    /// Whether both are of one project, at any revision and wherever it has
    /// since been saved.
    pub(crate) fn same_project(&self, other: &Self) -> bool {
        self.transport.document == other.transport.document
    }

    pub(crate) fn matches_plan(&self, plan: &EnginePlan) -> bool {
        self.transport.document == plan.document
            && self.transport.revision == plan.revision
            && self.transport.range.start == plan.render_start
    }
}

pub(crate) struct PlaybackSnapshot {
    pub(super) scope: PlaybackScope,
    pub(super) document: ProjectDocument,
    pub(super) host: Option<blue_host::Options>,
    pub(super) emit_metering: bool,
}

pub(crate) struct PlaybackCompletion {
    pub(crate) scope: PlaybackScope,
    pub(crate) result: Result<Arc<EnginePlan>, String>,
    pub(crate) meter_layout: Option<MeterLayout>,
    pub(crate) host_channels: Option<HashMap<String, u32>>,
    pub(crate) live: Option<EngineLiveState>,
    pub(crate) shared_score: Option<SharedScore>,
    pub(crate) mixer: Option<crate::engine::MixerStartup>,
}

pub(crate) enum SharedScore {
    Scheduled(
        ScheduledScore,
        Option<Box<blue_data::project::LiveOrchestraPlan>>,
    ),
    Stock(StockScore),
    TrackMedia(PreparedTrackMedia, Arc<EnginePlan>),
}

impl PlaybackSnapshot {
    pub(super) fn metering_requested(document: &ProjectDocument) -> bool {
        metering_requested(document)
    }

    /// The project as Play was asked for it.
    /// The launch options and permissions that this was taken with.
    pub(crate) fn host(&self) -> Option<&blue_host::Options> {
        self.host.as_ref()
    }

    /// Only the explicit audio grant travels to the ordinary Score reader.
    /// Keep the launch snapshot's search hints and revocation identity.
    pub(crate) fn mixer_audio(&self) -> Option<blue_host::Options> {
        let host = self.host()?;
        Some(
            blue_host::Options {
                audio_root: Some(host.audio_root.clone()?),
                audio_revoked: host.audio_revoked.clone(),
                project_dir: host.project_dir.clone(),
                ..Default::default()
            }
            .with_project_media(&self.document),
        )
    }

    pub(crate) fn document(&self) -> &ProjectDocument {
        &self.document
    }

    pub(crate) fn has_host(&self) -> bool {
        self.host.is_some()
    }

    /// An explicit Play request for the whole of a loaded document.
    #[cfg(test)]
    pub(crate) fn for_test(document: ProjectDocument, emit_metering: bool) -> Self {
        let transport = document.transport().unwrap().patch;
        Self {
            scope: PlaybackScope {
                transport,
                directory: None,
            },
            document,
            host: None,
            emit_metering,
        }
    }

    #[cfg(all(test, unix))]
    pub(crate) fn with_host(mut self, host: blue_host::Options) -> Self {
        self.host = Some(host);
        self
    }

    /// Only the plan, compiled as Play compiles it. Unlike Play this does not
    /// wait for the running performance's job lock.
    pub(crate) fn compile_plan(
        self,
        cancelled: Arc<AtomicBool>,
    ) -> Result<Arc<EnginePlan>, String> {
        let mut host = self.host.unwrap_or_default();
        host.cancelled = cancelled;
        let options = CsdOptions {
            emit_metering: self.emit_metering,
        };
        blue_host::compile_playback_observed(&self.document, &host, options)
            .0
            .map(Arc::new)
            .map_err(crate::script_permission::app_wording)
    }

    #[cfg(test)]
    pub(crate) fn compile(
        self,
        cancelled: Arc<AtomicBool>,
        jobs: Arc<Mutex<()>>,
    ) -> PlaybackCompletion {
        self.compile_with_runtime(cancelled, jobs, &Default::default())
    }

    pub(crate) fn compile_with_runtime(
        self,
        cancelled: Arc<AtomicBool>,
        jobs: Arc<Mutex<()>>,
        runtime: &crate::engine::runtime::Runtime,
    ) -> PlaybackCompletion {
        let Self {
            scope,
            document,
            host,
            emit_metering,
        } = self;
        let mut completion = PlaybackCompletion {
            scope,
            result: Err("Playback worker interrupted".into()),
            meter_layout: None,
            host_channels: host.as_ref().map(|_| HashMap::new()),
            live: None,
            shared_score: None,
            mixer: None,
        };
        let Ok(_guard) = jobs.lock() else {
            return completion;
        };
        if cancelled.load(Ordering::Acquire) {
            completion.result = Err("Compilation cancelled".into());
            return completion;
        }
        let options = CsdOptions { emit_metering };
        let host_granted = host.is_some();
        let mut host = host.unwrap_or_default();
        host.cancelled = cancelled;
        let (plan, channels) = blue_host::compile_playback_observed(&document, &host, options);
        if let Some(observed) = &mut completion.host_channels {
            *observed = channels;
        }
        let plan = plan.map_err(crate::script_permission::app_wording);
        completion.result = plan.and_then(|plan| {
            let plan = Arc::new(plan);
            // Qualify once, before choosing between ordinary, looping and
            // shared playback. Clips must inherit this same decision.
            completion.live = initial_bindings(plan.live_state(&document))?;
            if emit_metering {
                completion.meter_layout = Some(
                    plan.playback
                        .meter_binding_map
                        .as_ref()
                        .and_then(|bindings| {
                            bind_meter_layout(&completion.scope, &document, bindings)
                        })
                        .ok_or("Cannot bind the requested Mixer meters to this playback.")?,
                );
            }
            if !completion.scope.looping() && !host.cancelled.load(Ordering::Acquire) {
                completion.shared_score = prepare_shared_score(
                    &document,
                    &plan,
                    &host,
                    host_granted,
                    runtime,
                    emit_metering,
                    completion
                        .live
                        .as_ref()
                        .is_some_and(EngineLiveState::requires_ordinary_writer),
                )?;
            }
            if !completion.scope.looping()
                && completion.shared_score.is_none()
                && !document.has_launch_items()
                && plan.playback.mixer_gate_bindings.is_some()
                && !host.cancelled.load(Ordering::Acquire)
            {
                use crate::engine::MixerStartup;
                completion.mixer = MixerStartup::try_prepare(&document, &plan)?;
            }
            Ok(plan)
        });
        completion
    }
}

fn initial_bindings(
    result: Result<EngineLiveState, LiveControlError>,
) -> Result<Option<EngineLiveState>, String> {
    match result {
        Ok(state) => Ok(Some(state)),
        Err(error @ LiveControlError::StateUnavailable) => Err(error.to_string()),
        Err(_) => Ok(None),
    }
}

/// `metering` is the ordinary plan's decision. A shared candidate and the
/// plan it may replace must carry the same taps and binding map.
fn prepare_shared_score(
    document: &ProjectDocument,
    plan: &Arc<EnginePlan>,
    host: &Options,
    host_granted: bool,
    runtime: &crate::engine::runtime::Runtime,
    metering: bool,
    writes: bool,
) -> Result<Option<SharedScore>, String> {
    // Bind the assignment to this exact writer generation. Other writable
    // layouts still get a chance to play as a plain scheduled Score.
    let orchestra = if writes {
        document.prepare_writable_live_orchestra(plan, metering)
    } else {
        document.prepare_live_orchestra_with(metering)
    };
    if let Ok(orchestra) = orchestra {
        return Ok(Some(SharedScore::Scheduled(
            orchestra.score().clone(),
            Some(Box::new(orchestra)),
        )));
    }
    if let Ok(score) = document.prepare_scheduled_score_with(metering) {
        return Ok(Some(SharedScore::Scheduled(score, None)));
    }
    if !host_granted {
        return Ok(document
            .prepare_stock_score_with(plan, metering)
            .ok()
            .map(SharedScore::Stock));
    }
    if host.audio_root.is_none() || host.java.is_some() || host.javascript {
        return Ok(None);
    }
    // Only the ordinary writer hosts live effect inserts and routing.
    if !document.has_launch_items() && document.prepare_live_mixer_startup(plan).is_ok() {
        return Ok(None);
    }
    // The ordinary plan is already compiled for fallback. This separate
    // native-only snapshot reads eligible WAVs and evaluates no scripts.
    let engine = runtime.resolve().ok();
    let paths = engine
        .as_ref()
        .map(|(exe, library)| (exe.as_path(), library.as_deref()));
    match blue_host::prepare_track_media_with_runtime(document, host, paths, plan, metering) {
        Ok(media) if media.matches_plan(plan) => {
            Ok(Some(SharedScore::TrackMedia(media, plan.clone())))
        }
        Ok(_) => {
            Err("Track recording changed between compilation and preparation. Play again.".into())
        }
        Err(
            TrackMediaPreparationError::Ineligible(_)
            | TrackMediaPreparationError::Media(EngineError::UnsupportedCapability(_)),
        ) => Ok(None),
        Err(error) => Err(format!("Cannot prepare Track media: {error}")),
    }
}

fn bind_meter_layout(
    scope: &PlaybackScope,
    document: &ProjectDocument,
    bindings: &MeterBindingMap,
) -> Option<MeterLayout> {
    meter_layout(
        scope.transport.document.clone(),
        scope.transport.revision,
        document,
        bindings,
    )
}

/// Whether the project asks for Mixer meters. One rule admits the ordinary
/// layout and every shared session of the same snapshot.
pub(crate) fn metering_requested(document: &ProjectDocument) -> bool {
    document
        .realtime_meter_dimensions()
        .is_some_and(|(strips, outputs)| meter_layout_supported(strips, outputs))
}

/// The ordinary layout is also the shared layout: it names the playback
/// snapshot `document` and `revision` describe, so a report can never be
/// attributed to another project or revision.
pub(crate) fn meter_layout(
    document_id: String,
    revision: u32,
    document: &ProjectDocument,
    bindings: &MeterBindingMap,
) -> Option<MeterLayout> {
    let (strips, outputs) = document.realtime_meter_dimensions()?;
    if (strips, outputs) != (bindings.entries.len(), bindings.nchnls)
        || !meter_layout_supported(strips, outputs)
    {
        return None;
    }
    let strips = bindings
        .entries
        .iter()
        .map(|entry| {
            let kind = match entry.kind {
                MeterChannelKind::Source => MixerChannelKind::Source,
                MeterChannelKind::Sub => MixerChannelKind::Submix,
                MeterChannelKind::Master => MixerChannelKind::Master,
            };
            let strip_id = document.mixer_channel_id_at(kind, entry.channel_index)?;
            Some(MeterStrip {
                csd_key: entry.csd_key.clone(),
                strip_id,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    MeterLayout::new(document_id, revision, outputs, strips)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untrusted_initial_bindings_cannot_select_a_fallback() {
        assert!(initial_bindings(Err(LiveControlError::StateUnavailable)).is_err());
        assert!(
            initial_bindings(Err(LiveControlError::Unsupported))
                .unwrap()
                .is_none()
        );
    }

    const SCHEDULED: &str = include_str!("../../../../rust/fixtures/scheduled-piano-roll.blue");

    fn prepare(xml: &str, host: Option<blue_host::Options>) -> PlaybackCompletion {
        let mut document = ProjectDocument::default();
        assert!(document.load_xml(xml, "score.blue", "shared-score").ok);
        let transport = document.transport().unwrap().patch;
        PlaybackSnapshot {
            scope: PlaybackScope {
                transport,
                directory: None,
            },
            document,
            host,
            emit_metering: false,
        }
        .compile(Arc::default(), Arc::default())
    }

    #[test]
    #[cfg(unix)]
    fn retargeted_track_cannot_pair_with_the_original_fallback() {
        use crate::test_support::{TRACK_MEDIA, write_track_wave};
        let dir = tempfile::tempdir().unwrap();
        let link = dir.path().join("source.wav");
        write_track_wave(&dir.path().join("a.wav"), 8192, -4096);
        write_track_wave(&dir.path().join("b.wav"), -8192, 4096);
        std::os::unix::fs::symlink("a.wav", &link).unwrap();
        let options = Options {
            audio_root: Some(dir.path().canonicalize().unwrap()),
            ..Default::default()
        };
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(TRACK_MEDIA, "track.blue", "retargeted").ok);
        let plan = Arc::new(
            blue_host::compile_playback_observed(&doc, &options, Default::default())
                .0
                .unwrap(),
        );
        assert!(matches!(
            prepare_shared_score(
                &doc,
                &plan,
                &options,
                true,
                &Default::default(),
                false,
                false
            ),
            Ok(Some(SharedScore::TrackMedia(..)))
        ));
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink("b.wav", &link).unwrap();
        assert!(
            matches!(prepare_shared_score(&doc,&plan,&options,true,&Default::default(), false, false),Err(message) if message.contains("changed between"))
        );
        // If the new recording also violates reader eligibility, an
        // Ineligible result would play the stale ordinary plan.
        let replacement = dir.path().join("b.wav");
        let mut bytes = std::fs::read(&replacement).unwrap();
        bytes[22..24].copy_from_slice(&1u16.to_le_bytes());
        bytes[28..32].copy_from_slice(&96_000u32.to_le_bytes());
        bytes[32..34].copy_from_slice(&2u16.to_le_bytes());
        std::fs::write(replacement, bytes).unwrap();
        assert!(matches!(
            blue_host::prepare_track_media(&doc, &options),
            Err(TrackMediaPreparationError::Ineligible(_))
        ));
        assert!(
            matches!(prepare_shared_score(&doc,&plan,&options,true,&Default::default(), false, false),Err(message) if message.contains("changed between"))
        );
    }

    #[test]
    fn scheduled_mono_track_keeps_its_reader_when_the_pan_companion_is_available() {
        use crate::test_support::{TRACK_MEDIA, write_mono_track_wave};
        let dir = tempfile::tempdir().unwrap();
        write_mono_track_wave(&dir.path().join("source.wav"), 8192, 1);
        let xml = TRACK_MEDIA
            .replace("<enabled>false</enabled>", "<enabled>true</enabled>")
            .replace("<mixer>", r#"<mixer panningEnabled="true">"#)
            .replace(
                "<numChannels>2</numChannels>",
                "<numChannels>1</numChannels>",
            );
        let ready = prepare(
            &xml,
            Some(Options {
                audio_root: Some(dir.path().canonicalize().unwrap()),
                ..Default::default()
            }),
        );
        assert_eq!(ready.host_channels.unwrap().get("source.wav"), Some(&1));
        assert!(ready.mixer.is_none());
        assert!(matches!(
            ready.shared_score,
            Some(SharedScore::TrackMedia(..))
        ));
    }

    #[test]
    fn authorized_track_without_mixer_prepares_media_and_keeps_the_ordinary_plan() {
        use crate::test_support::{TRACK_MEDIA, write_track_wave};

        let dir = tempfile::tempdir().unwrap();
        let options = || Options {
            audio_root: Some(dir.path().canonicalize().unwrap()),
            ..Default::default()
        };
        write_track_wave(&dir.path().join("source.wav"), 8192, -4096);
        let ungranted = prepare(TRACK_MEDIA, None);
        assert!(ungranted.result.is_err());
        assert!(ungranted.shared_score.is_none());

        let prepared = prepare(TRACK_MEDIA, Some(options()));
        let ordinary = prepared.result.unwrap();
        assert!(ordinary.controls.is_empty());
        assert_eq!(prepared.host_channels.unwrap().get("source.wav"), Some(&2));
        let Some(SharedScore::TrackMedia(media, owner)) = prepared.shared_score else {
            panic!("Authorized Track audio must reach the shared reader");
        };
        assert!(Arc::ptr_eq(&ordinary, &owner));
        assert_eq!(
            media.scope(),
            (
                ordinary.document.as_str(),
                ordinary.revision,
                ordinary.render_start
            )
        );

        let mixed = TRACK_MEDIA.replace("<enabled>false</enabled>", "<enabled>true</enabled>");
        // A mixer that takes live inserts and routing keeps the writer that hosts them.
        let live = prepare(&mixed, Some(options()));
        assert!(live.mixer.is_some() && live.shared_score.is_none());

        let mixed = mixed.replace("<mixer>", r#"<mixer panningEnabled="true">"#);
        let metered = prepare(&mixed, Some(options()));
        let ordinary = metered.result.unwrap();
        assert!(ordinary.playback.mixer_gate_bindings.is_some());
        assert!(metered.mixer.is_none());
        let Some(SharedScore::TrackMedia(media, _)) = metered.shared_score else {
            panic!("A dry Track mixer must reach the shared reader");
        };
        assert!(media.matches_plan(&ordinary) && media.matches_catalog(&ordinary));
        assert!(!ordinary.controls.is_empty());

        let looped = TRACK_MEDIA.replace(
            "</blueData>",
            "<loopRendering>true</loopRendering></blueData>",
        );
        let looped = prepare(&looped, Some(options()));
        assert!(looped.result.is_ok());
        assert!(looped.shared_score.is_none());
    }

    #[test]
    #[ignore = "requires BLUE_ENGINE_PATH and Csound for prepared Track rendering"]
    fn calibrated_track_prepares_from_onset_and_falls_back_for_mid_sync() {
        use crate::test_support::write_track_wave;
        let dir = tempfile::tempdir().unwrap();
        write_track_wave(&dir.path().join("source.wav"), 8192, -4096);
        let options = || {
            Some(blue_host::Options {
                audio_root: Some(dir.path().canonicalize().unwrap()),
                ..Default::default()
            })
        };
        let xml = include_str!("../../../../rust/fixtures/scheduled-track-excerpt.blue")
            .replace(
                "<subjectiveDuration type=\"SECONDS\"><totalSeconds>0.503</totalSeconds></subjectiveDuration>",
                "<duration>0.503</duration>",
            )
            .replace("mode=\"original\"", "mode=\"sync\" sourceBpm=\"60\"");
        let mid = prepare(&xml, options());
        assert!(mid.result.is_ok());
        assert!(mid.shared_score.is_none());
        let onset = prepare(
            &xml.replace("<renderStartTime>1.25", "<renderStartTime>1"),
            options(),
        );
        let ordinary = onset.result.unwrap();
        let Some(SharedScore::TrackMedia(media, owner)) = onset.shared_score else {
            panic!("an authorized Sync onset should use scheduled playback");
        };
        assert!(Arc::ptr_eq(&ordinary, &owner));
        assert!(media.matches_plan(&ordinary));
    }

    #[test]
    fn writable_builder_uses_the_compiled_writer_and_keeps_plain_schedule_fallback() {
        let xml = include_str!("../../../../rust/fixtures/scheduled-parameter-mixer.blue")
            .replace("<enabled>true</enabled>", "<enabled>false</enabled>")
            .replace("blueMixerOut aTone, aTone", "outs aTone, aTone");
        let prepared = prepare(&xml, None);
        let writer = prepared.result.unwrap();
        assert!(prepared.live.unwrap().requires_ordinary_writer());
        let Some(SharedScore::Scheduled(_, Some(startup))) = prepared.shared_score else {
            panic!("Missing writable Orchestra");
        };
        assert!(startup.matches_live_writer(&writer));

        // The same binding can still take immediate writes when the voice
        // doesn't qualify for definition replacement.
        let other = prepare(
            &xml.replace("BSBKnob", "BSBHSlider")
                .replace("<label>Gain</label>", "<bdresolution>-1</bdresolution>"),
            None,
        );
        assert!(other.live.unwrap().requires_ordinary_writer());
        assert!(matches!(
            other.shared_score,
            Some(SharedScore::Scheduled(_, None))
        ));
    }

    #[test]
    fn shared_score_keeps_scheduled_priority_and_ordinary_fallback_available() {
        use crate::test_support::SINE;

        let scheduled = prepare(SCHEDULED, None);
        assert!(scheduled.result.is_ok());
        assert!(matches!(
            scheduled.shared_score,
            Some(SharedScore::Scheduled(..))
        ));

        let stock = prepare(SINE, None);
        let ordinary = stock.result.unwrap();
        let Some(SharedScore::Stock(stock)) = stock.shared_score else {
            panic!("Expected the stock candidate");
        };
        fn score(plan: &EnginePlan) -> &str {
            plan.playback.csd_text.split_once("<CsScore>").unwrap().1
        }
        assert_eq!(score(&ordinary), score(&stock.plan));
        assert!(
            !ordinary
                .playback
                .csd_text
                .contains(";@blue-score-shared-stock-v1")
        );

        let granted = prepare(SINE, Some(blue_host::Options::default()));
        assert!(granted.result.is_ok());
        assert!(granted.shared_score.is_none());
        let looped = SINE.replace(
            "</blueData>",
            "<loopRendering>true</loopRendering></blueData>",
        );
        let looped = prepare(&looped, None);
        assert!(looped.result.is_ok());
        assert!(looped.shared_score.is_none());
    }
}
