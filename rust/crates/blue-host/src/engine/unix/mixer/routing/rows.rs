//! Materialize only from the passed owner image. The graph remains Send-only,
//! and neither processor identity nor token lifetime follows a strip index.
use super::super::Owner;
use super::{DeliveryError, LiveMixerRoutingGraph, cold::Placement, wire};
use std::collections::{HashMap, HashSet};

pub(super) enum Layout<'a> {
    /// A dedicated site, possibly empty during retirement.
    Rack(usize),
    /// Only the original movable warm token may share a Send row this way.
    Warm(usize, usize),
    /// Includes uninstalled, initially disabled inserts.
    Ordered(&'a [Placement]),
}

impl<'a> Layout<'a> {
    /// An empty dedicated rack still has a site. Deleting the strip
    /// removes the site as well, so only the Send rows may survive.
    pub(super) fn dedicated(placement: Option<(usize, usize)>) -> Result<Self, DeliveryError> {
        match placement {
            Some((site, 0)) => Ok(Self::Rack(site)),
            None => Ok(Self::Ordered(&[])),
            _ => Err(DeliveryError::Unsupported),
        }
    }

    pub(super) fn materialize(
        self,
        graph: &LiveMixerRoutingGraph,
        owners: &'a [Owner],
    ) -> Result<Vec<Vec<u16>>, DeliveryError> {
        use DeliveryError::Unsupported;
        // The graph has already passed routing validation. Do not allow
        // a previously materialized processor to enter this walk as a Send.
        if graph
            .chains
            .iter()
            .flatten()
            .any(|&token| !(wire::SEND_OFFSET..2 * wire::SEND_OFFSET).contains(&token))
        {
            return Err(Unsupported);
        }
        let mut tokens = HashMap::with_capacity(owners.len());
        let mut slots = HashSet::with_capacity(owners.len());
        for owner in owners {
            if owner.slot >= wire::MAX_SLOTS
                || !slots.insert(owner.slot)
                || tokens
                    .insert(owner.processor.key.as_str(), owner.token())
                    .is_some()
            {
                return Err(Unsupported);
            }
        }
        let mut rows = vec![Vec::new(); graph.chains.len()];
        let mut seen = HashSet::new();
        let mut offsets = vec![0; rows.len()];
        // Stream each Send prefix once. Inserts tied at an offset keep
        // authored order. A disabled Send still counts towards the prefix.
        let mut insert = |key: &'a str, site: usize, before: usize| {
            let sends = graph.chains.get(site).ok_or(Unsupported)?;
            if key.is_empty()
                || !seen.insert(key)
                || !graph.strips.iter().any(|s| usize::from(s.slot) == site / 2)
            {
                return Err(Unsupported);
            }
            let prefix = sends.get(offsets[site]..before).ok_or(Unsupported)?;
            rows[site].extend_from_slice(prefix);
            offsets[site] = before;
            // A disabled insert may have no installation yet. An existing
            // bypass keeps the exact token, including its bypass bit.
            if let Some(token) = tokens.remove(key) {
                rows[site].push(token);
            }
            Ok(())
        };
        match self {
            Self::Ordered(positions) => {
                for (key, site, before) in positions {
                    insert(key.as_str(), *site, *before)?;
                }
            }
            Self::Rack(site) => {
                if !graph.chains.get(site).is_some_and(Vec::is_empty)
                    || !graph.strips.iter().any(|s| usize::from(s.slot) == site / 2)
                {
                    return Err(Unsupported);
                }
                for owner in owners {
                    insert(owner.processor.key.as_str(), site, 0)?;
                }
            }
            Self::Warm(site, offset) => {
                let [owner] = owners else {
                    return Err(Unsupported);
                };
                if owner.slot != 0 {
                    return Err(Unsupported);
                }
                insert(owner.processor.key.as_str(), site, offset)?;
            }
        }
        if !tokens.is_empty() {
            return Err(Unsupported);
        }
        for (site, sends) in graph.chains.iter().enumerate() {
            rows[site].extend_from_slice(&sends[offsets[site]..]);
        }
        Ok(rows)
    }
}
