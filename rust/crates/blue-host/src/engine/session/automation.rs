//! Installed automation updates using the engine's MIT v2 contract.
//! Startup validates the complete ID reply before installing channel bindings.
//! One worker owns the catalog, the REQ connection and its pass.
use super::{EngineError, EngineState, Peer, Request, protocol};
use crate::engine::{AutomationUpdate, Curve, DeliveryError, DeliveryResult};
use std::{
    collections::{HashMap, HashSet},
    time::Instant,
};

// Protocol admission already requires exact decimals and batch automation.
// Older peers can drain a queued preview after installing a constant curve.
// They retain manual routing. Require explicit automation support on shared
// playback while preserving the existing ordinary Score capability contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RouteAutomation {
    Unavailable,
    AddedControls,
    SharedWithSavedSends,
}

impl RouteAutomation {
    pub(super) fn negotiate(has: impl Fn(&str) -> bool, shared: bool) -> Self {
        if !has("live-mixer-route-automation-v1")
            || !has("live-mixer-route-automation-handoff-v1")
            || (shared && !has("automation-v1"))
        {
            Self::Unavailable
        } else if shared && has("live-mixer-startup-send-automation-v1") {
            Self::SharedWithSavedSends
        } else {
            Self::AddedControls
        }
    }
}

struct Definition {
    id: u32,
    points: usize,
}

#[derive(Default)]
pub(super) struct InstalledAutomations {
    definitions: HashMap<String, Definition>,
    points: usize,
}

impl InstalledAutomations {
    pub(super) fn contains(&self, channel: &str) -> bool {
        self.definitions.contains_key(channel)
    }

    pub(super) fn register(&mut self, entries: &[(&str, &Curve)], ids: Vec<u32>) {
        for (&(channel, curve), id) in entries.iter().zip(ids) {
            let points = curve.points.len();
            self.definitions
                .insert(channel.to_owned(), Definition { id, points });
            self.points += points;
        }
    }

    fn validate(&self, entries: &[AutomationUpdate]) -> Result<usize, DeliveryError> {
        let invalid = DeliveryError::InvalidInput;
        if entries.is_empty() || entries.len() > protocol::MAX_AUTOMATIONS {
            return Err(invalid(
                "Expected 1–256 installed automation definitions".into(),
            ));
        }
        let mut changed = HashSet::new();
        let mut replaced = 0;
        let mut added = 0;
        for entry in entries {
            let Some(installed) = self.definitions.get(&entry.channel) else {
                return Err(invalid(format!(
                    "Channel {} has no installed automation on this pass",
                    entry.channel
                )));
            };
            if !changed.insert(installed.id) {
                return Err(invalid(format!(
                    "Duplicate automation for {}",
                    entry.channel
                )));
            }
            if entry.curve.points.len() > protocol::MAX_POINTS - added {
                return Err(point_budget());
            }
            protocol::validate_curve(&entry.channel, &entry.curve).map_err(invalid)?;
            added += entry.curve.points.len();
            replaced += installed.points;
        }
        let points = self.points - replaced + added;
        if points > protocol::MAX_POINTS {
            return Err(point_budget());
        }
        Ok(points)
    }

    fn confirm(&mut self, entries: &[AutomationUpdate], points: usize) {
        for entry in entries {
            self.definitions
                .get_mut(&entry.channel)
                .expect("validated installed automation")
                .points = entry.curve.points.len();
        }
        self.points = points;
    }
}

impl InstalledAutomations {
    fn validate_new(&self, entries: &[AutomationUpdate]) -> Result<usize, DeliveryError> {
        let invalid = DeliveryError::InvalidInput;
        if entries.is_empty() || entries.len() + self.definitions.len() > protocol::MAX_AUTOMATIONS
        {
            return Err(invalid(
                "Expected 1–256 installed automation definitions".into(),
            ));
        }
        let mut channels = HashSet::new();
        let mut points = self.points;
        for entry in entries {
            if self.definitions.contains_key(&entry.channel) || !channels.insert(&entry.channel) {
                return Err(invalid(format!(
                    "Duplicate automation for {}",
                    entry.channel
                )));
            }
            if entry.curve.points.len() > protocol::MAX_POINTS - points {
                return Err(point_budget());
            }
            protocol::validate_curve(&entry.channel, &entry.curve).map_err(invalid)?;
            points += entry.curve.points.len();
        }
        Ok(points)
    }
}

fn point_budget() -> DeliveryError {
    DeliveryError::InvalidInput("More than 65536 installed automation points".into())
}

