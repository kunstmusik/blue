//! One latest complete mixer snapshot per pass. Superseded snapshots
//! can be discarded until publication starts. Never hold the UI lock
//! across compilation or native delivery.
use super::{DeliveryError, EngineSession, Live, ProjectDocument, Queue};
use crate::engine::Log;
use blue_data::project::{LiveEdit, LiveMixerRoutingStartup, LiveMixerStartup};
use blue_host::engine::EngineError;
use std::sync::{Arc, PoisonError};

pub(crate) enum MixerStartup {
    Effects(LiveMixerStartup),
    Routing(Arc<LiveMixerRoutingStartup>, LiveMixerStartup),
}

impl MixerStartup {
    pub(crate) fn prepare(
        doc: &ProjectDocument,
        plan: &blue_data::project::EnginePlan,
    ) -> Option<Self> {
        let fixed = doc.prepare_live_mixer_startup(plan).ok()?;
        Some(match doc.prepare_live_mixer_routing(plan) {
            Ok(routing) => Self::Routing(Arc::new(routing), fixed),
            Err(_) => Self::Effects(fixed),
        })
    }

    // UnsupportedCapability is conclusive before Play. Never retry a
    // timeout, performer failure or ambiguous reply on a new engine.
    pub(in crate::engine) fn admit<T>(
        &mut self,
        mut start: impl FnMut(&Self) -> Result<T, EngineError>,
    ) -> Result<T, EngineError> {
        let result = start(self);
        if let Err(EngineError::UnsupportedCapability(_)) = result
            && let Self::Routing(_, fixed) = self
        {
            *self = Self::Effects(fixed.clone());
            return start(self);
        }
        result
    }
}

#[derive(Default)]
pub(super) enum Mailbox {
    #[default]
    Closed,
    Active(Option<Box<ProjectDocument>>),
}

impl Mailbox {
    pub(super) fn retire(&mut self) -> bool {
        matches!(std::mem::take(self), Self::Active(Some(_)))
    }
}

impl Live {
    pub(super) fn commit_mixer(
        &mut self,
        doc: &ProjectDocument,
        kind: LiveEdit,
    ) -> Result<(), String> {
        if doc.document_id() != self.plan.document
            || self.revision.checked_add(1) != Some(doc.revision())
        {
            return Err("Stale live mixer edit.".into());
        }
        let next = match (kind, self.queue.routing()) {
            (LiveEdit::MixerRouting | LiveEdit::MixerEffects, Some(startup)) => {
                startup.live_state(&self.plan, doc)
            }
            (LiveEdit::MixerEffects, None) => self.plan.live_state(doc),
            _ => return Err("This change requires a different mixer layout.".into()),
        };
        let snapshot = Box::new(doc.clone());
        let mut desired = self.queue.lock();
        if desired.epoch != self.epoch || !matches!(desired.mixer, Mailbox::Active(_)) {
            return Err("This pass cannot change the live mixer.".into());
        }
        desired
            .mixer_revision
            .store(doc.revision(), std::sync::atomic::Ordering::Release);
        desired.mixer = Mailbox::Active(Some(snapshot));
        desired.changed |= desired.preview.take().is_some();
        self.revision = doc.revision();
        // Unsupported inserts can introduce new bindings. Undo may return
        // to the startup set. Keep controls fenced until that happens.
        self.bindings_current = next.is_ok();
        if let Ok(next) = next {
            self.state = Arc::new(next);
        }
        Ok(())
    }
}

impl Queue {
    pub(super) fn routing(&self) -> Option<Arc<LiveMixerRoutingStartup>> {
        self.lock().routing.clone()
    }

    pub(in crate::engine) fn activate_mixer(&self, startup: &MixerStartup) {
        let mut state = self.lock();
        if let MixerStartup::Routing(route, _) = startup {
            state.routing = Some(route.clone());
        }
        state.mixer = Mailbox::Active(None);
    }

    pub(in crate::engine) fn flush_mixer(
        &self,
        startup: &MixerStartup,
        session: &mut EngineSession,
        log: &Log,
    ) -> Result<(), String> {
        let desired = self.lock().mixer_revision.clone();
        match startup {
            MixerStartup::Effects(layout) => self.deliver_mixer(
                |doc| doc.live_mixer_candidate(layout),
                log,
                |revision, candidate| session.publish_current_mixer(revision, candidate, desired),
            ),
            MixerStartup::Routing(layout, _) => self.deliver_mixer(
                |doc| doc.live_mixer_routing_update(layout),
                log,
                |_, candidate| session.publish_current_routing_and_effect(candidate, desired),
            ),
        }
    }

