//! A declined processor image cannot authorize a different signal path.
//! Prove one manual Send closure against the receipt, then change only
//! that switch and gate on the confirmed graph.
use super::*;

fn refused() -> CompileError {
    error("Only the confirmed manual Send can close while Mixer inserts are pending.")
}

impl ProjectDocument {
    /// Score only. Does not prepare, replace or acknowledge any processor.
    pub fn live_mixer_send_closure(
        &self,
        startup: &LiveMixerRoutingStartup,
        owners: &LiveMixerRoutingOwners,
    ) -> Result<LiveMixerRoutingCandidate, CompileError> {
        if startup.shared
            || !owners.supports_cold_placements()
            || startup.assignment_layout_changed(self)
            || self.revision <= owners.revision
        {
            return Err(refused());
        }
        let mut candidate = self.live_mixer_routing_gates(startup)?;
        if !candidate.matches_binding(&owners.binding) {
            return Err(refused());
        }
        let mixer = &self.compilable()?.mixer;
        if mixer.panning || switches(mixer) != owners.confirmed.switches {
            return Err(refused());
        }
        // Qualify only routing here. Never submit these effects to the
        // engine or use their definitions in place of the installed ones.
        let omitted = mixer
            .channels()
            .flat_map(|(_, ch)| ch.chains.iter().flatten())
            .filter(|entry| matches!(entry, Entry::Effect(_)))
            .collect::<Vec<_>>();
        let mut authored = project_graph(mixer, true, true, &omitted, &[], None)?;
        let keys = Keys::new(self, mixer);
        let graph = &owners.confirmed.graph;
        if keys.strips.len() != graph.strips.len()
            || keys.sends.len() != graph.sends.len()
            || keys.strips.iter().zip(&graph.strips).any(|(key, s)| {
                owners
                    .strips
                    .get(key)
                    .is_none_or(|o| o.slot != s.slot || o.incarnation != s.incarnation)
            })
            || keys.sends.iter().zip(&graph.sends).any(|(key, s)| {
                owners
                    .sends
                    .get(key)
                    .is_none_or(|o| o.slot != s.token || o.incarnation != s.incarnation)
            })
        {
            return Err(refused());
        }
        // The initiating switch owns this request. Another declined Send
        // can remain off in the document while still audible.
        let key = self.last_send_off.ok_or_else(refused)?;
        let index = keys
            .sends
            .iter()
            .position(|k| *k == key)
            .ok_or_else(refused)?;
        if !graph.sends[index].enabled || authored.sends.get(index).is_none_or(|s| s.enabled) {
            return Err(refused());
        }
        let binding = bindings(self, mixer, &startup.strips, &authored)?
            .into_iter()
            .find(|b| b.kind == DynamicMixerKind::Send && b.site.key == key && !b.automated)
            .ok_or_else(refused)?;
        // Compare in authored order. Physical lifetimes were checked above.
        // Compiled faders have independent writers, never publish them here.
        let mut expected = graph.dense().ok_or_else(refused)?;
        for (old, new) in graph.strips.iter().zip(&mut authored.strips) {
            new.incarnation = old.incarnation;
            if usize::from(old.slot) < startup.graph.strips.len() {
                new.level_db = old.level_db;
            }
        }
        for (old, new) in expected.sends.iter().zip(&mut authored.sends) {
            new.incarnation = old.incarnation;
        }
        expected.sends[index].enabled = false;
        expected.sends[index].gate = 0.;
        if expected != authored {
            return Err(refused());
        }
        let projection = candidate.dynamic.as_mut().ok_or_else(refused)?;
        projection.gates = GatePolicy::CloseSend {
            base: owners.revision,
            index,
            key,
        };
        projection.bindings = vec![binding];
        candidate.graph = graph.clone();
        candidate.graph.sends[index].enabled = false;
        candidate.graph.sends[index].gate = 0.;
        candidate.mutes = owners.confirmed.switches.iter().map(|s| s.0).collect();
        candidate.resolve_send_closure(owners, owners.revision, index, key)?;
        Ok(candidate)
    }
}

impl LiveMixerRoutingCandidate {
    /// A gate-only request with a specific confirmed Send owner.
    pub fn send_closure(&self) -> bool {
        self.dynamic
            .as_ref()
            .is_some_and(|p| matches!(p.gates, GatePolicy::CloseSend { .. }))
    }

    pub(super) fn resolve_send_closure(
        &self,
        owners: &LiveMixerRoutingOwners,
        base: u32,
        index: usize,
        key: NodeId,
    ) -> Result<LiveMixerRoutingOwners, CompileError> {
        let projection = self.dynamic.as_ref().ok_or_else(refused)?;
        let [binding] = projection.bindings.as_slice() else {
            return Err(refused());
        };
        let mut previous = binding.site.clone();
        let (_, _, _, enabled) = previous.send.as_mut().ok_or_else(refused)?;
        if *enabled {
            return Err(refused());
        }
        *enabled = true;
        let send = owners
            .confirmed
            .graph
            .sends
            .get(index)
            .ok_or_else(refused)?;
        if binding.site.key != key
            || owners
                .sends
                .get(&key)
                .is_none_or(|o| o.slot != send.token || o.incarnation != send.incarnation)
            || !send.enabled
            || owners.revision != base
            || !owners.supports_cold_placements()
            || owners.sites.get(&binding.parameter_id) != Some(&previous)
            || owners
                .required
                .iter()
                .any(|t| t.parameter_id == binding.parameter_id)
            || !owners.controls.iter().any(|t| {
                t.owner == binding.owner
                    && t.parameter_id == binding.parameter_id
                    && t.kind == DynamicMixerKind::Send
                    && t.token == send.token
                    && t.incarnation == send.incarnation
                    && t.amount == binding.amount
            })
        {
            return Err(refused());
        }
        let mut next = owners.clone();
        let confirmed = Arc::make_mut(&mut next.confirmed);
        confirmed.graph.sends[index].enabled = false;
        confirmed.graph.sends[index].gate = 0.;
        if self.graph != confirmed.graph {
            return Err(refused());
        }
        Arc::make_mut(&mut next.sites).insert(binding.parameter_id.clone(), binding.site.clone());
        next.revision = self.revision;
        Ok(next)
    }
}

#[cfg(test)]
mod tests;
