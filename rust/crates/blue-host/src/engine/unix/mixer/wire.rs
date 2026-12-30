//! Stable little-endian live-mixer-v2 wire format. See the MIT native
//! MixerRevisionProtocol contract and the Electron codec for interoperability.
use crate::engine::{EngineError, MixerRouteControlKind};
use blue_data::project::LiveMixerRoutingCandidate;

pub(super) const MAX_SITES: usize = 512;
pub(super) const MAX_SLOTS: u16 = SEND_OFFSET;
pub(super) const MAX_COLD_STAGES: u8 = 16;
const _: () = assert!(MAX_SLOTS as usize == blue_data::project::MAX_LIVE_MIXER_PROCESSORS);
pub(super) const SEND_OFFSET: u16 = 1024;
pub(super) const MAX_STRIPS: u16 = (MAX_SITES / 2) as u16;
pub(super) const MAX_SENDS: u16 = 1024;
const _: () = assert!(MAX_STRIPS as usize == LiveMixerRoutingCandidate::MAX_STRIPS);
const _: () = assert!(MAX_SENDS as usize == LiveMixerRoutingCandidate::MAX_SENDS);
pub(super) const BYPASS: u16 = 0x8000;

const MAX_ENTRIES: usize = 2048;
const MAX_RECEIPTS: u16 = 128;
const MAX_SOURCE: usize = 65_536;
const MAX_NAME: usize = 128;

fn invalid() -> EngineError {
    EngineError::Protocol("invalid live mixer reply")
}

pub(super) fn document_id(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.:-".contains(&c))
}

pub(super) struct Fence<'a> {
    pub document: &'a str,
    pub generation: u64,
    pub request: u64,
    pub base: u64,
    pub desired: u32,
}

impl Fence<'_> {
    pub(super) fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        name(&mut bytes, self.document);
        for value in [
            self.generation,
            self.request,
            self.base,
            u64::from(self.desired),
        ] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes
    }
}

fn name(bytes: &mut Vec<u8>, value: &str) {
    bytes.extend_from_slice(&(value.len() as u16).to_le_bytes());
    bytes.extend_from_slice(value.as_bytes());
}

// Draining owners reserve their aliases until the end of the fade.
// Undo therefore needs the logical token even for a single gain.
pub(super) fn numeric_port(slot: u16, ordinal: u16) -> String {
    // StockColdMixer::declarePorts requires decimal digits only after
    // the opcode prefix. Give each ordinal a disjoint range of aliases.
    let suffix = u32::from(ordinal) * u32::from(MAX_SLOTS) + u32::from(slot);
    format!("{}{suffix}", super::GAIN_PREFIX)
}

// Numeric port ordinals are local to one logical processor, independent
// of its physical rack position. Ordinal zero preserves the existing alias.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct NumericWrite {
    pub slot: u16,
    pub ordinal: u16,
    pub value: f64,
}

impl NumericWrite {
    pub fn gain(slot: u16, value: f64) -> Self {
        Self {
            slot,
            ordinal: 0,
            value,
        }
    }

    pub fn encode(self, fence: &[u8]) -> Vec<u8> {
        let mut bytes = fence.to_vec();
        bytes.extend_from_slice(&self.slot.to_le_bytes());
        name(&mut bytes, &numeric_port(self.slot, self.ordinal));
        bytes.extend_from_slice(&self.value.to_le_bytes());
        bytes
    }
}

// MixerRevisionPublication::scopedCapacity is shared across the revision.
// MixerMaxNumericPorts separately bounds each processor's local port table.
const MAX_STAGED_WRITES: usize = 32;
const MAX_NUMERIC_PORTS: u16 = 128;

// These are inert labels, never filenames to resolve or interpolate into code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Selector {
    Old,
    New,
}

impl Selector {
    pub fn parse(label: &str) -> Option<Self> {
        match label {
            "old.wav" => Some(Self::Old),
            "new.wav" => Some(Self::New),
            _ => None,
        }
    }

    pub fn port(slot: u16) -> String {
        format!("{}{slot}", super::SELECTOR_PREFIX)
    }

