//! One explicit Play request owns its document, host access and render range.
use crate::engine::{MeterLayout, MeterStrip, meter_layout_supported};
use blue_data::project::{
    CsdOptions, EnginePlan, MeterBindingMap, MeterChannelKind, MixerChannelKind, ProjectDocument,
    ScheduledScore, StockScore, TransportPatch,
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
    pub(crate) shared_score: Option<SharedScore>,
}

pub(crate) enum SharedScore {
    Scheduled(ScheduledScore),
    Stock(StockScore),
}

impl PlaybackSnapshot {
    pub(super) fn metering_requested(document: &ProjectDocument) -> bool {
        document
            .realtime_meter_dimensions()
            .is_some_and(|(strips, outputs)| meter_layout_supported(strips, outputs))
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
            shared_score: None,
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
            if !completion.scope.looping()
                && !emit_metering
                && !host.cancelled.load(Ordering::Acquire)
            {
                completion.shared_score = document
                    .prepare_scheduled_score()
                    .ok()
                    .map(SharedScore::Scheduled)
                    .or_else(|| {
                        if host_granted {
                            return None;
                        }
                        document
                            .prepare_stock_score(&plan)
                            .ok()
                            .map(SharedScore::Stock)
                    });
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

#[cfg(test)]
mod tests {
    use super::*;

    const SCHEDULED: &str = include_str!("../../../../rust/fixtures/scheduled-piano-roll.blue");

    fn prepare(xml: &str, host: Option<blue_host::Options>) -> PlaybackCompletion {
        let mut document = ProjectDocument::default();
        assert!(document.load_xml(xml, "score.blue", "shared-score").ok);
        let transport = document.transport().unwrap().patch;
        PlaybackSnapshot {
            scope: PlaybackScope {
                transport,
                path: None,
            },
            document,
            host,
            emit_metering: false,
        }
        .compile(Arc::default(), Arc::default())
    }

    #[test]
    fn shared_score_keeps_scheduled_priority_and_ordinary_fallback_available() {
        use crate::test_support::SINE;

        let scheduled = prepare(SCHEDULED, None);
        assert!(scheduled.result.is_ok());
        assert!(matches!(
            scheduled.shared_score,
            Some(SharedScore::Scheduled(_))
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
