//! Stable little-endian live-mixer-v2 wire format. See the MIT native
//! MixerRevisionProtocol contract and the Electron codec for interoperability.
use crate::engine::EngineError;

pub(super) const MAX_SITES: usize = 512;
pub(super) const MAX_SLOTS: u16 = 1024;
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

pub(super) struct Cold<'a> {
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
    let chains = (0..site_count).map(|site| if site == post_site { tokens } else { &[] });
    candidate_chains(fence, chains, tokens, cold)
}

pub(super) fn candidate_chains<'a, 'b>(
    fence: &[u8],
    chains: impl ExactSizeIterator<Item = &'b [u16]>,
    tokens: &[u16],
    cold: impl ExactSizeIterator<Item = Cold<'a>>,
) -> Result<Vec<u8>, EngineError> {
    let mut bytes = fence.to_vec();
    bytes.extend_from_slice(&(chains.len() as u16).to_le_bytes());
    for chain in chains {
        bytes.extend_from_slice(&(chain.len() as u16).to_le_bytes());
        for token in chain {
            bytes.extend_from_slice(&token.to_le_bytes());
        }
    }
    if cold.len() != 0 {
        bytes.push(cold.len() as u8);
    }
    for cold in cold {
        let opcode = cold.opcode.as_bytes();
        if cold.slot >= MAX_SLOTS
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
        bytes.extend_from_slice(&[0; 4]); // No numeric or string ports.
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
    pub ready: bool,
    pub cold: bool,
    pub generation: u64,
    pub audible: u64,
    pub snapshot: Option<Snapshot<'a>>,
}

pub(super) struct Snapshot<'a> {
    pub rate: u32,
    pub document: &'a str,
    pub chains: Vec<Vec<u16>>,
    pub applied: Applied,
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
        if rate == 0 || u32::from(owned) + u32::from(reserved) > 16 || draining > MAX_SLOTS {
            return Err(invalid());
        }
        Some((frame, rate))
    } else {
        None
    };
    let snapshot = if flags & 64 != 0 {
        let (frame, rate) = frame_and_rate.ok_or_else(invalid)?;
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
            || resident > MAX_SLOTS + 16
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
        ready,
        cold,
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
