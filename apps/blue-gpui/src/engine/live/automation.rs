//! Deliver an authored transaction whole. The inbox holds adjacent project
//! edits, while this worker alone knows which definitions actually sound.
use super::{Delivery, Queue, Write};
use blue_data::project::{EngineAutomationValue, EnginePlan};
use blue_host::engine::{AutomationUpdate, DeliveryError};

pub(super) type Group = std::collections::BTreeSet<String>;

// Keep disjoint groups separate so a rejected gesture cannot block an
// independent lane. Overlaps form one group until a complete replacement.
fn fence(groups: &mut Vec<Group>, mut affected: Group) {
    groups.retain(|group| {
        if group.is_disjoint(&affected) {
            return true;
        }
        affected.extend(group.iter().cloned());
        false
    });
    if affected.len() > 1 {
        groups.push(affected);
    }
}

fn incomplete(groups: &[Group], owners: &Group, projected: &Group) -> bool {
    // An owner edited outside the pass window can have no new projected
    // definition. It cannot count as part of a complete replacement.
    groups
        .iter()
        .any(|g| !g.is_disjoint(owners) && !g.is_subset(projected))
}

impl Delivery {
    pub(super) fn automation(
        &mut self,
        plan: &EnginePlan,
        queue: &Queue,
        revision: u32,
        owners: Group,
        proposal: Result<Vec<EngineAutomationValue>, String>,
        send: &mut impl FnMut(Write) -> Result<(), DeliveryError>,
    ) -> Result<(), String> {
        let projected = proposal
            .iter()
            .flatten()
            .map(|p| p.parameter_id.clone())
            .collect();
        let overlaps = incomplete(&self.deferred, &owners, &projected);
        let mut defer = |reason: String| {
            fence(&mut self.deferred, owners.clone());
            queue.lock().notice = Some(format!(
                "Automation edit at revision {revision} was deferred. Stop and Play again to hear the edited project. {reason}"
            ));
        };
        if overlaps {
            defer("A previous multi-line change must be applied together.".into());
            return Ok(());
        }
        let mut changes = match proposal {
            Ok(values) => values,
            Err(reason) => {
                defer(reason);
                return Ok(());
            }
        };
        // Undo of a rejected change can already be audible. Comparing against
        // the preceding authored state here would issue a redundant command.
        changes.retain(|next| {
            let previous = self
                .confirmed
                .get(&next.channel)
                .map(|v| (&v.automation, v.value))
                .or_else(|| {
                    plan.controls
                        .iter()
                        .find(|p| p.channel == next.channel)
                        .and_then(|p| p.automation.as_ref().map(|a| (a, p.value)))
                });
            previous != Some((&next.automation, next.value))
        });
        let result = if changes.is_empty() {
            Ok(())
        } else {
            let entries = changes.iter().map(AutomationUpdate::from).collect();
            send(Write::Automation(entries))
        };
        match result {
            Ok(()) => {
                self.deferred.retain(|g| !g.is_subset(&owners));
                for value in changes {
                    self.confirmed.insert(value.channel.clone(), value);
                }
            }
            Err(error @ DeliveryError::Unresolved(_)) => return Err(error.to_string()),
            Err(error) => defer(error.to_string()),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::Live;
    use super::*;
    use blue_data::project::{AutomationEdit, LiveEdit, ProjectDocument, ProjectOperation};
    use blue_host::engine::EngineError;
    use std::sync::Arc;

    #[test]
    fn overlapping_batches_remain_indivisible_until_replaced() {
        let (_, live) = project();
        let mut worker = Delivery::default();
        let group = |names: &str| names.split_whitespace().map(String::from).collect();
        let mut run = |id, names, proposal| {
            let queue = live.queue();
            worker
                .automation(&live.plan, &queue, id, group(names), proposal, &mut |_| {
                    panic!("no audible delta")
                })
                .unwrap();
            queue.take_notice().is_some()
        };
        assert!(run(1, "a b", Err("mixed".into())));
        assert!(run(2, "b c", Ok(vec![])));
        assert!(run(3, "a", Ok(vec![])));
        assert!(!run(4, "d", Ok(vec![])));
        assert!(run(5, "a b c", Ok(vec![])));
        assert!(run(6, "a", Ok(vec![])));
        let all = group("a b c");
        assert!(incomplete(&worker.deferred, &all, &group("a c")));
        assert!(!incomplete(&worker.deferred, &all, &all));
    }

    #[test]
    fn a_color_edit_cannot_block_the_loop_boundary() {
        let (mut doc, mut live) = project();
        let layer = doc.automation_snapshot().layers[0].id.clone();
        let gain = live
            .plan
            .controls
            .iter()
            .find(|p| p.parameter_id == "study-gain")
            .unwrap();
        let edit = doc.automation_patch(
            layer,
            AutomationEdit::Color {
                owner: gain.owner.clone(),
                id: gain.parameter_id.clone(),
                color: 0x3399ff,
            },
        );
        doc.submit(ProjectOperation::Automation(edit))
            .unwrap()
            .unwrap();
        live.commit(&doc, LiveEdit::Automation).unwrap();
        assert_eq!(live.revision, doc.revision());
        live.queue().finish_pass().unwrap();
    }

    fn project() -> (ProjectDocument, Live) {
        let xml = include_str!("../../../../../rust/fixtures/automation-gain.blue")
            .replace(r#"automationEnabled="false""#, r#"automationEnabled="true""#)
            .replace(r#"<soundLayer name="Layer 1">"#,r#"<soundLayer name="Layer 1" automationSelectedIndex="0"><parameterId>study-gain</parameterId>"#);
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(&xml, "gain.blue", "test").ok);
        let plan = Arc::new(doc.to_realtime_engine_plan().unwrap());
        let state = plan.live_state(&doc).unwrap();
        (doc, Live::new(plan, state))
    }

    #[test]
    fn failed_edit_never_seeds_a_loop_or_makes_undo_rewrite_an_unchanged_curve() {
        let (mut doc, mut live) = project();
        let plan = live.plan.clone();
        let gain = plan
            .controls
            .iter()
            .find(|p| p.parameter_id == "study-gain")
            .unwrap();
        let queue = live.queue();
        let mut worker = Delivery::default();
        let patch = doc.automation_patch(
            doc.automation_snapshot().layers[0].id.clone(),
            AutomationEdit::MovePoint {
                owner: gain.owner.clone(),
                id: gain.parameter_id.clone(),
                index: 0,
                time: 0.,
                value: -11.,
            },
        );
        let change = doc
            .submit(ProjectOperation::Automation(patch))
            .unwrap()
            .unwrap();
        live.commit(&doc, LiveEdit::Automation).unwrap();
        let undone = doc.replay(&change.inverse).unwrap();
        live.commit(&doc, LiveEdit::Automation).unwrap();
        let mut count = 0;
        worker
            .drain(&plan, &queue, |write| {
                let Write::Automation(entries) = write else {
                    panic!()
                };
                assert_eq!(entries.len(), 1);
                assert_eq!(entries[0].channel, gain.channel);
                count += 1;
                Err(DeliveryError::Rejected("refused".into()))
            })
            .unwrap();
        assert_eq!(count, 1);
        assert!(queue.take_notice().unwrap().contains("refused"));
        assert_eq!(worker.repeat(&plan).unwrap().controls, plan.controls);
        let redone = doc.replay(&undone.inverse).unwrap();
        live.commit(&doc, LiveEdit::Automation).unwrap();
        worker.drain(&plan, &queue, |_| Ok(())).unwrap();
        let confirmed = worker.repeat(&plan).unwrap();
        assert_eq!(
            confirmed.controls,
            doc.to_realtime_engine_plan().unwrap().controls
        );
        doc.replay(&redone.inverse).unwrap();
        live.commit(&doc, LiveEdit::Automation).unwrap();
        let error = worker
            .drain(&plan, &queue, |_| {
                Err(DeliveryError::Unresolved(EngineError::Timeout("test")))
            })
            .unwrap_err();
        assert!(error.contains("Replay required"));
        assert_eq!(worker.repeat(&plan).unwrap().controls, confirmed.controls);
    }
}