    fn append(self, bytes: &mut Vec<u8>, slot: u16) {
        name(bytes, &Self::port(slot));
        name(
            bytes,
            match self {
                Self::Old => "old.wav",
                Self::New => "new.wav",
            },
        );
    }
}

pub(super) struct ScopedBatch<'a> {
    numeric: &'a [NumericWrite],
    selectors: &'a [(u16, Selector)],
}

impl<'a> ScopedBatch<'a> {
    pub fn new(
        writes: &'a [NumericWrite],
        active: &[u16],
        bound: impl Fn(u16, u16) -> bool,
    ) -> Result<Self, EngineError> {
        if writes.len() > MAX_STAGED_WRITES
            || writes.iter().enumerate().any(|(index, write)| {
                write.slot >= MAX_SLOTS
                    || !active.contains(&write.slot)
                    || write.ordinal >= MAX_NUMERIC_PORTS
                    || !bound(write.slot, write.ordinal)
                    || !(0.0..=1.0).contains(&write.value)
                    || writes[..index]
                        .iter()
                        .any(|prior| prior.slot == write.slot && prior.ordinal == write.ordinal)
            })
        {
            return Err(EngineError::InvalidInput(
                "Invalid live Mixer numeric control batch".into(),
            ));
        }
        Ok(Self {
            numeric: writes,
            selectors: &[],
        })
    }

    pub fn with_selectors(
        mut self,
        selectors: &'a [(u16, Selector)],
        active: &[u16],
    ) -> Result<Self, EngineError> {
        if !self.selectors.is_empty()
            || selectors.len() > MAX_STAGED_WRITES - self.numeric.len()
            || selectors.iter().enumerate().any(|(index, &(slot, _))| {
                slot >= MAX_SLOTS
                    || !active.contains(&slot)
                    || selectors[..index].iter().any(|&(prior, _)| prior == slot)
            })
        {
            return Err(EngineError::InvalidInput(
                "Invalid live Mixer selector batch".into(),
            ));
        }
        self.selectors = selectors;
        Ok(self)
    }

    pub fn is_empty(&self) -> bool {
        self.numeric.is_empty() && self.selectors.is_empty()
    }

    pub fn messages<'b>(
        &'b self,
        fence: &'b [u8],
    ) -> impl Iterator<Item = (super::Request, Vec<u8>)> + 'b {
        self.numeric
            .iter()
            .map(move |write| (super::Request::MixerNumeric, write.encode(fence)))
            .chain(self.selectors.iter().map(move |&(slot, label)| {
                let mut bytes = fence.to_vec();
                bytes.extend_from_slice(&slot.to_le_bytes());
                label.append(&mut bytes, slot);
                (super::Request::MixerString, bytes)
            }))
    }

    #[cfg(test)]
    pub fn writes(&self) -> &[NumericWrite] {
        self.numeric
    }
}

pub(super) struct Cold<'a> {
    pub initial_gains: &'a [f64],
    pub initial_selector: Option<Selector>,
    pub recording: Option<&'a str>,
    pub opcode: &'a str,
    pub source: &'a str,
    pub slot: u16,
}

pub(super) fn candidate<'a>(
    fence: &[u8],
    site_count: usize,
    post_site: usize,
    tokens: &[u16],
    cold: impl ExactSizeIterator<Item = Cold<'a>>,
) -> Result<Vec<u8>, EngineError> {
    if post_site >= site_count || tokens.iter().any(|&token| (token & !BYPASS) >= MAX_SLOTS) {
        return Err(EngineError::InvalidInput(
            "Invalid Mixer effect site or token".into(),
        ));
    }
    let chains = (0..site_count).map(|site| if site == post_site { tokens } else { &[] });
    candidate_chains(fence, chains, tokens, cold)
}

