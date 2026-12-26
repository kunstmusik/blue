//! Optional parameter reads on a dedicated REQ pipe. The ordinary qualified
//! startup and batch channel contracts are documented in native/blue-engine/README.md.
use super::{Context, HashSet, Instant, Peer, Request, Socket, delivery, protocol};
use crate::engine::Control;
use std::time::Duration;

pub(super) const BACKOFF: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(super) struct Reader<'a> {
    exports: HashSet<String>,
    socket: Option<Socket<'a>>,
    retry_at: Option<Instant>,
}

impl Reader<'_> {
    fn ready(&self, now: Instant) -> bool {
        self.retry_at.is_none_or(|until| now >= until)
    }

    fn failed(&mut self, now: Instant) {
        self.socket = None;
        self.retry_at = Some(now + BACKOFF);
    }

    // Qualified START rejects staged values and checks every supplied name
    // against the native writable export table after csoundStart.
    pub(super) fn qualify(&mut self, channels: Vec<Control>) {
        self.exports = channels.into_iter().map(|control| control.name).collect();
    }

    // CsoundEngine::settlePendingChannelBatches retains even drained manual
    // writes. Once a staged fallback is possible, a numeric BatchGet cannot
    // distinguish it, even if automation is later installed on this channel.
    pub(super) fn written(&mut self, name: &str) {
        self.exports.remove(name);
    }
}

impl<'a> Peer<'a> {
    pub(super) fn observe_automated(
        &mut self,
        context: &'a Context<'a>,
        pass: u64,
        names: &[Option<String>],
        deadline: Instant,
    ) -> Option<Vec<Option<f64>>> {
        if !self.observations.performing(pass) || !self.parameters.ready(Instant::now()) {
            return None;
        }
        let eligible: Vec<_> = names
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| {
                let name = slot.as_deref()?;
                self.parameters
                    .exports
                    .contains(name)
                    .then_some((index, name))
            })
            .collect();
        if eligible.is_empty() {
            return None;
        }
        self.check(false, deadline, "observe automated controls")
            .ok()?;
        let existing = self.parameters.socket.take();
        let fresh = existing.is_none();
        let socket = match existing {
            Some(socket) => socket,
            None => match context.socket(false, &self.private.endpoint("c")) {
                Ok(socket) => socket,
                Err(_) => {
                    self.parameters.failed(Instant::now());
                    return None;
                }
            },
        };
        // Reuse the cancellable wire exchange without consuming the standby
        // reserved for uncertain writes. Restore both pieces of REQ state on
        // every outcome. A late reply can only reach the retired pipe.
        let control = std::mem::replace(&mut self.control, socket);
        let clean = std::mem::replace(&mut self.clean, true);
        let sample = self.read_parameters(fresh, pass, &eligible, deadline);
        let socket = std::mem::replace(&mut self.control, control);
        self.clean = clean;
        let Some(values) = sample else {
            // Drop this pipe. Only a later sample can open a new one.
            // Never sleep through backoff on the control worker.
            self.parameters.failed(Instant::now());
            return None;
        };
        self.parameters.socket = Some(socket);
        let mut output = vec![None; names.len()];
        for ((index, _), value) in eligible.into_iter().zip(values) {
            output[index] = Some(value);
        }
        Some(output)
    }

    // First observation includes handshake, batch and state in one 40 ms
    // budget. Poll this pipe more frequently without changing control cadence.
    fn sample_request(
        &mut self,
        kind: Request,
        payload: &[u8],
        deadline: Instant,
    ) -> Option<&[u8]> {
        self.request_while(
            kind,
            payload,
            deadline,
            false,
            &|| true,
            Duration::from_millis(1),
        )
        .ok()?
    }

    fn read_parameters(
        &mut self,
        fresh: bool,
        pass: u64,
        names: &[(usize, &str)],
        deadline: Instant,
    ) -> Option<Vec<f64>> {
        if fresh {
            let expected = format!("launch-name-v1:{}", self.private.name);
            if self.sample_request(Request::LaunchName, protocol::LAUNCH_QUERY, deadline)?
                != expected.as_bytes()
            {
                return None;
            }
        }
        let mut payload = (names.len() as u16).to_le_bytes().to_vec();
        for (_, name) in names {
            delivery::append_name(&mut payload, name);
        }
        let data = self.sample_request(Request::BatchGet, &payload, deadline)?;
        let values = decode(data, names.len())?;
        // BatchGet has no pass ID. Bracket it with a confirmed state and
        // a matching running state, without mutating the authoritative clock.
        let state = protocol::state(self.sample_request(Request::State, &[], deadline)?).ok()?;
        let mut after = self.observations.clone();
        after.observe(&state).ok()?;
        (after.performing(pass) && state.sequence >= self.sequence).then_some(values)
    }
}

fn decode(bytes: &[u8], count: usize) -> Option<Vec<f64>> {
    let body = bytes.strip_prefix(&(count as u16).to_le_bytes())?;
    if body.len() != count * 8 {
        return None;
    }
    body.chunks_exact(8)
        .map(|chunk| {
            let value = f64::from_le_bytes(chunk.try_into().ok()?);
            value.is_finite().then_some(value)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drained_write_excludes_only_that_export_for_the_rest_of_the_pass() {
        let mut reader = Reader::default();
        reader.qualify(
            ["one", "two"]
                .map(|name| Control {
                    name: name.into(),
                    initial: 0.,
                    manual_locked: false,
                    automation: None,
                })
                .into(),
        );
        reader.written("one");
        assert!(!reader.exports.contains("one"));
        assert!(!reader.exports.contains("unqualified"));
        let now = Instant::now();
        reader.failed(now);
        assert!(!reader.ready(now));
        assert!(reader.ready(now + BACKOFF));
        assert!(reader.exports.contains("two"));
        assert!(!reader.exports.contains("one"));
    }

    #[test]
    fn parameter_readback_requires_the_exact_finite_vector() {
        let mut bytes = vec![2, 0];
        bytes.extend(3.25f64.to_le_bytes());
        assert_eq!(decode(&bytes, 2), None);
        bytes.extend((-2.5f64).to_le_bytes());
        assert_eq!(decode(&bytes, 2), Some(vec![3.25, -2.5]));
        assert_eq!(decode(&bytes, 1), None);
        bytes[10..].copy_from_slice(&f64::NAN.to_le_bytes());
        assert_eq!(decode(&bytes, 2), None);
        bytes.push(0);
        assert_eq!(decode(&bytes, 2), None);
    }
}
