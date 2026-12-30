//! One worker owns both the route locks and the ordinary automation budget.
//! Channel names stay private even after a successful install.
use super::{DynamicMixerKind, Peer, Session};
use crate::engine::session::automation::{InstalledAutomations, RouteAutomation};
use crate::engine::{
    AutomationUpdate, Curve, CurveKind, DeliveryError, DeliveryResult, DynamicMixerControl,
};
use blue_data::project::DynamicMixerTarget;
use std::time::Instant;

pub(super) struct Lanes {
    support: RouteAutomation,
    locked: Vec<DynamicMixerControl>,
}

impl Lanes {
    pub(super) fn new(support: RouteAutomation) -> Self {
        Self {
            support,
            locked: Vec::new(),
        }
    }

    // A gate receipt can refresh every handle. Compare complete target
    // identities across receipts, but require a current Arc on every call.
    pub(super) fn owns(&self, control: &DynamicMixerControl) -> bool {
        self.locked
            .iter()
            .any(|held| held.target() == control.target())
    }

    // A gate-only closure can predate an automation installation. Even
    // a completed curve or a pending manual handback still owns its slot.
    pub(super) fn require_manual_send(&self, token: u16) -> DeliveryResult {
        if self.locked.iter().any(|held| {
            let target = held.target();
            target.kind == DynamicMixerKind::Send && target.token == token
        }) {
            return Err(DeliveryError::Rejected(
                "Release Mixer automation before disabling this Send.".into(),
            ));
        }
        Ok(())
    }

    pub(super) fn require_retained(&self, proposed: &[DynamicMixerTarget]) -> DeliveryResult {
        if self
            .locked
            .iter()
            .any(|held| !proposed.contains(held.target()))
        {
            return Err(DeliveryError::Rejected(
                "Release Mixer automation before changing its routing owner.".into(),
            ));
        }
        Ok(())
    }

    // A completed curve still owns its final value. Conversely, if deletion
    // succeeded but restoring the fixed value failed, only the lock remains.
    pub(super) fn installed(
        &self,
        startup: &super::LiveMixerRoutingGraph,
        catalog: &InstalledAutomations,
    ) -> bool {
        self.locked.iter().all(|held| {
            self.channel(startup, held)
                .is_ok_and(|name| catalog.contains(&name))
        })
    }

    pub(super) fn require_matching(
        &self,
        required: &[DynamicMixerTarget],
        startup: &super::LiveMixerRoutingGraph,
        catalog: &InstalledAutomations,
    ) -> DeliveryResult {
        // confirm() keeps the locked targets unique. Exact membership in
        // both directions also rules out a strict proposal omitting a lock.
        self.require_retained(required)?;
        if self.locked.len() != required.len() || !self.installed(startup, catalog) {
            return Err(DeliveryError::Rejected(
                "Confirm Mixer automation before changing its routing.".into(),
            ));
        }
        Ok(())
    }

    fn channel(
        &self,
        startup: &super::LiveMixerRoutingGraph,
        control: &DynamicMixerControl,
    ) -> Result<String, DeliveryError> {
        if self.support == RouteAutomation::Unavailable {
            return Err(DeliveryError::Unsupported);
        }
        let target = control.target();
        match target.kind {
            DynamicMixerKind::Send => {
                if let Some(original) = startup.sends.iter().find(|s| s.token == target.token) {
                    // The active control handle is checked by confirmed_kind.
                    // A reused token must never inherit the startup endpoint.
                    if self.support != RouteAutomation::SharedWithSavedSends
                        || original.incarnation != target.incarnation
                    {
                        return Err(DeliveryError::Unsupported);
                    }
                }
            }
            _ if startup.strips.iter().any(|s| s.slot == target.token) => {
                return Err(DeliveryError::Unsupported);
            }
            _ => {}
        }
        let field = match target.kind {
            DynamicMixerKind::Send => "send",
            DynamicMixerKind::Level => "level",
            DynamicMixerKind::Pan => "pan",
        };
        Ok(format!(
            "blue_route_{field}_{}_{}",
            target.token, target.incarnation
        ))
    }

    fn confirm(
        &mut self,
        control: DynamicMixerControl,
        assigned: bool,
        result: DeliveryResult,
    ) -> DeliveryResult {
        result?;
        if !assigned {
            self.locked.retain(|held| held.target() != control.target());
        } else if !self.owns(&control) {
            self.locked.push(control);
        }
        Ok(())
    }
}