pub(super) fn candidate_chains<'a, 'b>(
    fence: &[u8],
    chains: impl ExactSizeIterator<Item = &'b [u16]>,
    tokens: &[u16],
    cold: impl ExactSizeIterator<Item = Cold<'a>>,
) -> Result<Vec<u8>, EngineError> {
    let overflow =
        || EngineError::InvalidInput("Live Mixer candidate exceeds protocol limits".into());
    if chains.len() > MAX_SITES || cold.len() > usize::from(MAX_COLD_STAGES) {
        return Err(overflow());
    }
    let mut bytes = fence.to_vec();
    bytes.extend_from_slice(&(chains.len() as u16).to_le_bytes());
    let mut remaining = MAX_ENTRIES;
    for chain in chains {
        remaining = remaining.checked_sub(chain.len()).ok_or_else(overflow)?;
        bytes.extend_from_slice(&(chain.len() as u16).to_le_bytes());
        for token in chain {
            bytes.extend_from_slice(&token.to_le_bytes());
        }
    }
    if cold.len() != 0 {
        bytes.push(u8::try_from(cold.len()).map_err(|_| overflow())?);
    }
    for cold in cold {
        let opcode = cold.opcode.as_bytes();
        if cold.slot >= MAX_SLOTS
            || cold.recording.is_some_and(|path| {
                cold.initial_selector.is_some()
                    || path.is_empty()
                    || path.len() > 4096
                    || path.contains('\0')
            })
            || cold.initial_gains.len() > usize::from(MAX_NUMERIC_PORTS)
            || cold
                .initial_gains
                .iter()
                .any(|value| !(0.0..=1.0).contains(value))
            || !tokens.contains(&cold.slot)
            || opcode.len() > MAX_NAME
            || !opcode.first().is_some_and(u8::is_ascii_alphabetic)
            || !opcode
                .iter()
                .all(|c| c.is_ascii_alphanumeric() || *c == b'_')
            || cold.source.is_empty()
            || cold.source.len() > MAX_SOURCE
            || cold.source.contains('\0')
        {
            return Err(EngineError::InvalidInput(
                "Invalid live mixer processor definition".into(),
            ));
        }
        bytes.extend_from_slice(&cold.slot.to_le_bytes());
        bytes.push(1); // Stereo.
        name(&mut bytes, cold.opcode);
        bytes.extend_from_slice(&(cold.source.len() as u32).to_le_bytes());
        bytes.extend_from_slice(cold.source.as_bytes());
        bytes.extend_from_slice(&(cold.initial_gains.len() as u16).to_le_bytes());
        for (ordinal, value) in cold.initial_gains.iter().enumerate() {
            name(&mut bytes, &numeric_port(cold.slot, ordinal as u16));
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(
            &u16::from(cold.initial_selector.is_some() || cold.recording.is_some()).to_le_bytes(),
        );
        if let Some(label) = cold.initial_selector {
            label.append(&mut bytes, cold.slot);
        } else if let Some(path) = cold.recording {
            name(&mut bytes, &super::routing::sample::port(cold.slot));
            name(&mut bytes, path);
        }
    }
    Ok(bytes)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Unknown,
    Prepared,
    Pending,
    Applied,
    Cancelled,
    Stale,
    Unsupported,
    Failed,
    Capacity,
    Ended,
}

impl Outcome {
    fn decode(value: u8) -> Result<Self, EngineError> {
        match value {
            0 => Ok(Self::Unknown),
            1 => Ok(Self::Prepared),
            2 => Ok(Self::Pending),
            3 => Ok(Self::Applied),
            4 => Ok(Self::Cancelled),
            5 => Ok(Self::Stale),
            6 => Ok(Self::Unsupported),
            7 => Ok(Self::Failed),
            8 => Ok(Self::Capacity),
            9 => Ok(Self::Ended),
            _ => Err(invalid()),
        }
    }

    pub(super) fn rejection(self) -> &'static str {
        match self {
            Self::Unsupported => "The running mixer cannot install this effect.",
            Self::Failed => "Csound could not prepare or adopt this effect.",
            Self::Capacity => "The running mixer has no available processor capacity.",
            _ => "The live effect change could not be applied.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Applied {
    pub request: u64,
    pub desired: u64,
    pub frame: u64,
    pub order: u32,
}

pub(super) struct Receipt {
    pub outcome: Outcome,
    pub audible: u64,
    pub applied: Applied,
    pub detail: String,
}

pub(super) struct ControlWrite<'a> {
    pub fence: &'a Fence<'a>,
    pub token: u16,
    pub incarnation: u64,
    pub sequence: u64,
    pub kind: MixerRouteControlKind,
    pub value: f64,
}

fn valid_route_level(value: f64) -> bool {
    let largest_db = 20.0 * f64::MAX.log10();
    (value.is_finite() && value < largest_db) || value == f64::NEG_INFINITY
}

/// Encode `MIXER_ROUTING_CONTROL` (`0x4c`), matching `parseMixerRoutingWrite`.
pub(super) fn control_write(write: &ControlWrite<'_>) -> Result<Vec<u8>, EngineError> {
    if write.incarnation == 0 || write.sequence == 0 {
        return Err(EngineError::InvalidInput(
            "Invalid routing control identity".into(),
        ));
    }
    let is_send = matches!(
        write.kind,
        MixerRouteControlKind::Send | MixerRouteControlKind::SendGate
    );
    let valid_token = if is_send {
        (SEND_OFFSET..SEND_OFFSET + MAX_SENDS).contains(&write.token)
    } else {
        write.token < MAX_STRIPS
    };
    let valid_value = match write.kind {
        MixerRouteControlKind::Send
        | MixerRouteControlKind::Gate
        | MixerRouteControlKind::SendGate => {
            write.value.is_finite() && (0.0..=1.0).contains(&write.value)
        }
        MixerRouteControlKind::Level => valid_route_level(write.value),
        MixerRouteControlKind::Pan => {
            write.value.is_finite() && (-1.0..=1.0).contains(&write.value)
        }
    };
    if !valid_token || !valid_value {
        return Err(EngineError::InvalidInput(
            "Invalid routing control token or value".into(),
        ));
    }
    let mut bytes = write.fence.encode();
    bytes.extend_from_slice(&write.token.to_le_bytes());
    bytes.extend_from_slice(&write.incarnation.to_le_bytes());
    bytes.extend_from_slice(&write.sequence.to_le_bytes());
    bytes.push(write.kind as u8);
    bytes.extend_from_slice(&write.value.to_bits().to_le_bytes());
    Ok(bytes)
}

/// Validate a `MIXER_ROUTING_CONTROL` receipt. Unlike revision publication,
/// `writeRoutingControl` does not increment `committedRevision_` and sets
/// `applied.frame == 0` and `applied.order == 0`.
pub(super) fn control_receipt(bytes: &[u8], fence: &Fence<'_>) -> Result<Receipt, EngineError> {
    let mut r = Reader(bytes);
    let outcome = Outcome::decode(r.byte()?)?;
    let generation = r.u64()?;
    let audible = r.u64()?;
    let applied = r.applied()?;
    let detail = r.string(1024)?;
    r.end()?;
    if applied.request != fence.request
        || applied.desired != u64::from(fence.desired)
        || (outcome != Outcome::Ended && generation != fence.generation)
        || applied.frame != 0
        || applied.order != 0
        || match outcome {
            Outcome::Pending | Outcome::Applied => audible != fence.base,
            Outcome::Stale => false,
            Outcome::Unsupported | Outcome::Failed | Outcome::Capacity | Outcome::Ended => false,
            Outcome::Unknown | Outcome::Prepared | Outcome::Cancelled => true,
        }
    {
        return Err(invalid());
    }
    Ok(Receipt {
        outcome,
        audible,
        applied,
        detail: detail.into(),
    })
}

pub(super) fn receipt(bytes: &[u8], fence: &Fence<'_>) -> Result<Receipt, EngineError> {
    let mut r = Reader(bytes);
    let outcome = Outcome::decode(r.byte()?)?;
    let generation = r.u64()?;
    let audible = r.u64()?;
    let applied = r.applied()?;
    let detail = r.string(1024)?;
    r.end()?;
    if applied.request != fence.request
        || applied.desired != u64::from(fence.desired)
        || (outcome != Outcome::Ended && generation != fence.generation)
        || match outcome {
            Outcome::Applied => fence.base.checked_add(1) != Some(audible),
            Outcome::Prepared | Outcome::Pending => applied.order != 0,
            _ => applied.frame != 0 || !terminal_order(outcome, applied.order),
        }
    {
        return Err(invalid());
    }
    Ok(Receipt {
        outcome,
        audible,
        applied,
        detail: detail.into(),
    })
}

// Routing requests opt into cold-owner and capacity diagnostics in the
// terminal order field. Applied receipts continue to carry the audio order.
fn terminal_order(outcome: Outcome, order: u32) -> bool {
    let reason = order >> 16;
    let slot = order & 0xffff;
    (reason == 0 || (outcome == Outcome::Capacity && matches!(reason, 1 | 2)))
        && (slot == 0
            || (slot <= u32::from(MAX_SLOTS)
                && (matches!(outcome, Outcome::Unsupported | Outcome::Failed) || reason == 2)))
}

pub(super) struct Status<'a> {
    pub max_entries: usize,
    pub ready: bool,
    pub cold: bool,
    pub scoped_controls: bool,
    pub generation: u64,
    pub audible: u64,
    pub snapshot: Option<Snapshot<'a>>,
}

