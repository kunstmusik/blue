//! Live channel writes on the ordinary server. Reuses the MIT Blue Engine
//! ordered write and batch channel wire contracts documented in its README.
use super::{Context, EngineError, Peer, Request, TICK, protocol};
use crate::engine::{Delivery, DeliveryError, DeliveryResult, MAX_WRITE_CHANNELS};
use std::{thread, time::Instant};

const IDENTITY_BYTES: usize = 24;
// Every token must be exact even if Csound uses single-precision MYFLT.
const MAX_COMMIT_TOKEN: u32 = (1 << 24) - 1;

#[derive(Default)]
pub(super) struct Writes {
    ordered: bool,
    batch: bool,
    next_id: u64,
    commit_token: u32,
}

impl<'a> Peer<'a> {
    pub(super) fn negotiate_writes(
        &mut self,
        capabilities: &serde_json::Value,
        context: &'a Context<'a>,
        launch: &[u8],
        recovery_required: bool,
        deadline: Instant,
    ) -> Result<(), EngineError> {
        let has = |name| {
            capabilities["features"]
                .as_array()
                .is_some_and(|features| features.iter().any(|feature| feature == name))
        };
        self.writes.ordered = has("batch-gate-writes-v1");
        self.writes.batch = has("batch-channels-v1");
        if recovery_required || self.writes.ordered || (self.writes.batch && self.gates.is_some()) {
            // Qualify a backup pipe before START. If the live REQ times out,
            // REQ cannot receive another reply on that socket. A timed-out
            // socket is retired permanently and no mutation is retransmitted.
            let standby = context.socket(false, &self.private.endpoint("c"))?;
            let control = std::mem::replace(&mut self.control, standby);
            let qualified = self
                .send(Request::LaunchName, protocol::LAUNCH_QUERY, deadline)
                .map(|name| name == launch);
            let standby = std::mem::replace(&mut self.control, control);
            if !qualified? {
                self.child.hard_abort = true;
                return Err(EngineError::WrongPeer);
            }
            self.standby = Some(standby);
        }
        Ok(())
    }

    pub(super) fn deliver(&mut self, action: Delivery, deadline: Instant) -> DeliveryResult {
        match action {
            Delivery::Controls(entries) if self.writes.ordered => {
                self.ordered(&batch_set(&entries), deadline)?;
                for (name, _) in entries {
                    self.parameters.written(&name);
                }
                Ok(())
            }
            Delivery::Controls(_) => Err(DeliveryError::Unsupported),
            Delivery::Gates(signature, vector) => self.gates(&signature, &vector, deadline),
            Delivery::Automations(entries) => self.update_automations(&entries, deadline),
            Delivery::Install(entries) => self.create_automations(&entries, deadline),
            Delivery::RouteAutomation(control, curve) => {
                self.automate_route(control, curve, deadline)
            }
            Delivery::InsertedGainPreview(current, value) => {
                self.preview_inserted_gain(current, value, deadline)
            }
            Delivery::InsertedGainUpdate(current, candidate, next) => {
                self.update_inserted_gain(current, *candidate, next, deadline)
            }
            Delivery::Remove(channel) => self.delete_automation(&channel, deadline),
        }
    }

