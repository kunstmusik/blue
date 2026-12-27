//! Simulate only the native acceptance of an ordered launcher write.
use super::*;
use crate::engine::live::{Delivery, Write};

impl Live {
    pub(in crate::engine) fn drain_saved(
        &self,
        delivery: &mut Delivery,
        reject_level: bool,
        reject_route: bool,
    ) -> Vec<String> {
        let mut events = Vec::new();
        let queue = self.queue();
        delivery
            .drain(&self.plan, &queue, |write| match write {
                Write::Controls(values) => {
                    for (_, db) in values {
                        events.push(format!("level {db}"));
                    }
                    if reject_level {
                        return Err(DeliveryError::Rejected("declined attenuation".into()));
                    }
                    Ok(())
                }
                Write::Routing(update) => {
                    let mut accepted = false;
                    let mut gate = false;
                    queue.deliver_routing_with(update, &Log::default(), |mut candidate, _| {
                        let owners = queue.lock().gate_owners.clone().unwrap();
                        candidate
                            .resolve_dynamic(&owners, 256, 1024)
                            .map_err(|e| DeliveryError::Rejected(e.to_string()))?;
                        gate = candidate.gates_only();
                        let graph = candidate.graph();
                        match (graph.strips.as_slice(), graph.sends.as_slice()) {
                            ([source, master], [send]) => {
                                assert_eq!((source.role, master.role), (0, 2));
                                assert_eq!(send.destination, master.slot);
                                assert!(send.enabled);
                                events.push(format!(
                                    "gate {} send {} to Master",
                                    source.gate, send.amount
                                ));
                            }
                            ([source, room, master], [send]) => {
                                assert_eq!((source.role, room.role, master.role), (0, 1, 2));
                                assert_eq!(send.destination, room.slot);
                                assert_eq!(room.output, master.slot);
                                if room.gate == 0. {
                                    events.push("Subchannel muted".to_owned());
                                }
                                events.push(format!("gate {} send {}", source.gate, send.amount));
                            }
                            ([source, ..], [pre, post]) => {
                                assert_eq!(source.role, 0);
                                assert_eq!(graph.chains[0], [pre.token]);
                                assert_eq!(graph.chains[1], [post.token]);
                                assert_ne!(pre.token, post.token);
                                events.push(format!("gate {}", source.gate));
                                for send in [pre, post] {
                                    assert!(send.enabled);
                                    let target = graph
                                        .strips
                                        .iter()
                                        .find(|s| s.slot == send.destination)
                                        .unwrap();
                                    assert_eq!(target.role, 1);
                                    if target.gate == 0. {
                                        events.push(format!("slot {} muted", target.slot));
                                    }
                                    events.push(format!(
                                        "send {} amount {} to slot {}",
                                        send.token, send.amount, target.slot
                                    ));
                                }
                            }
                            _ => panic!("unexpected saved graph {graph:?}"),
                        }
                        if reject_route {
                            return Err(DeliveryError::Rejected("declined Send".into()));
                        }
                        accepted = true;
                        let revision = candidate.revision();
                        Ok(Some(MixerApplied {
                            retained_rack: false,
                            revision,
                            audible_revision: revision.into(),
                            sample_frame: 64 * u64::from(revision),
                            order: 0,
                        }))
                    })?;
                    let mut state = queue.lock();
                    if accepted {
                        let targets = state.gate_owners.as_ref().unwrap().controls().to_vec();
                        state.dynamic_lanes.refresh(gate, true, targets);
                    } else {
                        state.dynamic_lanes.receipt(gate, true, None);
                    }
                    state.dynamic_pending = state
                        .pending
                        .iter()
                        .any(|p| matches!(p, Pending::Routing(_)));
                    state.dynamic_lanes.topology_pending = state.dynamic_pending;
                    Ok(())
                }
                _ => panic!("unexpected saved Mixer write"),
            })
            .unwrap();
        events
    }
}