pub(super) struct Snapshot<'a> {
    pub frame: u64,
    pub cold: ColdStatus,
    pub rate: u32,
    pub document: &'a str,
    pub chains: Vec<Vec<u16>>,
    pub applied: Applied,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ColdStatus {
    pub owned: u16,
    pub reserved: u16,
    pub draining: u16,
}

impl ColdStatus {
    pub(super) fn settled(self) -> Option<u16> {
        (self.reserved == 0 && self.draining == 0).then_some(self.owned)
    }

    // The serialized publisher cannot have another reservation at
    // adoption. The authored rows include bypassed cold owners. A tail
    // may add one further cold owner, or none for a startup processor.
    pub(super) fn confirms(self, authored: u16) -> bool {
        self.reserved == 0
            && self
                .owned
                .checked_sub(authored)
                .is_some_and(|extra| extra <= self.draining)
    }
}

pub(super) fn status(bytes: &[u8]) -> Result<Status<'_>, EngineError> {
    let mut r = Reader(bytes);
    let flags = r.byte()?;
    let ready = flags & 2 != 0;
    let cold = flags & 8 != 0;
    let generation = r.u64()?;
    let audible = r.u64()?;
    let max_sites = usize::from(r.u16()?);
    let max_entries = usize::from(r.u16()?);
    let max_receipts = r.u16()?;
    if max_sites > MAX_SITES
        || max_entries > MAX_ENTRIES
        || max_receipts > MAX_RECEIPTS
        || (ready
            && (flags & 1 == 0
                || generation == 0
                || max_sites == 0
                || max_entries == 0
                || max_receipts == 0))
    {
        return Err(invalid());
    }
    let frame_and_rate = if flags & (8 | 32) != 0 {
        let frame = r.u64()?;
        let rate = r.u32()?;
        let owned = r.u16()?;
        let reserved = r.u16()?;
        let draining = r.u16()?;
        if rate == 0
            || u32::from(owned) + u32::from(reserved) > u32::from(MAX_COLD_STAGES)
            || draining > MAX_SLOTS
        {
            return Err(invalid());
        }
        Some((
            frame,
            rate,
            ColdStatus {
                owned,
                reserved,
                draining,
            },
        ))
    } else {
        None
    };
    let snapshot = if flags & 64 != 0 {
        let (frame, rate, cold_status) = frame_and_rate.ok_or_else(invalid)?;
        let active = r.u16()?;
        let high_water = r.u16()?;
        let resident = r.u16()?;
        r.u64()?; // Total released processors.
        let document = r.string(MAX_NAME)?;
        let applied = r.applied()?;
        let count = usize::from(r.u16()?);
        if active > high_water
            || active > resident
            || high_water > MAX_SLOTS
            || resident > MAX_SLOTS + u16::from(MAX_COLD_STAGES)
            || (!document.is_empty() && !document_id(document))
            || applied.frame > frame
            || count > max_sites
            || (audible > 0 && (document.is_empty() || applied.request == 0))
            || (audible == 0
                && applied
                    != (Applied {
                        request: 0,
                        desired: 0,
                        frame: 0,
                        order: 0,
                    }))
        {
            return Err(invalid());
        }
        let mut seen = [false; MAX_ENTRIES];
        let mut seen_count = 0;
        let mut sounding = 0;
        let mut chains = Vec::with_capacity(count);
        for _ in 0..count {
            let size = usize::from(r.u16()?);
            seen_count += size;
            if seen_count > max_entries {
                return Err(invalid());
            }
            let mut chain = Vec::with_capacity(size);
            for _ in 0..size {
                let token = r.u16()?;
                let slot = token & !BYPASS;
                let repeated = seen.get_mut(usize::from(slot)).ok_or_else(invalid)?;
                if *repeated || (token != slot && slot >= MAX_SLOTS) {
                    return Err(invalid());
                }
                *repeated = true;
                sounding += u16::from(token < MAX_SLOTS);
                chain.push(token);
            }
            chains.push(chain);
        }
        if sounding != active {
            return Err(invalid());
        }
        if !r.0.is_empty() {
            let used_programs = r.u32()?;
            let max_programs = r.u32()?;
            let used_bytes = r.u32()?;
            let max_bytes = r.u32()?;
            if max_programs == 0
                || max_programs > 1024
                || used_programs > max_programs
                || max_bytes == 0
                || max_bytes > 16 * 1024 * 1024
                || used_bytes > max_bytes
            {
                return Err(invalid());
            }
        }
        Some(Snapshot {
            frame,
            cold: cold_status,
            rate,
            document,
            chains,
            applied,
        })
    } else {
        None
    };
    r.end()?;
    Ok(Status {
        max_entries,
        ready,
        cold,
        scoped_controls: flags & (16 | 128) == (16 | 128),
        generation,
        audible,
        snapshot,
    })
}

