//! project-input-v1 wire subset from the in-tree MIT
//! ProjectPerformanceProtocol.h and project-performance-v1.tsv.
use super::{ManagedInputField, ManagedInputNote};
use crate::engine::{EngineError, shared::wire::Owner};

pub(in crate::engine) const MAX_VOICES: usize = 64;
const MAX_FIELDS: usize = 64;
const MAX_FIELD_BYTES: usize = 1024;
const MAX_DIAGNOSTIC: usize = 16 * 1024;
const MAX_FRAME: u64 = 1 << 52;
const VERSION: u8 = 1;
const MIN_RECEIPT_BYTES: usize = 31;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::engine) struct Identity {
    pub owner: Owner,
    pub request: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::engine) enum Disposition {
    Rejected,
    Admitted,
    Cancelled,
    Started,
    Released,
    Finished,
    RuntimeFailure,
}

#[derive(Debug)]
pub(in crate::engine) struct Receipt {
    pub identity: Identity,
    pub disposition: Disposition,
    pub frame: Option<u64>,
    pub token: Option<u64>,
    pub diagnostic: String,
}

pub(in crate::engine) fn fence(identity: Identity) -> Vec<u8> {
    let mut bytes = vec![VERSION];
    bytes.extend_from_slice(&identity.owner.session.to_le_bytes());
    bytes.extend_from_slice(&identity.owner.generation.to_le_bytes());
    bytes.extend_from_slice(&identity.request.to_le_bytes());
    bytes
}

pub(in crate::engine) fn release(identity: Identity, source: u64, token: Option<u64>) -> Vec<u8> {
    let mut bytes = fence(identity);
    bytes.extend_from_slice(&source.to_le_bytes());
    bytes.extend_from_slice(&token.unwrap_or(0).to_le_bytes());
    bytes
}

pub(in crate::engine) fn batch(
    identity: Identity,
    source: u64,
    epoch: u64,
    revision: u64,
    rate: f64,
    tokens: &[u64],
    notes: &[ManagedInputNote],
) -> Result<Vec<u8>, String> {
    let mut bytes = fence(identity);
    bytes.extend_from_slice(&source.to_le_bytes());
    bytes.extend_from_slice(&epoch.to_le_bytes());
    bytes.extend_from_slice(&revision.to_le_bytes());
    bytes.extend_from_slice(&(notes.len() as u16).to_le_bytes());
    for (token, note) in tokens.iter().zip(notes) {
        let start = rate * note.onset_seconds;
        let end = start + rate * note.duration_seconds.max(0.);
        if !start.is_finite()
            || note.onset_seconds < 0.
            || end > MAX_FRAME as f64
            || !note.duration_seconds.is_finite()
        {
            return Err("Managed input timing is outside the engine clock.".into());
        }
        if note.pfields.len() > MAX_FIELDS {
            return Err("A managed note has too many p-fields.".into());
        }
        let target = match &note.instrument {
            ManagedInputField::Number(id)
                if id.is_finite() && (1. ..f64::from(u32::MAX) + 1.).contains(id) =>
            {
                id.trunc() as u32
            }
            ManagedInputField::Text(name) if !name.trim().is_empty() => 0,
            _ => return Err("A managed note needs a valid instrument target.".into()),
        };
        bytes.extend_from_slice(&token.to_le_bytes());
        bytes.extend_from_slice(&(start.round() as u64).to_le_bytes());
        bytes.extend_from_slice(&note.duration_seconds.to_le_bytes());
        bytes.extend_from_slice(&target.to_le_bytes());
        field(&mut bytes, &note.instrument)?;
        bytes.extend_from_slice(&(note.pfields.len() as u16).to_le_bytes());
        for value in &note.pfields {
            field(&mut bytes, value)?;
        }
        if bytes.len() > super::super::protocol::MAX_REQUEST {
            return Err("Managed input exceeds the engine's request budget.".into());
        }
    }
    Ok(bytes)
}

fn field(bytes: &mut Vec<u8>, value: &ManagedInputField) -> Result<(), String> {
    match value {
        ManagedInputField::Number(number) if number.is_finite() => {
            bytes.push(0);
            bytes.extend_from_slice(&number.to_le_bytes());
        }
        ManagedInputField::Text(value)
            if value.len() <= MAX_FIELD_BYTES && !value.contains(['\0', '\r', '\n']) =>
        {
            bytes.push(1);
            bytes.extend_from_slice(&(value.len() as u32).to_le_bytes());
            bytes.extend_from_slice(value.as_bytes());
        }
        _ => return Err("Invalid managed input field.".into()),
    }
    Ok(())
}

pub(in crate::engine) fn reply(bytes: &[u8], expected: Identity) -> Result<Receipt, EngineError> {
    let mut reader = Reader(bytes);
    let receipt = reader.receipt()?;
    if receipt.identity != expected || !reader.0.is_empty() {
        return Err(malformed());
    }
    Ok(receipt)
}