impl Peer<'_> {
    pub(in crate::engine::session) fn automate_route(
        &mut self,
        control: DynamicMixerControl,
        curve: Option<Curve>,
        deadline: Instant,
    ) -> DeliveryResult {
        let mut session = self.routing.take().ok_or(DeliveryError::Unsupported)?;
        let result = session.automate(self, control, curve, deadline);
        self.routing = Some(session);
        result
    }
}

// The ordinary catalog validates point counts, time ordering and finiteness.
// Prevent extrapolation before the first point and rounding beyond the
// admitted lane's limits even when every authored value is in range.
fn validate_route_curve(target: &DynamicMixerTarget, curve: &Curve) -> DeliveryResult {
    if curve.resolution != "-1" || curve.points.first().is_none_or(|&(time, _)| time != 0.) {
        return Err(DeliveryError::InvalidInput(
            "Mixer route automation requires continuous resolution and a point at time zero."
                .into(),
        ));
    }
    if curve
        .points
        .iter()
        .any(|&(_, value)| !target.accepts(value))
    {
        return Err(DeliveryError::InvalidInput(
            "Invalid Mixer automation amount.".into(),
        ));
    }
    Ok(())
}

// A parked shared transport evaluates exactly beat zero, where Blue uses
// the first point. If the last point is also at zero the engine caches that
// first value as complete. Give the final value its own positive hold so
// every positive beat takes the last value, including after a rewind.
fn prepare_route_curve(
    target: &DynamicMixerTarget,
    mut curve: Curve,
    shared: bool,
) -> Result<Curve, DeliveryError> {
    validate_route_curve(target, &curve)?;
    if shared
        && let [(_, first), .., (_, last)] = curve.points.as_slice()
        && first.to_bits() != last.to_bits()
        && curve.points.iter().all(|&(time, _)| time == 0.)
    {
        // Reuse an interior duplicate if possible. Never reduce the point
        // count or evade the catalog's aggregate budget and shape checks.
        let value = *last;
        curve.kind = CurveKind::Step;
        let count = curve.points.len();
        if count == 2 {
            curve.points.push((1., value));
        } else {
            curve.points[count - 2] = (0., value);
            curve.points[count - 1] = (1., value);
        }
    }
    Ok(curve)
}