pub(super) struct Reader<'a>(pub(super) &'a [u8]);

impl<'a> Reader<'a> {
    pub(super) fn take(&mut self, size: usize) -> Result<&'a [u8], EngineError> {
        let (prefix, rest) = self.0.split_at_checked(size).ok_or_else(invalid)?;
        self.0 = rest;
        Ok(prefix)
    }

    pub(super) fn end(&self) -> Result<(), EngineError> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(invalid())
        }
    }

    fn integer<const N: usize>(&mut self) -> Result<[u8; N], EngineError> {
        self.take(N)?.try_into().map_err(|_| invalid())
    }

    pub(super) fn byte(&mut self) -> Result<u8, EngineError> {
        self.integer::<1>().map(|[value]| value)
    }

    pub(super) fn u16(&mut self) -> Result<u16, EngineError> {
        Ok(u16::from_le_bytes(self.integer()?))
    }

    pub(super) fn u32(&mut self) -> Result<u32, EngineError> {
        Ok(u32::from_le_bytes(self.integer()?))
    }

    pub(super) fn u64(&mut self) -> Result<u64, EngineError> {
        Ok(u64::from_le_bytes(self.integer()?))
    }

    fn string(&mut self, limit: usize) -> Result<&'a str, EngineError> {
        let size = usize::from(self.u16()?);
        if size > limit {
            return Err(invalid());
        }
        std::str::from_utf8(self.take(size)?).map_err(|_| invalid())
    }

    fn applied(&mut self) -> Result<Applied, EngineError> {
        Ok(Applied {
            request: self.u64()?,
            desired: self.u64()?,
            frame: self.u64()?,
            order: self.u32()?,
        })
    }
}

