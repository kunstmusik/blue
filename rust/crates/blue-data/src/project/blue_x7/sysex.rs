//! Yamaha DX7 frame and packed voice layout, following the MIT TypeScript
//! decoder at 09d6598da. A decoded voice must fit the persisted BlueX7 domains.
use super::{Control, default_controls};
use serde::Serialize;
use std::fmt::{self, Display, Formatter};

const SINGLE_SIZE: usize = 163;
const BANK_SIZE: usize = 4104;
const BANK_VOICES: usize = 32;
const PACKED_VOICE_SIZE: usize = 128;
const NAME_SIZE: usize = 10;
const VOICE_SIZE: usize = 145;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum BlueX7SysexPreview {
    Single { name: String },
    Bank { names: Vec<String> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum BlueX7SysexError {
    Size { actual: usize },
    Framing,
    Manufacturer { actual: u8 },
    Device { actual: u8 },
    Header { bank: bool },
    Payload { index: usize, actual: u8 },
    Checksum { expected: u8, actual: u8 },
    Slot { slot: Option<u8>, bank: bool },
    Control { index: usize, actual: i64 },
}

impl Display for BlueX7SysexError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Size { actual } => write!(
                f,
                "Expected {SINGLE_SIZE} bytes for single or {BANK_SIZE} bytes for bank SysEx, got {actual} bytes"
            ),
            Self::Framing => {
                f.write_str("Invalid SysEx framing: payload must start with F0 and end with F7")
            }
            Self::Manufacturer { actual } => write!(
                f,
                "Expected Yamaha manufacturer byte 0x43, got 0x{actual:x}"
            ),
            Self::Device { actual } => write!(f, "Invalid device/channel byte 0x{actual:x}"),
            Self::Header { bank: true } => f.write_str(
                "Invalid bank SysEx header: expected format 9, count 32, reserved byte 0",
            ),
            Self::Header { bank: false } => f.write_str(
                "Invalid single SysEx header: expected format 0, count 1, reserved byte 0",
            ),
            Self::Payload { index, actual } => {
                write!(f, "SysEx payload byte {index} is not 7-bit: {actual}")
            }
            Self::Checksum { expected, actual } => write!(
                f,
                "Invalid SysEx checksum: expected {expected}, got {actual}"
            ),
            Self::Slot {
                slot: Some(slot),
                bank: true,
            } => write!(f, "Invalid bank slot index {slot}, must be 0..31"),
            Self::Slot {
                slot: None,
                bank: true,
            } => f.write_str("Select a DX7 bank slot from 0..31"),
            Self::Slot { bank: false, .. } => {
                f.write_str("A single DX7 voice does not take a bank slot")
            }
            Self::Control { index, actual } => {
                let controls = default_controls();
                if let Some(control) = controls.get(index) {
                    write!(
                        f,
                        "Invalid DX7 voice data: {} must be in range {}..{}, got {actual}",
                        control.key, control.min, control.max
                    )
                } else {
                    write!(f, "Invalid DX7 voice data for control {index}: {actual}")
                }
            }
        }
    }
}

impl std::error::Error for BlueX7SysexError {}