impl Session {
    fn automate(
        &mut self,
        peer: &mut Peer<'_>,
        control: DynamicMixerControl,
        curve: Option<Curve>,
        deadline: Instant,
    ) -> DeliveryResult {
        let kind = self.confirmed_kind(&control)?;
        let channel = self.automation.channel(&self.startup.graph, &control)?;
        let target = control.target();
        if peer.clips.is_some() && target.kind == DynamicMixerKind::Pan {
            return Err(DeliveryError::Unsupported);
        }
        let assigned = curve.is_some();
        let result = if let Some(curve) = curve {
            // A fresh handle can refer to a saved Send moved manually to
            // another site. A curve may bind only at its original attachment.
            // Release remains possible even when admission has changed.
            if target.kind == DynamicMixerKind::Send
                && self
                    .startup
                    .graph
                    .sends
                    .iter()
                    .any(|s| s.token == target.token)
                && !self
                    .startup
                    .owners
                    .as_ref()
                    .is_some_and(|owners| owners.retains_automation_site(owners, target))
            {
                return Err(DeliveryError::Unsupported);
            }
            let curve = prepare_route_curve(target, curve, peer.clips.is_some())?;
            let installed = peer.automations.contains(&channel);
            let entry = AutomationUpdate { channel, curve };
            if installed {
                peer.update_automations(&[entry], deadline)
            } else {
                peer.create_route_automation(entry, deadline)
            }
        } else {
            if !self.automation.owns(&control) {
                return Err(DeliveryError::Fenced);
            }
            // A definite restore refusal leaves the lock but no definition.
            // Retrying release skips the acknowledged deletion. Reassignment
            // creates a definition again. Ambiguous replies retire the peer.
            peer.delete_automation(&channel, deadline)?;
            self.write_confirmed(
                peer,
                target.token,
                kind,
                target.incarnation,
                target.amount,
                deadline,
            )
        };
        self.automation.confirm(control, assigned, result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blue_data::project::{LiveMixerRouteSend, LiveMixerRoutingGraph};
    use std::sync::Arc;

    fn lane(kind: DynamicMixerKind) -> DynamicMixerControl {
        DynamicMixerControl(Arc::new(DynamicMixerTarget {
            owner: "test".into(),
            parameter_id: "p".into(),
            token: if kind == DynamicMixerKind::Send {
                1024
            } else {
                3
            },
            incarnation: 42,
            amount: 0.25,
            kind,
        }))
    }

    #[test]
    fn route_curves_cannot_extrapolate_or_quantize_past_the_lane_limits() {
        for kind in [
            DynamicMixerKind::Send,
            DynamicMixerKind::Level,
            DynamicMixerKind::Pan,
        ] {
            let control = lane(kind);
            let mut curve = Curve {
                kind: crate::engine::CurveKind::Linear,
                resolution: "-1".into(),
                points: vec![(0., 0.), (2., 1.)],
            };
            validate_route_curve(control.target(), &curve).unwrap();
            curve.points[0].0 = 1.;
            assert!(validate_route_curve(control.target(), &curve).is_err());
            curve.points[0].0 = 0.;
            curve.resolution = "0.6".into();
            assert!(validate_route_curve(control.target(), &curve).is_err());
        }
    }

    #[test]
    fn shared_zero_beat_duplicates_hold_the_last_value_only_after_transport_advances() {
        let send = lane(DynamicMixerKind::Send);
        let prepare = |kind, points, shared| {
            prepare_route_curve(
                send.target(),
                Curve {
                    kind,
                    resolution: "-1".into(),
                    points,
                },
                shared,
            )
        };
        for kind in [CurveKind::Step, CurveKind::Linear, CurveKind::Exponential] {
            let points = vec![(0., 0.125), (-0., 0.75)];
            let ordinary = prepare(kind, points.clone(), false).unwrap();
            assert_eq!(ordinary.points, points);
            assert_eq!(ordinary.kind, kind);
            let shared = prepare(kind, points, true).unwrap();
            assert_eq!(shared.kind, CurveKind::Step);
            assert_eq!(shared.points, [(0., 0.125), (0., 0.75), (1., 0.75)]);
            let later = vec![(0., 0.125), (0., 0.75), (0.5, 0.25)];
            let unchanged = prepare(kind, later.clone(), true).unwrap();
            assert_eq!(unchanged.points, later);
            assert_eq!(unchanged.kind, kind);
        }
        let max = crate::engine::protocol::MAX_POINTS;
        let mut full = vec![(0., 0.5); max];
        full[max - 1].1 = 0.75;
        let hold = prepare(CurveKind::Linear, full, true).unwrap();
        assert_eq!(hold.points.len(), max);
        assert_eq!(&hold.points[max - 2..], &[(0., 0.75), (1., 0.75)]);
        let invalid = vec![(0., 0.1), (0., 1.1), (0., 0.2)];
        assert!(prepare(CurveKind::Linear, invalid, true).is_err());
        for malformed in [vec![(0., 0.1)], vec![(0., 0.1), (1., 0.5), (0., 0.2)]] {
            let wire = prepare(CurveKind::Linear, malformed, true).unwrap();
            assert!(crate::engine::protocol::validate_curve("test", &wire).is_err());
        }
    }

    #[test]
    fn saved_sends_require_the_negotiated_feature_and_original_incarnation() {
        let mut graph = LiveMixerRoutingGraph {
            ingress_epoch: 1,
            strips: vec![],
            sends: vec![],
            chains: vec![],
        };
        let send = lane(DynamicMixerKind::Send);
        assert!(matches!(
            Lanes::new(RouteAutomation::Unavailable).channel(&graph, &send),
            Err(DeliveryError::Unsupported)
        ));
        let lanes = Lanes::new(RouteAutomation::AddedControls);
        assert_eq!(
            lanes.channel(&graph, &send).unwrap(),
            "blue_route_send_1024_42"
        );
        assert_eq!(
            lanes.channel(&graph, &lane(DynamicMixerKind::Pan)).unwrap(),
            "blue_route_pan_3_42"
        );
        assert_eq!(
            lanes
                .channel(&graph, &lane(DynamicMixerKind::Level))
                .unwrap(),
            "blue_route_level_3_42"
        );
        graph.sends.push(LiveMixerRouteSend {
            token: 1024,
            destination: 1,
            incarnation: 1,
            enabled: true,
            amount: 0.5,
            gate: 1.,
        });
        let shared = Lanes::new(RouteAutomation::SharedWithSavedSends);
        assert!(matches!(
            shared.channel(&graph, &send),
            Err(DeliveryError::Unsupported)
        ));
        graph.sends[0].incarnation = send.target().incarnation;
        assert!(matches!(
            lanes.channel(&graph, &send),
            Err(DeliveryError::Unsupported)
        ));
        assert_eq!(
            shared.channel(&graph, &send).unwrap(),
            "blue_route_send_1024_42"
        );
    }

    #[test]
    fn a_route_requires_the_exact_locks_and_their_installed_definitions() {
        let startup = LiveMixerRoutingGraph {
            ingress_epoch: 1,
            strips: vec![],
            sends: vec![],
            chains: vec![],
        };
        let mut catalog = InstalledAutomations::default();
        let mut lanes = Lanes::new(RouteAutomation::AddedControls);
        let send = lane(DynamicMixerKind::Send);
        let pan = lane(DynamicMixerKind::Pan);
        let required = [send.target().clone(), pan.target().clone()];
        let curve = Curve {
            kind: crate::engine::CurveKind::Linear,
            resolution: "-1".into(),
            points: vec![(0., 0.), (1., 1.)],
        };
        catalog.register(&[("blue_route_send_1024_42", &curve)], vec![1]);
        assert!(
            lanes
                .require_matching(&required[..1], &startup, &catalog)
                .is_err()
        );
        lanes.confirm(send, true, Ok(())).unwrap();
        lanes
            .require_matching(&required[..1], &startup, &catalog)
            .unwrap();
        assert!(
            lanes
                .require_matching(&required, &startup, &catalog)
                .is_err()
        );
        lanes.confirm(pan.clone(), true, Ok(())).unwrap();
        // The pan definition was deleted but the fixed value was refused.
        assert!(
            lanes
                .confirm(pan, false, Err(DeliveryError::Fenced))
                .is_err()
        );
        catalog.register(&[("blue_route_pan_3_41", &curve)], vec![2]);
        assert!(!lanes.installed(&startup, &catalog));
        assert!(
            lanes
                .require_matching(&required, &startup, &catalog)
                .is_err()
        );
        catalog.register(&[("blue_route_pan_3_42", &curve)], vec![3]);
        lanes
            .require_matching(&required, &startup, &catalog)
            .unwrap();
        assert!(
            lanes
                .require_matching(&required[..1], &startup, &catalog)
                .is_err()
        );
        assert!(lanes.require_matching(&[], &startup, &catalog).is_err());
        lanes.support = RouteAutomation::Unavailable;
        assert!(
            lanes
                .require_matching(&required, &startup, &catalog)
                .is_err()
        );
    }

    #[test]
    fn refusal_and_incomplete_restore_never_unlock_or_retarget_a_lane() {
        let mut lanes = Lanes::new(RouteAutomation::AddedControls);
        let original = lane(DynamicMixerKind::Send);
        let refreshed = lane(DynamicMixerKind::Send);
        let declined = || Err(DeliveryError::Rejected("declined".into()));
        assert!(lanes.confirm(original.clone(), true, declined()).is_err());
        assert!(!lanes.owns(&original));
        lanes.confirm(original.clone(), true, Ok(())).unwrap();
        assert!(lanes.confirm(original.clone(), true, declined()).is_err());
        assert!(lanes.confirm(original, false, declined()).is_err());
        assert!(lanes.owns(&refreshed));
        assert!(!lanes.owns(&lane(DynamicMixerKind::Pan)));
        lanes
            .require_retained(std::slice::from_ref(refreshed.target()))
            .unwrap();
        let mut replaced = refreshed.target().clone();
        replaced.incarnation += 1;
        assert!(lanes.require_retained(&[replaced]).is_err());
        let mut renamed = refreshed.target().clone();
        renamed.parameter_id.push('2');
        assert!(lanes.require_retained(&[renamed]).is_err());
        assert!(lanes.require_retained(&[]).is_err());
        lanes.confirm(refreshed, false, Ok(())).unwrap();
        lanes.require_retained(&[]).unwrap();
    }
}