impl Peer<'_> {
    /// Stop the engine driving one channel. A channel without a definition
    /// needs no request.
    pub(super) fn delete_automation(&mut self, channel: &str, deadline: Instant) -> DeliveryResult {
        self.delete_automation_checked(channel, deadline, |_| Ok(()))
    }

    pub(super) fn delete_automation_checked(
        &mut self,
        channel: &str,
        deadline: Instant,
        check: impl FnOnce(&EngineState) -> DeliveryResult,
    ) -> DeliveryResult {
        if !self.automations.definitions.contains_key(channel) {
            return Ok(());
        }
        check(&self.automation_running(deadline)?)?;
        let payload = [channel.as_bytes(), &[0]].concat();
        match self
            .send(Request::DeleteAutomation, &payload, deadline)
            .and_then(protocol::ack)
        {
            Ok(()) => {
                if let Some(definition) = self.automations.definitions.remove(channel) {
                    self.automations.points -= definition.points;
                }
                Ok(())
            }
            Err(error) => Err(automation_failure(error)),
        }
    }

    pub(super) fn create_automations(
        &mut self,
        entries: &[AutomationUpdate],
        deadline: Instant,
    ) -> DeliveryResult {
        // Compiled channels of a shared launcher are never installable here.
        if self.clips.is_some() {
            return Err(DeliveryError::Unsupported);
        }
        self.install_automations(entries, deadline, |_| Ok(()))
    }

    // Called only after the routing session has checked the current handle
    // and constructed a private name from its slot and incarnation.
    pub(super) fn create_route_automation(
        &mut self,
        entry: AutomationUpdate,
        deadline: Instant,
    ) -> DeliveryResult {
        self.install_automations(&[entry], deadline, |_| Ok(()))
    }

    // Only the routing owner can construct this pair. Never make the
    // compiled-channel installation path available on a shared launcher.
    pub(super) fn create_shared_gain(
        &mut self,
        pair: &super::mixer::routing::GainPair,
        deadline: Instant,
        check: impl FnOnce(&EngineState) -> DeliveryResult,
    ) -> DeliveryResult {
        if self.clips.is_none() || !self.inserted_gain_automation {
            return Err(DeliveryError::Unsupported);
        }
        self.install_automations(pair.entries(), deadline, check)
    }

    fn install_automations(
        &mut self,
        entries: &[AutomationUpdate],
        deadline: Instant,
        check: impl FnOnce(&EngineState) -> DeliveryResult,
    ) -> DeliveryResult {
        if self.scheduled.is_some() || self.stock.is_some() || self.track_media.is_some() {
            return Err(DeliveryError::Unsupported);
        }
        self.automations.validate_new(entries)?;
        let batch: Vec<_> = entries
            .iter()
            .map(|entry| (entry.channel.as_str(), &entry.curve))
            .collect();
        let payload = protocol::automations(&batch);
        if payload.len() > protocol::MAX_REQUEST {
            return Err(DeliveryError::InvalidInput(
                "Automation definitions exceed 4 MiB".into(),
            ));
        }
        check(&self.automation_running(deadline)?)?;
        let mut installed = self
            .automations
            .definitions
            .values()
            .map(|definition| definition.id)
            .collect();
        let ids = match self.send(Request::Automations, &payload, deadline) {
            Ok(reply) => protocol::automation_reply(reply, entries.len(), &mut installed)
                .map_err(DeliveryError::Unresolved)?,
            Err(error) => return Err(automation_failure(error)),
        };
        self.automations.register(&batch, ids);
        Ok(())
    }

    fn automation_running(&mut self, deadline: Instant) -> Result<EngineState, DeliveryError> {
        let state = self.state(deadline).map_err(DeliveryError::Unresolved)?;
        if !state.running {
            return Err(DeliveryError::Rejected(
                "The automation performance has ended".into(),
            ));
        }
        Ok(state)
    }

    pub(super) fn update_automations(
        &mut self,
        entries: &[AutomationUpdate],
        deadline: Instant,
    ) -> DeliveryResult {
        self.update_automations_checked(entries, deadline, |_| Ok(()))
    }

    pub(super) fn update_automations_checked(
        &mut self,
        entries: &[AutomationUpdate],
        deadline: Instant,
        check: impl FnOnce(&EngineState) -> DeliveryResult,
    ) -> DeliveryResult {
        let points = self.automations.validate(entries)?;
        let (command, payload) = if let [entry] = entries {
            (
                Request::UpdateAutomation,
                protocol::automate(&entry.channel, &entry.curve),
            )
        } else {
            // Admission requires both automation-decimal-v1 and
            // batch-automations-v1. Never split one revision across requests.
            let batch: Vec<_> = entries
                .iter()
                .map(|entry| (entry.channel.as_str(), &entry.curve))
                .collect();
            (Request::UpdateAutomations, protocol::automations(&batch))
        };
        if payload.len() > protocol::MAX_REQUEST {
            return Err(DeliveryError::InvalidInput(
                "Automation update exceeds 4 MiB".into(),
            ));
        }
        check(&self.automation_running(deadline)?)?;
        // This protocol has no exact receipt query. A lost reply must retire
        // the pass even if a list lookup could return matching metadata.
        match self
            .send(command, &payload, deadline)
            .and_then(protocol::ack)
        {
            Ok(()) => {
                self.automations.confirm(entries, points);
                Ok(())
            }
            Err(error) => Err(automation_failure(error)),
        }
    }
}

