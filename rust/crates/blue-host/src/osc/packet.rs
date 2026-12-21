//! Validate a whole datagram before exposing any command. Arguments carry no
//! authority and only the argument types accepted by Electron's decoder apply.
use super::Command;
use std::collections::VecDeque;

pub(super) const MAX_PACKET_SIZE: usize = 16 * 1024;
pub(super) const PACKET_BUDGET: usize = 64;
pub(super) const MAX_BUNDLE_DEPTH: usize = 8;
const BUNDLE_HEADER: &[u8] = b"#bundle\0";

pub(super) fn decode(packet: &[u8]) -> Result<VecDeque<Command>, &'static str> {
    if packet.len() > MAX_PACKET_SIZE {
        return Err("OSC packet exceeded the size limit.");
    }
    let mut commands = VecDeque::new();
    let mut remaining = PACKET_BUDGET;
    decode_packet(packet, 0, &mut remaining, &mut commands)
        .ok_or("Invalid OSC message or bundle.")?;
    Ok(commands)
}

fn decode_packet(
    packet: &[u8],
    depth: usize,
    remaining: &mut usize,
    commands: &mut VecDeque<Command>,
) -> Option<()> {
    *remaining = remaining.checked_sub(1)?;
    if !packet.len().is_multiple_of(4) {
        return None;
    }
    if let Some(bundle) = packet.strip_prefix(BUNDLE_HEADER) {
        if depth == MAX_BUNDLE_DEPTH {
            return None;
        }
        // Java Blue and Electron use bundle order and ignore the timetag.
        let mut bundle = bundle.get(8..)?;
        while !bundle.is_empty() {
            let (length, rest) = length_prefix(bundle)?;
            let (element, tail) = rest.split_at_checked(length)?;
            decode_packet(element, depth + 1, remaining, commands)?;
            bundle = tail;
        }
        return Some(());
    }

    let (address, args) = string(packet)?;
    if !address.starts_with('/') {
        return None;
    }
    let (tags, args) = string(args)?;
    if !skip_arguments(tags.strip_prefix(',')?, args)?.is_empty() {
        return None;
    }
    if let Some(command) = Command::from_address(address) {
        commands.push_back(command);
    }
    Some(())
}

fn string(bytes: &[u8]) -> Option<(&str, &[u8])> {
    let end = bytes.iter().position(|&byte| byte == 0)?;
    let text = std::str::from_utf8(bytes.get(..end)?).ok()?;
    Some((text, skip_padded(bytes, end + 1)?))
}

fn length_prefix(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let (word, tail) = bytes.split_first_chunk::<4>()?;
    Some((usize::try_from(i32::from_be_bytes(*word)).ok()?, tail))
}

fn skip_padded(bytes: &[u8], length: usize) -> Option<&[u8]> {
    let (value, rest) = bytes.split_at_checked(length.next_multiple_of(4))?;
    value[length..]
        .iter()
        .all(|&byte| byte == 0)
        .then_some(rest)
}

fn skip_arguments<'a>(tags: &str, mut bytes: &'a [u8]) -> Option<&'a [u8]> {
    for tag in tags.bytes() {
        bytes = match tag {
            b'i' | b'f' | b'm' => bytes.get(4..)?,
            b's' => string(bytes)?.1,
            b'b' => {
                let (length, rest) = length_prefix(bytes)?;
                skip_padded(rest, length)?
            }
            b'T' | b'F' | b'N' => bytes,
            _ => return None,
        };
    }
    Some(bytes)
}