enum Frame<'a> {
    Single(&'a [u8]),
    Bank(&'a [u8]),
}

impl<'a> Frame<'a> {
    fn read(bytes: &'a [u8]) -> Result<Self, BlueX7SysexError> {
        use BlueX7SysexError as Error;
        let bank = match bytes.len() {
            SINGLE_SIZE => false,
            BANK_SIZE => true,
            actual => return Err(Error::Size { actual }),
        };
        if bytes[0] != 0xf0 || bytes[bytes.len() - 1] != 0xf7 {
            return Err(Error::Framing);
        }
        if bytes[1] != 0x43 {
            return Err(Error::Manufacturer { actual: bytes[1] });
        }
        if bytes[2] & 0xf0 != 0 {
            return Err(Error::Device { actual: bytes[2] });
        }
        let header = if bank { [9, 32, 0] } else { [0, 1, 0] };
        if bytes[3..6] != header {
            return Err(Error::Header { bank });
        }
        let payload = &bytes[6..bytes.len() - 2];
        if let Some((index, &actual)) = payload.iter().enumerate().find(|&(_, byte)| *byte > 127) {
            return Err(Error::Payload {
                index: index + 6,
                actual,
            });
        }
        let sum = payload.iter().copied().fold(0u8, u8::wrapping_add);
        let expected = sum.wrapping_neg() & 127;
        let actual = bytes[bytes.len() - 2];
        if expected != actual {
            return Err(Error::Checksum { expected, actual });
        }
        Ok(if bank {
            Self::Bank(payload)
        } else {
            Self::Single(payload)
        })
    }
}

fn voice_name(bytes: &[u8]) -> String {
    bytes[bytes.len() - NAME_SIZE..]
        .iter()
        .map(|&byte| {
            if (32..=126).contains(&byte) {
                char::from(byte)
            } else {
                ' '
            }
        })
        .collect()
}

fn controls(bytes: &[u8]) -> Result<Vec<Control>, BlueX7SysexError> {
    let mut controls = default_controls();
    for (index, control) in controls.iter_mut().enumerate() {
        if let Some(slot) = control.slot {
            let raw = i64::from(bytes[slot]);
            control.value = match slot {
                134 => raw + 1,
                20 | 41 | 62 | 83 | 104 | 125 => raw - 7,
                _ => raw,
            };
            if !(control.min..=control.max).contains(&control.value) {
                return Err(BlueX7SysexError::Control {
                    index,
                    actual: control.value,
                });
            }
        }
    }
    Ok(controls)
}

fn unpack_voice(packed: &[u8]) -> [u8; VOICE_SIZE] {
    let mut voice = [0; VOICE_SIZE];
    for (data, operator) in packed[..102]
        .as_chunks::<17>()
        .0
        .iter()
        .zip(voice[..126].as_chunks_mut::<21>().0)
    {
        operator[..11].copy_from_slice(&data[..11]);
        operator[11] = (data[11] >> 2) & 3; // Left curve.
        operator[12] = data[11] & 3; // Right curve.
        operator[13] = data[12] & 7; // Keyboard rate scaling.
        operator[14] = data[13] & 3; // Amplitude modulation sensitivity.
        // Electron and Java use this mask. Reject results outside the
        // persisted 0..7 domain instead of importing an unsavable voice.
        operator[15] = (data[13] & 0x38) >> 2;
        operator[16] = data[14]; // Output level.
        operator[17] = data[15] & 1; // Oscillator mode.
        operator[18] = (data[15] >> 1) & 31; // Coarse frequency.
        operator[19] = data[16]; // Fine frequency.
        operator[20] = (data[12] & 0x70) >> 3; // Historical Electron/Java detune mask.
    }
    voice[126..135].copy_from_slice(&packed[102..111]); // Pitch envelope and algorithm.
    voice[135] = packed[111] & 7; // Feedback.
    voice[136] = (packed[111] >> 3) & 1; // Oscillator key sync.
    voice[137..141].copy_from_slice(&packed[112..116]); // LFO speed, delay and depths.
    voice[141] = packed[116] & 1; // LFO key sync.
    voice[142] = (packed[116] >> 1) & 7; // LFO waveform.
    voice[143] = (packed[116] >> 4) & 7; // Pitch modulation sensitivity.
    voice[144] = packed[117]; // Transpose.
    voice
}

/// Inspect detached bytes for the import prompt without editing a project.
/// For a bank, the selected voice is decoded and checked when applied.
pub fn inspect_blue_x7_sysex(bytes: &[u8]) -> Result<BlueX7SysexPreview, BlueX7SysexError> {
    Ok(match Frame::read(bytes)? {
        Frame::Single(payload) => {
            controls(payload)?;
            BlueX7SysexPreview::Single {
                name: voice_name(payload),
            }
        }
        Frame::Bank(payload) => BlueX7SysexPreview::Bank {
            names: payload
                .as_chunks::<PACKED_VOICE_SIZE>()
                .0
                .iter()
                .map(|patch| voice_name(patch))
                .collect(),
        },
    })
}

pub(super) fn decode(bytes: &[u8], slot: Option<u8>) -> Result<Vec<Control>, BlueX7SysexError> {
    match (Frame::read(bytes)?, slot) {
        (Frame::Single(payload), None) => controls(payload),
        (Frame::Bank(payload), Some(slot)) if usize::from(slot) < BANK_VOICES => {
            let offset = usize::from(slot) * PACKED_VOICE_SIZE;
            controls(&unpack_voice(&payload[offset..offset + PACKED_VOICE_SIZE]))
        }
        (frame, slot) => Err(BlueX7SysexError::Slot {
            slot,
            bank: matches!(frame, Frame::Bank(_)),
        }),
    }
}