/// A missing definition contradicts the last confirmed catalog. No safe seed
/// exists for another pass on this owner.
fn automation_failure(error: EngineError) -> DeliveryError {
    match error {
        EngineError::Rejected { message, .. } if !message.starts_with("[AUTOMATION_NOT_FOUND]") => {
            DeliveryError::Rejected(message)
        }
        error => DeliveryError::Unresolved(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::CurveKind;

    #[test]
    fn shared_route_automation_requires_each_feature_without_changing_ordinary_admission() {
        let required = [
            "automation-v1",
            "live-mixer-route-automation-v1",
            "live-mixer-route-automation-handoff-v1",
        ];
        use RouteAutomation::*;
        let feature = "live-mixer-startup-send-automation-v1";
        let all = |name: &str| required.contains(&name) || name == feature;
        assert_eq!(RouteAutomation::negotiate(all, true), SharedWithSavedSends);
        assert_eq!(RouteAutomation::negotiate(all, false), AddedControls);
        assert_eq!(
            RouteAutomation::negotiate(|name| required.contains(&name), true),
            AddedControls
        );
        for missing in required {
            let has = |name: &str| all(name) && name != missing;
            assert_eq!(RouteAutomation::negotiate(has, true), Unavailable);
            assert_eq!(
                RouteAutomation::negotiate(has, false),
                if missing == "automation-v1" {
                    AddedControls
                } else {
                    Unavailable
                }
            );
        }
    }

    fn curve(points: usize) -> Curve {
        Curve {
            kind: CurveKind::Linear,
            resolution: "0.250".into(),
            points: vec![(0., 1.); points],
        }
    }

    #[test]
    fn validates_aggregate_replacements_before_updating_the_installed_budget() {
        let mut catalog = InstalledAutomations::default();
        let wide = curve(protocol::MAX_POINTS - 2);
        let small = curve(2);
        catalog.register(&[("wide", &wide), ("small", &small)], vec![11, 12]);
        let update = |name: &str, points| AutomationUpdate {
            channel: name.into(),
            curve: curve(points),
        };
        let over = catalog.validate(&[update("small", 3)]).unwrap_err();
        assert!(matches!(over, DeliveryError::InvalidInput(msg) if msg.contains("65536")));
        let swap = [update("small", protocol::MAX_POINTS - 2), update("wide", 2)];
        let points = catalog.validate(&swap).unwrap();
        assert_eq!(points, protocol::MAX_POINTS);
        assert_eq!(catalog.definitions["wide"].points, protocol::MAX_POINTS - 2);
        catalog.confirm(&swap, points);
        assert_eq!(catalog.definitions["wide"].points, 2);
        assert_eq!(catalog.definitions["wide"].id, 11);
        assert!(catalog.validate(&[update("wide", 3)]).is_err());
    }

    #[test]
    fn rejects_bad_decimal_points_count_and_duplicate_installed_id() {
        let mut catalog = InstalledAutomations::default();
        let initial = curve(2);
        catalog.register(&[("one", &initial), ("two", &initial)], vec![11, 12]);
        let valid = || AutomationUpdate {
            channel: "one".into(),
            curve: curve(2),
        };
        let mut wrong_decimal = valid();
        wrong_decimal.curve.resolution = "+0.250".into();
        let mut backwards = valid();
        backwards.curve.points[0].0 = 1.;
        let mut nonfinite = valid();
        nonfinite.curve.points[0].1 = f64::NAN;
        let mut fixed = valid();
        fixed.curve.points.pop();
        for invalid in [wrong_decimal, backwards, nonfinite, fixed] {
            assert!(catalog.validate(&[invalid]).is_err());
        }
        let too_many: Vec<_> = (0..=protocol::MAX_AUTOMATIONS).map(|_| valid()).collect();
        assert!(catalog.validate(&too_many).is_err());
        assert!(catalog.validate(&[valid(), valid()]).is_err());
        assert_eq!(catalog.validate(&[valid()]).unwrap(), 4);
    }
}
