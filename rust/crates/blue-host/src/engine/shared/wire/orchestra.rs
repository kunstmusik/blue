//! Body replacement, structural ownership and initialization status. Wire layout is defined
//! in specs/131-dynamic-orchestra-crud/contracts/engine.md.
use super::{Owner, Reader, owner_bytes};
use crate::engine::{EngineError, protocol::MAX_REQUEST};

const SOURCE_BUDGET: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy)]
pub(crate) struct Fence {
    pub owner: Owner,
    pub request: u64,
    pub base: u64,
    pub score: u64,
    pub mixer: u64,
}

impl Fence {
    pub fn bytes(self) -> Vec<u8> {
        let mut bytes = vec![1];
        owner_bytes(&mut bytes, self.owner);
        for value in [
            self.request,
            self.base + 1,
            self.base,
            self.score,
            self.mixer,
        ] {
            bytes.extend(value.to_le_bytes());
        }
        bytes
    }

    /// One structural operation. Only Prepare is v2. The startup owner
    /// key and route are both the original public instrument number.
    pub fn change_owner(self, target: u32, restore: Option<&str>) -> Result<Vec<u8>, EngineError> {
        if !(1..=32767).contains(&target) {
            return Err(EngineError::InvalidInput(
                "Invalid Orchestra target.".into(),
            ));
        }
        let mut bytes = self.bytes();
        bytes[0] = 2;
        bytes.extend([1, u8::from(restore.is_none())]);
        bytes.extend(target.to_le_bytes());
        bytes.extend(u64::from(target).to_le_bytes());
        if let Some(source) = restore {
            // Install only into the vacant slot. The host supplies the
            // confirmed body, never the uncommitted text from the editor.
            for value in [0, self.request, u64::from(target)] {
                bytes.extend(value.to_le_bytes());
            }
            append_source(&mut bytes, source)?;
        }
        Ok(bytes)
    }

    /// One v2 transaction. The original owner survives both directions;
    /// only the public number and its reserved route change.
    pub fn move_owner(
        self,
        owner: u32,
        from: u32,
        to: u32,
        source: &str,
    ) -> Result<Vec<u8>, EngineError> {
        if from == to
            || (owner != from && owner != to)
            || ![from, to].iter().all(|n| (1..=32767).contains(n))
        {
            return Err(EngineError::InvalidInput("Invalid Orchestra move.".into()));
        }
        let mut bytes = self.bytes();
        bytes[0] = 2;
        bytes.push(2);
        for (tag, target) in [(1, from), (0, to)] {
            bytes.push(tag);
            bytes.extend(target.to_le_bytes());
            bytes.extend(u64::from(owner).to_le_bytes());
        }
        for value in [0, self.request, u64::from(to)] {
            bytes.extend(value.to_le_bytes());
        }
        append_source(&mut bytes, source)?;
        Ok(bytes)
    }

    pub fn prepare(self, target: u32, source: &str) -> Result<Vec<u8>, EngineError> {
        let mut bytes = self.bytes();
        for value in [u64::from(target), self.request, u64::from(target)] {
            bytes.extend(value.to_le_bytes());
        }
        bytes.extend(target.to_le_bytes());
        append_source(&mut bytes, source)?;
        Ok(bytes)
    }
}

fn append_source(bytes: &mut Vec<u8>, source: &str) -> Result<(), EngineError> {
    if source.is_empty()
        || source.contains('\0')
        || source.len() > SOURCE_BUDGET
        || source.len() > MAX_REQUEST - bytes.len() - 4
    {
        return Err(EngineError::InvalidInput(
            "Invalid or oversized live Orchestra source.".into(),
        ));
    }
    bytes.extend((source.len() as u32).to_le_bytes());
    bytes.extend(source.as_bytes());
    Ok(())
}

pub(crate) fn status(owner: Owner, after: u64) -> Vec<u8> {
    let mut bytes = vec![2];
    owner_bytes(&mut bytes, owner);
    bytes.extend(after.to_le_bytes());
    bytes
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Pending,
    Ready,
    Submitted,
    Applied,
    Unchanged,
    Cancelled,
    Superseded,
    Stale,
    Invalid,
    Unsupported,
    Capacity,
    CompileFailure,
    PreparationFailure,
    SessionEnded,
    Fault,
    Gap,
}

