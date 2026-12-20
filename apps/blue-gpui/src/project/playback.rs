//! One explicit Play request owns its document, host access and render range.
use crate::engine::{MeterLayout, MeterStrip, meter_layout_supported};
use blue_data::project::{
    CsdOptions, EnginePlan, MeterBindingMap, MeterChannelKind, MixerChannelKind, ProjectDocument,
    TransportPatch,
};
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
    pub(super) path: Option<PathBuf>,
}

impl PlaybackScope {
    pub(crate) fn directory(&self) -> Option<&Path> {
        self.path.as_deref().and_then(Path::parent)
    }

    pub(crate) fn looping(&self) -> bool {
        self.transport.range.looping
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
}

impl PlaybackSnapshot {
    pub(super) fn metering_requested(document: &ProjectDocument) -> bool {
        document
            .realtime_meter_dimensions()
            .is_some_and(|(strips, outputs)| meter_layout_supported(strips, outputs))
    }

    /// Compile a candidate for the shared transport. Loops and meter reads
    /// use the ordinary pass. Player also checks ownership of live writes.
    pub(crate) fn scheduled(&self) -> Option<blue_data::project::ScheduledScore> {
        if self.scope.looping() || self.emit_metering {
            return None;
        }
        self.document.prepare_scheduled_score().ok()
    }

    pub(crate) fn has_host(&self) -> bool {
        self.host.is_some()
    }

    pub(crate) fn compile(
        self,
        cancelled: Arc<AtomicBool>,
        jobs: Arc<Mutex<()>>,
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
        };
        let Ok(_guard) = jobs.lock() else {
            return completion;
        };
        if cancelled.load(Ordering::Acquire) {
            completion.result = Err("Compilation cancelled".into());
            return completion;
        }
        let options = CsdOptions { emit_metering };
        let mut host = host.unwrap_or_default();
        host.cancelled = cancelled;
        let (plan, channels) = blue_host::compile_playback_observed(&document, &host, options);
        if let Some(observed) = &mut completion.host_channels {
            *observed = channels;
        }
        completion.result = plan.and_then(|plan| {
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
            Ok(Arc::new(plan))
        });
        completion
    }
}

fn bind_meter_layout(
    scope: &PlaybackScope,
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
    MeterLayout::new(
        scope.transport.document.clone(),
        scope.transport.revision,
        outputs,
        strips,
    )
}