    fn gates(&mut self, signature: &str, vector: &[u8], deadline: Instant) -> DeliveryResult {
        let Some(gates) = &self.gates else {
            return Err(DeliveryError::Unsupported);
        };
        if !self.writes.batch {
            return Err(DeliveryError::Unsupported);
        }
        if signature != gates.signature
            || vector.len() != gates.banks.len()
            || vector.iter().any(|&value| value > 1)
        {
            return Err(DeliveryError::InvalidInput(
                "Gate vector does not match the compiled route topology".into(),
            ));
        }
        let token = self.writes.commit_token + 1;
        if token > MAX_COMMIT_TOKEN {
            return Err(DeliveryError::Unresolved(EngineError::Protocol(
                "mixer gate commit tokens exhausted",
            )));
        }
        let bank = (token % 2) as usize;
        let commit = gates.commit;
        let applied = gates.applied;
        let entries: Vec<_> = gates
            .banks
            .iter()
            .zip(vector)
            .map(|(channels, &value)| (channels[bank].clone(), f64::from(value)))
            .collect();

        for entries in entries.chunks(MAX_WRITE_CHANNELS) {
            let payload = batch_set(entries);
            if self.writes.ordered {
                self.ordered(&payload, deadline)?;
            } else {
                // The legacy protocol acknowledges admission. All stages
                // and the final switch enter the same performer FIFO.
                self.send(Request::BatchSet, &payload, deadline)
                    .and_then(protocol::ack)
                    .map_err(write_failure)?;
            }
        }

        let payload = batch_set(&[(commit.to_owned(), f64::from(token))]);
        if self.writes.ordered {
            self.ordered(&payload, deadline)?;
        } else {
            let first = self.recovery_deadline(deadline);
            match self
                .send(Request::BatchSet, &payload, first)
                .and_then(protocol::ack)
            {
                Ok(()) => {}
                // A legacy commit whose response was lost is confirmable
                // only by its exact echo. Never resend the commit.
                Err(EngineError::Timeout(_)) if self.use_standby() => {}
                Err(error) => return Err(write_failure(error)),
            }
        }

        let payload = batch_get(applied);
        loop {
            let first = self.recovery_deadline(deadline);
            let echo = self
                .send(Request::BatchGet, &payload, first)
                .and_then(applied_value);
            let observed = match echo {
                Err(EngineError::Timeout(_)) if self.use_standby() => self
                    .send(Request::BatchGet, &payload, deadline)
                    .and_then(applied_value),
                result => result,
            }
            .map_err(DeliveryError::Unresolved)?;
            if observed == f64::from(token) {
                self.writes.commit_token = token;
                return Ok(());
            }
            if observed != f64::from(self.writes.commit_token) {
                return Err(DeliveryError::Unresolved(EngineError::Protocol(
                    "unexpected mixer gate applied token",
                )));
            }
            thread::sleep(TICK);
        }
    }

    fn ordered(&mut self, body: &[u8], deadline: Instant) -> DeliveryResult {
        let id = self
            .writes
            .next_id
            .checked_add(1)
            .ok_or(DeliveryError::Unresolved(EngineError::Protocol(
                "live write identities exhausted",
            )))?;
        self.writes.next_id = id;
        let mut payload = self.private.writer.to_vec();
        payload.extend_from_slice(&id.to_le_bytes());
        let identity: [u8; IDENTITY_BYTES] = payload[..IDENTITY_BYTES]
            .try_into()
            .expect("writer nonce and write ID");
        payload.extend_from_slice(body);

        loop {
            let first = self.recovery_deadline(deadline);
            let response = self
                .send(Request::OrderedWrite, &payload, first)
                .and_then(|bytes| ordered_reply(bytes, &identity));
            let receipt = match response {
                Err(EngineError::Timeout(_)) if self.use_standby() => self
                    .send(Request::OrderedWrite, &identity, deadline)
                    .and_then(|bytes| ordered_reply(bytes, &identity)),
                result => result,
            }
            .map_err(DeliveryError::Unresolved)?;

            match receipt {
                Receipt::Drained => return Ok(()),
                Receipt::Rejected(message) => return Err(DeliveryError::Rejected(message)),
                Receipt::Fenced => return Err(DeliveryError::Fenced),
                Receipt::Unavailable => {
                    return Err(DeliveryError::Unresolved(EngineError::Protocol(
                        "live write receipt unavailable for this performance",
                    )));
                }
                Receipt::Queued => {
                    // Only the original identity is sent while waiting. The
                    // mailbox may still drain a pending preview after a read.
                    payload.truncate(IDENTITY_BYTES);
                    thread::sleep(TICK);
                }
            }
        }
    }

    pub(super) fn recovery_deadline(&self, deadline: Instant) -> Instant {
        if self.standby.is_some() {
            let now = Instant::now();
            now + deadline.saturating_duration_since(now) / 2
        } else {
            deadline
        }
    }

