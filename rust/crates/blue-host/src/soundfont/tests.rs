use super::*;
use std::io::Cursor;

fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut result = kind.to_vec();
    result.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
    result.extend_from_slice(data);
    if !data.len().is_multiple_of(2) {
        result.push(0);
    }
    result
}

fn form(kind: &[u8; 4], form_type: &[u8; 4], chunks: &[Vec<u8>]) -> Vec<u8> {
    let mut data = form_type.to_vec();
    for item in chunks {
        data.extend_from_slice(item);
    }
    chunk(kind, &data)
}

fn bank(tables: &[Vec<u8>]) -> Vec<u8> {
    form(
        b"RIFF",
        b"sfbk",
        &[
            form(b"LIST", b"INFO", &[]),
            form(b"LIST", b"sdta", &[chunk(b"smpl", &[0; 64])]),
            chunk(b"JUNK", &[0; 3]),
            form(b"LIST", b"pdta", tables),
        ],
    )
}

fn header<const SIZE: usize>(name: &[u8]) -> [u8; SIZE] {
    let mut record = [0; SIZE];
    record[..name.len()].copy_from_slice(name);
    record
}

fn preset(name: &[u8], bank: u16, program: u16) -> [u8; PRESET_HEADER_SIZE] {
    let mut record = header(name);
    record[20..22].copy_from_slice(&program.to_le_bytes());
    record[22..24].copy_from_slice(&bank.to_le_bytes());
    record
}

fn unpack(bytes: &[u8]) -> Result<SoundFontInfo, InspectError> {
    read_metadata(&mut Cursor::new(bytes), bytes.len() as u64)
}

#[test]
fn displays_instrument_file_order_and_csound_preset_order_without_terminal_records() {
    let bytes = bank(&[
        chunk(
            b"phdr",
            &[
                preset(b"Choir", 3, 89),
                preset(b"Kit", 128, 0),
                preset(b"Piano", 0, 7),
                preset(b"Same slots", 0, 7),
                [0; PRESET_HEADER_SIZE],
            ]
            .concat(),
        ),
        chunk(
            b"inst",
            &[
                header::<INSTRUMENT_HEADER_SIZE>(b"Zebra"),
                header(b" Piano  "),
                header(b"01234567890123456789"),
                header(b"EOI"),
            ]
            .concat(),
        ),
    ]);
    let info = unpack(&bytes).unwrap();
    assert_eq!(
        info.instruments
            .iter()
            .map(|i| (i.number, i.name.as_str()))
            .collect::<Vec<_>>(),
        [(0, "Zebra"), (1, "Piano"), (2, "01234567890123456789")]
    );
    assert_eq!(
        info.presets
            .iter()
            .map(|p| (p.number, p.name.as_str(), p.bank, p.program))
            .collect::<Vec<_>>(),
        [
            (0, "Piano", 0, 7),
            (1, "Same slots", 0, 7),
            (2, "Choir", 3, 89),
            (3, "Kit", 128, 0)
        ]
    );
}

#[test]
fn rejects_missing_misaligned_duplicate_and_out_of_bounds_metadata() {
    let inst = chunk(b"inst", &[0; INSTRUMENT_HEADER_SIZE]);
    let phdr = chunk(b"phdr", &[0; PRESET_HEADER_SIZE]);
    let valid = bank(&[inst.clone(), phdr.clone()]);
    for length in 0..valid.len() {
        assert!(unpack(&valid[..length]).is_err(), "length {length}");
    }
    for (tables, expected) in [
        (vec![inst.clone()], "missing phdr"),
        (vec![phdr.clone()], "missing inst"),
        (
            vec![inst.clone(), phdr.clone(), inst.clone()],
            "duplicate metadata",
        ),
        (
            vec![inst.clone(), chunk(b"phdr", &[0; PRESET_HEADER_SIZE + 1])],
            "invalid phdr",
        ),
        (vec![phdr, chunk(b"inst", &[])], "invalid inst"),
    ] {
        let error = unpack(&bank(&tables)).unwrap_err();
        assert!(error.to_string().contains(expected), "{error}");
    }
    let mut forged = valid.clone();
    forged[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(matches!(unpack(&forged), Err(InspectError::Format(_))));
    let mut forged = valid;
    forged[8..12].copy_from_slice(b"WAVE");
    assert!(matches!(unpack(&forged), Err(InspectError::Format(_))));
}

#[test]
fn rejects_metadata_limits_before_allocating_entries() {
    let data = bank(&[
        chunk(b"inst", &[0; INSTRUMENT_HEADER_SIZE]),
        chunk(
            b"phdr",
            &vec![0; (MAX_HEADER_RECORDS + 1) * PRESET_HEADER_SIZE],
        ),
    ]);
    assert!(
        unpack(&data)
            .unwrap_err()
            .to_string()
            .contains("invalid phdr")
    );
    let mut junk = vec![chunk(b"JUNK", &[]); MAX_CHUNKS_PER_LIST];
    junk.push(chunk(b"inst", &[0; INSTRUMENT_HEADER_SIZE]));
    let error = unpack(&bank(&junk)).unwrap_err().to_string();
    assert!(error.contains("too many RIFF chunks"), "{error}");
}

#[test]
fn skips_a_gibibyte_of_sample_data_by_offset() {
    // Tail-only sample extent is not present in the cursor. Reading any
    // sample payload therefore fails, even though metadata inspection succeeds.
    let mut bytes = form(
        b"RIFF",
        b"sfbk",
        &[
            form(b"LIST", b"INFO", &[]),
            form(
                b"LIST",
                b"pdta",
                &[
                    chunk(b"inst", &[0; INSTRUMENT_HEADER_SIZE]),
                    chunk(b"phdr", &[0; PRESET_HEADER_SIZE]),
                ],
            ),
        ],
    );
    const SAMPLE_BYTES: u32 = 1 << 30;
    bytes.extend_from_slice(b"LIST");
    bytes.extend_from_slice(&(SAMPLE_BYTES + 12).to_le_bytes());
    bytes.extend_from_slice(b"sdtasmpl");
    bytes.extend_from_slice(&SAMPLE_BYTES.to_le_bytes());
    let file_size = bytes.len() as u32 + SAMPLE_BYTES;
    bytes[4..8].copy_from_slice(&(file_size - 8).to_le_bytes());
    let info = read_metadata(&mut Cursor::new(bytes), u64::from(file_size)).unwrap();
    assert!(info.instruments.is_empty());
    assert!(info.presets.is_empty());
}

#[test]
fn accepts_sf2_extensions_case_insensitively_and_only_opens_files() {
    assert!(is_soundfont_path(Path::new("Test $Bank.SF2")));
    assert!(matches!(
        inspect(Path::new("bank.sf3")),
        Err(InspectError::Extension)
    ));
    let path = std::env::temp_dir().join(format!("blue-soundfont-dir-{}.sf2", std::process::id()));
    std::fs::create_dir(&path).unwrap();
    let result = inspect(&path);
    std::fs::remove_dir(&path).unwrap();
    assert!(matches!(result, Err(InspectError::NotFile)));
}