#[derive(Debug)]
pub(crate) struct Receipt {
    pub applied: u64,
    pub score: u64,
    pub mixer: u64,
    pub frame: u64,
    pub order: u32,
    pub outcome: Outcome,
    pub detail: String,
    pub failure: Option<Failure>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Failure {
    pub sequence: u64,
    pub request: u64,
    pub frame: u64,
    pub target: u32,
}

pub(crate) fn receipt(
    payload: &[u8],
    owner: Owner,
    fence: Option<Fence>,
    after: Option<u64>,
) -> Result<Receipt, EngineError> {
    let malformed = || EngineError::Protocol("malformed live Orchestra receipt");
    let mut reader = Reader(payload);
    if reader.byte()? != if after.is_some() { 2 } else { 1 }
        || (reader.u64()?, reader.u64()?) != (owner.session, owner.generation)
        || reader.u64()? != fence.map_or(0, |guard| guard.request)
    {
        return Err(malformed());
    }
    let applied = reader.u64()?;
    let frame = reader.u64()?;
    let score = reader.u64()?;
    let mixer = reader.u64()?;
    let order = reader.u32()?;
    let _active = reader.u32()?;
    let _draining = reader.u32()?;
    let _available = reader.u32()?;
    let programs = reader.u32()?;
    let source_bytes = reader.u32()?;
    use Outcome::*;
    let outcome = reader.tag(&[
        Pending,
        Ready,
        Submitted,
        Applied,
        Unchanged,
        Cancelled,
        Superseded,
        Stale,
        Invalid,
        Unsupported,
        Capacity,
        CompileFailure,
        PreparationFailure,
        SessionEnded,
        Fault,
        Gap,
    ])?;
    let length = reader.u32()? as usize;
    if length > 1024
        || fence.is_some_and(|guard| mixer != guard.mixer)
        || programs > 1024
        || source_bytes as usize > SOURCE_BUDGET
        || (outcome == Applied
            && !fence.is_some_and(|guard| applied == guard.base + 1 && score == guard.score))
    {
        return Err(malformed());
    }
    let (detail, remaining) = reader.0.split_at_checked(length).ok_or_else(malformed)?;
    let detail = std::str::from_utf8(detail).map_err(|_| malformed())?;
    if detail.contains('\0') {
        return Err(malformed());
    }
    let mut reader = Reader(remaining);
    let failure = match after {
        Some(after) if reader.flag()? => {
            let failure = Failure {
                sequence: reader.u64()?,
                request: reader.u64()?,
                frame: reader.u64()?,
                target: reader.u32()?,
            };
            if after.checked_add(1) != Some(failure.sequence)
                || failure.request == 0
                || !(1..=32_767).contains(&failure.target)
            {
                return Err(malformed());
            }
            Some(failure)
        }
        _ => None,
    };
    if !reader.0.is_empty() {
        return Err(malformed());
    }
    Ok(Receipt {
        applied,
        score,
        mixer,
        frame,
        order,
        outcome,
        detail: detail.into(),
        failure,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    #[test]
    fn renumber_preserves_the_original_owner_on_install_and_undo() {
        let fence = Fence {
            owner: Owner {
                session: 1,
                generation: 2,
            },
            request: 9,
            base: 3,
            score: 4,
            mixer: 1,
        };
        for (from, to) in [(1u32, 8u32), (8, 1)] {
            let bytes = fence.move_owner(1, from, to, "a=1").unwrap();
            assert_eq!(bytes[0], 2);
            assert_eq!(&bytes[1..57], &fence.bytes()[1..]);
            assert_eq!(&bytes[57..59], &[2, 1]);
            assert_eq!(&bytes[59..63], &from.to_le_bytes());
            assert_eq!(&bytes[63..71], &1u64.to_le_bytes());
            assert_eq!(bytes[71], 0);
            assert_eq!(&bytes[72..76], &to.to_le_bytes());
            assert_eq!(&bytes[76..84], &1u64.to_le_bytes());
            assert_eq!(&bytes[84..92], &0u64.to_le_bytes());
            assert_eq!(&bytes[92..100], &9u64.to_le_bytes());
            assert_eq!(&bytes[100..108], &u64::from(to).to_le_bytes());
            assert_eq!(&bytes[108..], b"\x03\0\0\0a=1");
        }
        for (from, to) in [(1, 1), (0, 1), (7, 8), (1, 32768)] {
            assert!(fence.move_owner(1, from, to, "a=1").is_err());
        }
    }

    #[test]
    fn structural_prepare_preserves_v1_fence_and_uses_the_original_owner() {
        let fence = Fence {
            owner: Owner {
                session: 1,
                generation: 2,
            },
            request: 3,
            base: 4,
            score: 6,
            mixer: 0,
        };
        let withdraw = fence.change_owner(7, None).unwrap();
        let install = fence.change_owner(7, Some("a=1")).unwrap();
        for payload in [&withdraw, &install] {
            assert_eq!(payload[0], 2);
            assert_eq!(&payload[1..57], &fence.bytes()[1..]);
        }
        assert_eq!(hex(&withdraw[57..]), "0101070000000700000000000000");
        assert_eq!(
            hex(&install[57..]),
            concat!(
                "0100070000000700000000000000",
                "00000000000000000300000000000000070000000000000003000000613d31"
            )
        );
        for id in [0, 32768] {
            assert!(fence.change_owner(id, None).is_err());
        }
        for bad in ["", "a\0b"] {
            assert!(fence.change_owner(7, Some(bad)).is_err());
        }
    }

    #[test]
    fn us1_body_and_receipt_match_native_golden() {
        let owner = Owner {
            session: 1,
            generation: 2,
        };
        let fence = Fence {
            owner,
            request: 3,
            base: 4,
            score: 6,
            mixer: 0,
        };
        assert_eq!(
            hex(&status(owner, 0)),
            "02010000000000000002000000000000000000000000000000"
        );
        assert_eq!(
            hex(&fence.bytes()),
            "010100000000000000020000000000000003000000000000000500000000000000040000000000000006000000000000000000000000000000"
        );
        // Rust uses the request counter as its definition token.
        assert_eq!(
            hex(&fence.prepare(7, "aSig = p4\nouts aSig, aSig").unwrap()),
            "010100000000000000020000000000000003000000000000000500000000000000040000000000000006000000000000000000000000000000070000000000000003000000000000000700000000000000070000001900000061536967203d2070340a6f75747320615369672c2061536967"
        );
        let payload = "0101000000000000000200000000000000030000000000000005000000000000004000000000000000060000000000000000000000000000000200000001000000010000000300000001000000190000000300000000";
        let mut bytes: Vec<_> = payload
            .as_bytes()
            .chunks_exact(2)
            .map(|chunk| u8::from_str_radix(std::str::from_utf8(chunk).unwrap(), 16).unwrap())
            .collect();
        let applied = receipt(&bytes, owner, Some(fence), None).unwrap();
        assert_eq!(
            (
                applied.outcome,
                applied.applied,
                applied.frame,
                applied.order
            ),
            (Outcome::Applied, 5, 64, 2)
        );
        // A routed launcher fences the stable ingress epoch, not the
        // independent count of audible routing changes.
        let routed = Fence { mixer: 1, ..fence };
        assert_eq!(&routed.bytes()[49..57], &1u64.to_le_bytes());
        assert!(receipt(&bytes, owner, Some(routed), None).is_err());
        bytes[49] = 1;
        assert!(receipt(&bytes, owner, Some(fence), None).is_err());
        assert_eq!(receipt(&bytes, owner, Some(routed), None).unwrap().mixer, 1);
        bytes[49] = 0;
        bytes[25] = 6;
        assert!(receipt(&bytes, owner, Some(fence), None).is_err());
        bytes[25] = 5;
        bytes.push(0);
        assert!(receipt(&bytes, owner, Some(fence), None).is_err());
    }
    #[test]
    fn initialization_status_requires_the_next_cursor_and_exact_tail() {
        let owner = Owner {
            session: 1,
            generation: 2,
        };
        let payload = "02010000000000000002000000000000000000000000000000050000000000000040000000000000000600000000000000000000000000000002000000010000000100000003000000010000001900000001000000000101000000000000000700000000000000400000000000000008000000";
        let mut bytes: Vec<_> = payload
            .as_bytes()
            .chunks_exact(2)
            .map(|chunk| u8::from_str_radix(std::str::from_utf8(chunk).unwrap(), 16).unwrap())
            .collect();
        let status = receipt(&bytes, owner, None, Some(0)).unwrap();
        assert_eq!(status.outcome, Outcome::Ready);
        assert_eq!(
            status.failure,
            Some(Failure {
                sequence: 1,
                request: 7,
                frame: 64,
                target: 8
            })
        );
        assert!(receipt(&bytes, owner, None, Some(1)).is_err());
        assert!(receipt(&bytes, owner, None, None).is_err());
        bytes.pop();
        assert!(receipt(&bytes, owner, None, Some(0)).is_err());
    }
}