    fn deliver_mixer<T, E: std::fmt::Display>(
        &self,
        prepare: impl FnOnce(&ProjectDocument) -> Result<T, E>,
        log: &Log,
        publish: impl FnOnce(u32, T) -> Result<Option<blue_host::engine::MixerApplied>, DeliveryError>,
    ) -> Result<(), String> {
        let snapshot = match &mut self.lock().mixer {
            Mailbox::Active(slot) => slot.take(),
            _ => None,
        };
        let Some(doc) = snapshot else { return Ok(()) };
        let revision = doc.revision();
        let candidate = prepare(&doc);
        if !matches!(self.lock().mixer, Mailbox::Active(None)) {
            return Ok(());
        }
        let outcome = candidate
            .map_err(|e| DeliveryError::InvalidInput(e.to_string()))
            .and_then(|candidate| publish(revision, candidate));
        if !matches!(outcome, Err(DeliveryError::Unresolved(_)))
            && !matches!(self.lock().mixer, Mailbox::Active(None))
        {
            return Ok(());
        }
        match outcome {
            Ok(receipt) => {
                let detail = receipt.map_or_else(
                    || "audio unchanged".to_string(),
                    |applied| {
                        format!(
                            "audible revision {} at frame {}",
                            applied.audible_revision, applied.sample_frame
                        )
                    },
                );
                log.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .notice(format!("Live mixer revision {revision} · {detail}"));
            }
            Err(DeliveryError::Unresolved(error)) => {
                return Err(format!(
                    "Unconfirmed live mixer revision {revision}. {error} Play again."
                ));
            }
            Err(error) => {
                self.lock().notice = Some(format!(
                    "Live mixer revision {revision} was not applied. {error} The previous mix continues. Play again to hear committed edits."
                ))
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blue_data::project::{
        EffectEdit, LiveEdit, LiveMixerCandidate, MixerEdit, MixerTap, ProjectOperation,
    };

    #[test]
    fn only_a_capability_refusal_can_fall_back_to_fixed_effects() {
        let mut doc = ProjectDocument::default();
        let xml = include_str!("../../../../../rust/fixtures/automation-gain.blue").replace(
            "<channel>\n      <name>Master</name>", r#"<channelList list="subChannels"><channel><name>Return</name><outChannel>Master</outChannel><level>-12</level></channel></channelList><channel><name>Master</name>"#);
        assert!(doc.load_xml(&xml, "mix.blue", "test").ok);
        let plan = doc.to_realtime_engine_plan().unwrap();
        let mut startup = MixerStartup::prepare(&doc, &plan).unwrap();
        let mut attempts = 0;
        let error = startup.admit::<()>(|_| {
            attempts += 1;
            Err(EngineError::Timeout("start"))
        });
        assert!(error.is_err());
        assert_eq!(attempts, 1);
        startup
            .admit(|layout| {
                attempts += 1;
                match layout {
                    MixerStartup::Routing(..) => Err(EngineError::UnsupportedCapability("routing")),
                    MixerStartup::Effects(fixed) => {
                        assert!(fixed.matches_plan(&plan));
                        Ok(())
                    }
                }
            })
            .unwrap();
        assert_eq!(attempts, 3);
        assert!(matches!(startup, MixerStartup::Effects(_)));
    }

    #[test]
    fn committed_master_insert_reject_undo_redo_and_pass_fences() {
        let mut doc = ProjectDocument::default();
        assert!(
            doc.load_xml(
                include_str!("../../../../../rust/fixtures/automation-gain.blue"),
                "gain.blue",
                "test"
            )
            .ok
        );
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let startup = doc.prepare_live_mixer_startup(&plan).unwrap();
        let mut live = Live::new(plan.clone(), plan.live_state(&doc).unwrap());
        let queue = live.queue();
        let log = Log::default();
        let channel = doc.mixer_snapshot().channels.last().unwrap().id.clone();
        let patch = doc.mixer_patch(MixerEdit::AddEffect {
            channel,
            tap: MixerTap::Post,
            edits: vec![EffectEdit::Definition {
                name: "Gain".into(),
                inputs: 2,
                outputs: 2,
                modern: false,
                code: "aout1 = ain1 * 0.25\naout2 = ain2 * 0.25".into(),
                comments: String::new(),
            }],
        });
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        let kind = change.inverse.live_edit().unwrap();
        assert_eq!(kind, LiveEdit::MixerEffects);
        assert!(live.commit(&doc, kind).is_err());
        queue.activate_mixer(&MixerStartup::Effects(startup.clone()));
        live.commit(&doc, kind).unwrap();
        assert!(live.commit(&doc, kind).is_err());
        queue
            .deliver_mixer(
                |doc| doc.live_mixer_candidate(&startup),
                &log,
                |revision, candidate| {
                    assert_eq!(revision, doc.revision());
                    assert!(matches!(candidate, LiveMixerCandidate::Effect(_)));
                    Err(DeliveryError::Rejected("test refusal".into()))
                },
            )
            .unwrap();
        assert!(queue.take_notice().unwrap().contains("test refusal"));
        let redo = doc.replay(&change.inverse).unwrap();
        live.commit(&doc, redo.inverse.live_edit().unwrap())
            .unwrap();
        queue
            .deliver_mixer(
                |doc| doc.live_mixer_candidate(&startup),
                &log,
                |_, candidate| {
                    assert_eq!(candidate, LiveMixerCandidate::Empty);
                    Ok(None)
                },
            )
            .unwrap();
        let undo = doc.replay(&redo.inverse).unwrap();
        live.commit(&doc, undo.inverse.live_edit().unwrap())
            .unwrap();
        assert!(queue.finish_pass().is_err());
        let redo = doc.replay(&undo.inverse).unwrap();
        assert!(
            live.commit(&doc, redo.inverse.live_edit().unwrap())
                .is_err()
        );
    }
}