pub(in crate::engine) fn receipts(
    bytes: &[u8],
    expected: Identity,
) -> Result<Vec<Receipt>, EngineError> {
    let mut reader = Reader(bytes);
    if reader.identity()? != expected {
        return Err(malformed());
    }
    let count = u16::from_le_bytes(reader.take()?) as usize;
    if count > 3 * MAX_VOICES || count > reader.0.len() / MIN_RECEIPT_BYTES {
        return Err(malformed());
    }
    let records = (0..count)
        .map(|_| reader.receipt())
        .collect::<Result<Vec<_>, _>>()?;
    if !reader.0.is_empty() || records.iter().any(|r| r.identity.owner != expected.owner) {
        return Err(malformed());
    }
    Ok(records)
}

fn malformed() -> EngineError {
    EngineError::Protocol("malformed managed input response")
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], EngineError> {
        let (head, tail) = self.0.split_first_chunk().ok_or_else(malformed)?;
        self.0 = tail;
        Ok(*head)
    }

    fn identity(&mut self) -> Result<Identity, EngineError> {
        if self.take::<1>()? != [VERSION] {
            return Err(malformed());
        }
        let owner = Owner {
            session: self.u64()?,
            generation: self.u64()?,
        };
        let request = self.u64()?;
        if owner.session == 0 || owner.generation == 0 || request == 0 {
            return Err(malformed());
        }
        Ok(Identity { owner, request })
    }

    fn u64(&mut self) -> Result<u64, EngineError> {
        Ok(u64::from_le_bytes(self.take()?))
    }

    fn receipt(&mut self) -> Result<Receipt, EngineError> {
        let identity = self.identity()?;
        let [code, flags] = self.take()?;
        let disposition = match code {
            0 => Disposition::Rejected,
            1 => Disposition::Admitted,
            2 => Disposition::Cancelled,
            3 => Disposition::Started,
            4 => Disposition::Released,
            5 => Disposition::Finished,
            6 => Disposition::RuntimeFailure,
            _ => return Err(malformed()),
        };
        if flags & !3 != 0 {
            return Err(malformed());
        }
        let frame = (flags & 1 != 0).then(|| self.u64()).transpose()?;
        let token = (flags & 2 != 0).then(|| self.u64()).transpose()?;
        let size = u32::from_le_bytes(self.take()?) as usize;
        if size > MAX_DIAGNOSTIC || token == Some(0) {
            return Err(malformed());
        }
        let (message, tail) = self.0.split_at_checked(size).ok_or_else(malformed)?;
        let diagnostic = std::str::from_utf8(message).map_err(|_| malformed())?;
        if diagnostic.contains('\0') {
            return Err(malformed());
        }
        self.0 = tail;
        Ok(Receipt {
            identity,
            disposition,
            frame,
            token,
            diagnostic: diagnostic.into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDENTITY: Identity = Identity {
        owner: Owner {
            session: 0x0102030405060708,
            generation: 9,
        },
        request: 10,
    };

    fn fixture(key: &str) -> Vec<u8> {
        let rows = include_str!(
            "../../../../../../native/blue-engine/tests/fixtures/project-performance-v1.tsv"
        );
        let hex = rows
            .lines()
            .filter_map(|row| row.split_once('\t'))
            .find_map(|(name, hex)| (name == key).then_some(hex))
            .unwrap();
        hex.as_bytes()
            .chunks_exact(2)
            .map(|digits| u8::from_str_radix(std::str::from_utf8(digits).unwrap(), 16).unwrap())
            .collect()
    }

    #[test]
    fn matches_the_engine_wire_fixture_for_requests_and_receipts() {
        use ManagedInputField::{Number, Text};
        let note = ManagedInputNote {
            instrument: Number(5.125),
            onset_seconds: 0.01,
            duration_seconds: -2.,
            pfields: vec![Number(1.5), Text("é".into()), Text(String::new())],
        };
        assert_eq!(
            batch(IDENTITY, 11, 12, 13, 12_000., &[14], &[note]).unwrap(),
            fixture("batch"),
        );
        let note = ManagedInputNote {
            instrument: Text("Voice".into()),
            onset_seconds: 0.01,
            duration_seconds: 0.5,
            pfields: vec![],
        };
        assert_eq!(
            batch(IDENTITY, 11, 12, 13, 12_000., &[14], &[note]).unwrap(),
            fixture("batch-named"),
        );
        assert_eq!(release(IDENTITY, 11, Some(14)), fixture("release"));
        assert_eq!(release(IDENTITY, 11, None), fixture("release-owner"));
        assert_eq!(fence(IDENTITY), fixture("panic"));
        let started = reply(&fixture("started"), IDENTITY).unwrap();
        assert_eq!(started.token, Some(14));
        assert_eq!(started.frame, Some(0));
        assert_eq!(started.disposition, Disposition::Started);
        let read = Identity {
            request: 15,
            ..IDENTITY
        };
        let records = receipts(&fixture("receipts"), read).unwrap();
        assert_eq!(records[0].identity, IDENTITY);
        assert_eq!(records[0].disposition, Disposition::Cancelled);
    }

    #[test]
    fn rejects_truncated_or_stale_replies() {
        let mut bytes = fixture("receipts");
        let read = Identity {
            request: 15,
            ..IDENTITY
        };
        assert!(receipts(&bytes, IDENTITY).is_err());
        bytes.pop();
        assert!(receipts(&bytes, read).is_err());
        let started = fixture("started");
        for size in 0..started.len() {
            assert!(reply(&started[..size], IDENTITY).is_err());
        }
    }
}