#[cfg(test)]
mod tests {
    mod staging;
    #[test]
    fn reservations_and_draining_tails_cannot_stand_in_for_authored_owners() {
        let confirms = |owned, reserved, draining| {
            ColdStatus {
                owned,
                reserved,
                draining,
            }
            .confirms(1)
        };
        assert!(confirms(1, 0, 0));
        assert!(confirms(1, 0, 1)); // warm tail
        assert!(confirms(2, 0, 1)); // cold tail
        assert!(!confirms(0, 1, 0));
        assert!(!confirms(1, 1, 1));
        assert!(!confirms(0, 0, 1));
        assert!(!confirms(3, 0, 1));
    }

    #[test]
    fn moving_a_restored_delay_requires_both_warm_and_cold_tails_to_expire() {
        let settled_cold = |owned, reserved, draining| {
            ColdStatus {
                owned,
                reserved,
                draining,
            }
            .settled()
        };
        assert_eq!(settled_cold(0, 0, 0), Some(0));
        assert_eq!(settled_cold(1, 0, 0), Some(1));
        assert_eq!(settled_cold(0, 0, 1), None);
        assert_eq!(settled_cold(0, 1, 0), None);
        for (owned, reserved, draining) in [(1, 0, 1), (2, 0, 1), (0, 0, 0), (1, 1, 0), (2, 0, 0)] {
            assert_ne!(settled_cold(owned, reserved, draining), Some(1));
        }
    }