    pub(super) fn use_standby(&mut self) -> bool {
        let Some(socket) = self.standby.take() else {
            return false;
        };
        self.control = socket;
        self.clean = true;
        true
    }
}

fn write_failure(error: EngineError) -> DeliveryError {
    match error {
        EngineError::Rejected { message, .. } => DeliveryError::Rejected(message),
        _ => DeliveryError::Unresolved(error),
    }
}

pub(super) fn append_name(bytes: &mut Vec<u8>, name: &str) {
    bytes.extend_from_slice(&(name.len() as u16).to_le_bytes());
    bytes.extend_from_slice(name.as_bytes());
}

fn batch_set(entries: &[(String, f64)]) -> Vec<u8> {
    let mut bytes = (entries.len() as u16).to_le_bytes().to_vec();
    for (name, value) in entries {
        append_name(&mut bytes, name);
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn batch_get(name: &str) -> Vec<u8> {
    let mut bytes = vec![1, 0];
    append_name(&mut bytes, name);
    bytes
}

fn applied_value(bytes: &[u8]) -> Result<f64, EngineError> {
    let invalid = || EngineError::Protocol("malformed mixer gate applied-token readback");
    let value: [u8; 8] = bytes
        .strip_prefix(&[1, 0])
        .ok_or_else(invalid)?
        .try_into()
        .map_err(|_| invalid())?;
    let value = f64::from_le_bytes(value);
    if !value.is_finite() {
        return Err(invalid());
    }
    Ok(value)
}

#[derive(Debug, PartialEq, Eq)]
enum Receipt {
    Drained,
    Rejected(String),
    Fenced,
    Unavailable,
    Queued,
}

fn ordered_reply(bytes: &[u8], identity: &[u8; IDENTITY_BYTES]) -> Result<Receipt, EngineError> {
    let invalid = || EngineError::Protocol("invalid ordered live write receipt");
    let outcome = bytes
        .strip_prefix(identity.as_slice())
        .ok_or_else(invalid)?;
    match outcome {
        [0] => Ok(Receipt::Drained),
        [1, diagnostic @ ..] if !diagnostic.is_empty() => Ok(Receipt::Rejected(
            std::str::from_utf8(diagnostic)
                .map_err(|_| invalid())?
                .into(),
        )),
        [2] => Ok(Receipt::Fenced),
        [3] => Ok(Receipt::Unavailable),
        [4] => Ok(Receipt::Queued),
        _ => Err(invalid()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_and_receipt_bytes_match_v2_wire_contract() {
        let identity = [42; IDENTITY_BYTES];
        assert_eq!(batch_get("é"), [1, 0, 2, 0, 0xc3, 0xa9]);
        assert_eq!(
            batch_set(&[("é".into(), 1.)]),
            [1, 0, 2, 0, 0xc3, 0xa9, 0, 0, 0, 0, 0, 0, 0xf0, 0x3f]
        );
        let receipt = |tail: &[u8]| ordered_reply(&[identity.as_slice(), tail].concat(), &identity);
        assert_eq!(receipt(&[0]).unwrap(), Receipt::Drained);
        assert_eq!(receipt(&[4]).unwrap(), Receipt::Queued);
        assert_eq!(receipt(&[2]).unwrap(), Receipt::Fenced);
        assert_eq!(receipt(&[3]).unwrap(), Receipt::Unavailable);
        assert_eq!(receipt(&[1, b'x']).unwrap(), Receipt::Rejected("x".into()));
        for invalid in [&[][..], &[0, 5], &[1], &[1, 0xff], &[5]] {
            assert!(receipt(invalid).is_err());
        }
        assert!(ordered_reply(&[0; IDENTITY_BYTES + 1], &identity).is_err());
        assert!(applied_value(&[1, 0]).is_err());
        let echo = |value: f64| applied_value(&[&[1, 0], value.to_le_bytes().as_slice()].concat());
        assert_eq!(echo(2.).unwrap(), 2.);
        assert!(echo(f64::NAN).is_err());
    }
}