    use super::*;

    #[test]
    fn oversized_installation_counts_cannot_wrap_the_wire() {
        let encode = |count: u16| {
            let tokens = (0..count).collect::<Vec<_>>();
            let definitions = tokens.iter().map(|&slot| Cold {
                slot,
                initial_gains: &[],
                initial_selector: None,
                recording: None,
                opcode: "test",
                source: "fixture",
            });
            candidate(&[], 1, 0, &tokens, definitions)
        };
        assert!(encode(16).is_ok());
        for count in [17, 255, 256, 257, 1024] {
            assert!(encode(count).is_err());
        }
        assert!(candidate(&[], MAX_SITES + 1, 0, &[], std::iter::empty()).is_err());
        assert!(candidate(&[], 1, 0, &[SEND_OFFSET], std::iter::empty()).is_err());
        assert!(candidate(&[], 1, 0, &[MAX_SLOTS - 1], std::iter::empty()).is_ok());
        let excess = vec![0; MAX_ENTRIES + 1];
        assert!(
            candidate_chains(
                &[],
                std::iter::once(excess.as_slice()),
                &[],
                std::iter::empty()
            )
            .is_err()
        );
    }

    fn test_fence() -> Fence<'static> {
        Fence {
            document: "doc",
            generation: 7,
            request: 9,
            base: 3,
            desired: 5,
        }
    }

    fn receipt_bytes(
        outcome: u8,
        generation: u64,
        audible: u64,
        frame: u64,
        order: u32,
    ) -> Vec<u8> {
        let mut bytes = vec![outcome];
        for field in [generation, audible, 9_u64, 5_u64, frame] {
            bytes.extend_from_slice(&field.to_le_bytes());
        }
        bytes.extend_from_slice(&order.to_le_bytes());
        bytes.extend_from_slice(&0_u16.to_le_bytes());
        bytes
    }

    #[test]
    fn control_write_matches_native_wire_layout_and_ranges() {
        let fence = test_fence();
        let bytes = control_write(&ControlWrite {
            fence: &fence,
            token: 1024,
            incarnation: 2,
            sequence: 11,
            kind: MixerRouteControlKind::Send,
            value: 0.5,
        })
        .unwrap();
        let mut expected = fence.encode();
        expected.extend_from_slice(&1024_u16.to_le_bytes());
        expected.extend_from_slice(&2_u64.to_le_bytes());
        expected.extend_from_slice(&11_u64.to_le_bytes());
        expected.push(0);
        expected.extend_from_slice(&0.5_f64.to_bits().to_le_bytes());
        assert_eq!(bytes, expected);
        assert_eq!(bytes.len(), fence.encode().len() + 27);

        let level = control_write(&ControlWrite {
            fence: &fence,
            token: 0,
            incarnation: 1,
            sequence: 1,
            kind: MixerRouteControlKind::Level,
            value: f64::NEG_INFINITY,
        })
        .unwrap();
        assert_eq!(level[fence.encode().len() + 18], 1);

        for (token, incarnation, sequence, kind, value) in [
            (1024, 0, 1, MixerRouteControlKind::Send, 0.5),
            (1024, 1, 0, MixerRouteControlKind::Send, 0.5),
            (1023, 1, 1, MixerRouteControlKind::Send, 0.5),
            (2048, 1, 1, MixerRouteControlKind::SendGate, 1.0),
            (1024, 1, 1, MixerRouteControlKind::Send, 1.1),
            (1024, 1, 1, MixerRouteControlKind::Send, -0.1),
            (1024, 1, 1, MixerRouteControlKind::Send, f64::NAN),
            (256, 1, 1, MixerRouteControlKind::Level, 0.0),
            (0, 1, 1, MixerRouteControlKind::Level, f64::INFINITY),
            (0, 1, 1, MixerRouteControlKind::Level, f64::NAN),
            (0, 1, 1, MixerRouteControlKind::Pan, 1.5),
            (0, 1, 1, MixerRouteControlKind::Pan, -1.5),
            (0, 1, 1, MixerRouteControlKind::Gate, 1.1),
            (256, 1, 1, MixerRouteControlKind::Gate, 0.5),
        ] {
            assert!(
                control_write(&ControlWrite {
                    fence: &fence,
                    token,
                    incarnation,
                    sequence,
                    kind,
                    value,
                })
                .is_err(),
                "{token} {kind:?} {value}"
            );
        }
    }

    #[test]
    fn capacity_refusal_must_match_the_pending_installation() {
        let mut fence = test_fence();
        let order = 1 << 16; // ProcessorSlots without a failed descriptor.
        assert!(
            receipt(
                &receipt_bytes(8, fence.generation, fence.base, 0, order | 2),
                &fence
            )
            .is_err()
        );
        let reply = receipt_bytes(8, fence.generation, fence.base, 0, order);
        let valid = receipt(&reply, &fence).unwrap();
        assert_eq!(valid.outcome, Outcome::Capacity);
        assert_eq!(valid.applied.order, order);

        // Neither a retired run nor the preceding prepare of the same edit
        // can supply the refusal for this installation.
        for field in [1, 17, 25] {
            let mut stale = reply.clone();
            stale[field] -= 1;
            assert!(receipt(&stale, &fence).is_err());
        }
        fence.request += 1;
        assert!(receipt(&reply, &fence).is_err());
    }

    #[test]
    fn control_receipt_validates_same_base_pending_applied_and_stale() {
        let fence = test_fence();
        // Pending and Applied both keep audible == fence.base and frame/order == 0.
        for outcome in [2_u8, 3_u8] {
            let ok = control_receipt(&receipt_bytes(outcome, 7, 3, 0, 0), &fence).unwrap();
            assert_eq!(ok.audible, 3);
            assert!(control_receipt(&receipt_bytes(outcome, 7, 4, 0, 0), &fence).is_err());
            assert!(control_receipt(&receipt_bytes(outcome, 7, 3, 64, 0), &fence).is_err());
            assert!(control_receipt(&receipt_bytes(outcome, 7, 3, 0, 1), &fence).is_err());
        }
        // Stale allows a different audible revision.
        let stale = control_receipt(&receipt_bytes(5, 7, 4, 0, 0), &fence).unwrap();
        assert_eq!(stale.outcome, Outcome::Stale);
        assert_eq!(stale.audible, 4);
        assert!(control_receipt(&receipt_bytes(5, 7, 4, 64, 0), &fence).is_err());
        // Ended may carry a different generation; other outcomes must match.
        assert!(control_receipt(&receipt_bytes(9, 8, 3, 0, 0), &fence).is_ok());
        assert!(control_receipt(&receipt_bytes(6, 8, 3, 0, 0), &fence).is_err());
        // Unexpected outcomes and trailing bytes are rejected.
        assert!(control_receipt(&receipt_bytes(0, 7, 3, 0, 0), &fence).is_err());
        assert!(control_receipt(&receipt_bytes(1, 7, 3, 0, 0), &fence).is_err());
        let mut trailing = receipt_bytes(2, 7, 3, 0, 0);
        trailing.push(0);
        assert!(control_receipt(&trailing, &fence).is_err());
    }
}
