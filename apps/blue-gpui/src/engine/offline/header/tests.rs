use super::*;
use std::fs;

fn check(bytes: &[u8], expected: Option<(Container, Option<SampleFormat>)>) -> bool {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("render");
    fs::write(&path, bytes).unwrap();
    let expected = expected.map(|(container, sample)| Format { container, sample });
    validate(&File::open(&path).unwrap(), &path, expected).is_ok()
}

fn chunk(id: &[u8], size: [u8; 4], body: &[u8]) -> Vec<u8> {
    [id, &size, body, &[0][..body.len() % 2]].concat()
}

fn wave_format(tag: u16, bits: u16) -> Vec<u8> {
    let mut format = Vec::new();
    for field in [tag, 1] {
        format.extend(field.to_le_bytes());
    }
    format.extend(44_100_u32.to_le_bytes());
    format.extend((44_100_u32 * u32::from(bits / 8)).to_le_bytes());
    for field in [bits / 8, bits] {
        format.extend(field.to_le_bytes());
    }
    format
}

fn wave(format: &[u8], audio: &[u8]) -> Vec<u8> {
    let body = [
        b"WAVE".to_vec(),
        chunk(b"fmt ", (format.len() as u32).to_le_bytes(), format),
        chunk(b"data", (audio.len() as u32).to_le_bytes(), audio),
    ]
    .concat();
    chunk(b"RIFF", (body.len() as u32).to_le_bytes(), &body)
}

fn extensible(tag: u16, bits: u16) -> Vec<u8> {
    let mut format = wave_format(0xfffe, bits);
    format.extend([22, 0]);
    format.extend([0; 6]);
    format.extend(tag.to_le_bytes());
    format.extend([0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]);
    format
}

fn aiff(kind: Option<&[u8; 4]>, bits: u16, frames: u32) -> Vec<u8> {
    let mut comm = [&1_u16.to_be_bytes()[..], &frames.to_be_bytes()].concat();
    comm.extend(bits.to_be_bytes());
    comm.extend([0x40, 0x0e, 0xac, 0x44, 0, 0, 0, 0, 0, 0]);
    if let Some(kind) = kind {
        comm.extend(kind);
        comm.extend([0, 0]);
    }
    let body = [
        if kind.is_some() { b"AIFC" } else { b"AIFF" }.to_vec(),
        chunk(b"COMM", (comm.len() as u32).to_be_bytes(), &comm),
        chunk(
            b"SSND",
            (8 + u32::from(bits / 8)).to_be_bytes(),
            &[0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4][..8 + usize::from(bits / 8)],
        ),
    ]
    .concat();
    [
        b"FORM".as_slice(),
        &(body.len() as u32).to_be_bytes(),
        &body,
    ]
    .concat()
}

fn au(encoding: u32, size: u32) -> Vec<u8> {
    let mut bytes = b".snd".to_vec();
    for field in [24, size, encoding, 44_100, 1] {
        bytes.extend(u32::to_be_bytes(field));
    }
    bytes.extend([1; 4]);
    bytes
}

fn w64_chunk(id: &[u8], body: &[u8]) -> Vec<u8> {
    let size = 24 + body.len() as u64;
    let mut bytes = [id, W64_TAIL, &size.to_le_bytes(), body].concat();
    bytes.resize(bytes.len().next_multiple_of(8), 0);
    bytes
}

fn w64(audio: &[u8]) -> Vec<u8> {
    let chunks = [
        w64_chunk(b"fmt ", &wave_format(1, 16)),
        w64_chunk(b"data", audio),
    ]
    .concat();
    let size = 40 + chunks.len() as u64;
    [
        &W64_RIFF[..],
        &size.to_le_bytes(),
        b"wave",
        W64_TAIL,
        &chunks,
    ]
    .concat()
}

fn flac(total: u32) -> Vec<u8> {
    let mut bytes = [b"fLaC".as_slice(), &[0x80, 0, 0, 34], &[0; 10]].concat();
    let packed = (44_100_u64 << 44) | (15 << 36) | u64::from(total);
    bytes.extend(packed.to_be_bytes());
    bytes.extend([0; 16]);
    bytes.extend([0xff, 0xf8, 0, 0]);
    bytes
}

fn ogg_page(flags: u8, position: u64) -> Vec<u8> {
    let mut page = [b"OggS".as_slice(), &[0, flags], &position.to_le_bytes()].concat();
    page.extend([0; 12]);
    page.extend([1, 3, 9, 9, 9]);
    page
}

#[test]
fn each_container_rejects_empty_truncated_and_mismatched_files() {
    use Container::*;
    use SampleFormat::*;
    let short = Some(Short);
    let mut ircam = [&[0x64, 0xa3, 3, 0][..], &[0; 1020], &[1; 4]].concat();
    ircam[4..8].copy_from_slice(&44100_f32.to_le_bytes());
    ircam[8..12].copy_from_slice(&2_u32.to_le_bytes());
    ircam[12..16].copy_from_slice(&2_u32.to_le_bytes());
    assert!(!check(&ircam[..1026], Some((Ircam, short))));
    let ogg = [ogg_page(2, 0), ogg_page(4, 100)].concat();
    // Valid bytes, expected format, truncated length and a mismatched format.
    let cases = [
        (
            wave(&wave_format(1, 16), &[1; 4]),
            Wav,
            short,
            1,
            (Wav, Some(Float)),
        ),
        (
            wave(&extensible(1, 24), &[1; 6]),
            Wavex,
            Some(Bits24),
            1,
            (Wavex, short),
        ),
        (aiff(None, 24, 1), Aiff, Some(Bits24), 1, (Aiff, short)),
        (
            aiff(Some(b"fl32"), 32, 1),
            Aiff,
            Some(Float),
            1,
            (Aiff, Some(Alaw)),
        ),
        (au(3, 4), Au, short, 1, (Au, Some(Long))),
        (w64(&[1; 16]), W64, short, 9, (Wav, short)),
        (ircam, Ircam, short, 4, (Au, short)),
        (flac(100), Flac, short, 4, (Flac, Some(Bits24))),
        (ogg, Ogg, None, 1, (Flac, short)),
    ];
    for (bytes, container, sample, cut, (other, other_sample)) in cases {
        let name = container.label();
        assert!(check(&bytes, Some((container, sample))), "{name}");
        assert!(check(&bytes, None), "custom {name}");
        assert!(!check(&[], Some((container, sample))), "empty {name}");
        let truncated = &bytes[..bytes.len() - cut];
        assert!(
            !check(truncated, Some((container, sample))),
            "truncated {name}"
        );
        assert!(!check(&bytes, Some((other, other_sample))), "other {name}");
        // Hostile headers fail instead of panicking.
        for len in 1..bytes.len().min(64) {
            check(&bytes[..len], Some((container, sample)));
        }
        for at in 4..bytes.len().min(64) {
            let mut hostile = bytes.clone();
            hostile[at] = 0xff;
            check(&hostile, Some((container, sample)));
        }
    }
    let plain = wave(&wave_format(1, 16), &[1; 4]);
    assert!(!check(&plain, Some((Wavex, short))));
    // An odd final chunk without its pad byte is complete.
    let mut odd = wave(&wave_format(1, 8), &[1; 3]);
    odd.pop();
    let size = (odd.len() as u32 - 8).to_le_bytes();
    odd[4..8].copy_from_slice(&size);
    assert!(check(&odd, Some((Wav, Some(Uchar)))));
}

#[test]
fn headers_without_audio_are_incomplete() {
    use Container::*;
    for bytes in [
        wave(&wave_format(1, 16), &[]),
        aiff(None, 16, 0),
        au(3, 0),
        w64(&[]),
        flac(0),
        ogg_page(2, 0),
        [ogg_page(2, 0), ogg_page(0, 100)].concat(),
        [0x64, 0xa3, 2, 0].to_vec(),
    ] {
        assert!(!check(&bytes, None), "{:?}", &bytes[..4]);
    }
    assert!(check(&[1; 6], Some((Raw, Some(SampleFormat::Bits24)))));
    assert!(!check(&[1; 5], Some((Raw, Some(SampleFormat::Short)))));
    assert!(!check(&[], Some((Raw, Some(SampleFormat::Short)))));
    assert!(!check(b"anything else", None));
    assert!(!check(b"RIFF", None));
    assert!(!check(&wave(&wave_format(1, 24), &[1; 4]), None));
    assert!(!check(&aiff(None, 24, 2), None));
    let mut padded = aiff(None, 24, 1);
    padded[42..46].copy_from_slice(&12_u32.to_be_bytes());
    assert!(check(&padded, None));
    *padded.last_mut().unwrap() = 5;
    assert!(!check(&padded, None));
    assert!(!check(&[], None));
}

#[cfg(target_os = "macos")]
#[test]
fn sd2_needs_its_resource_fork() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("render.sd2");
    fs::write(&path, [1; 4]).unwrap();
    let expected = Some(Format {
        container: Container::Sd2,
        sample: Some(SampleFormat::Short),
    });
    let check = || validate(&File::open(&path).unwrap(), &path, expected);
    assert!(check().is_err());
    fs::write(path.join("..namedfork/rsrc"), b"header").unwrap();
    check().unwrap();
}

#[test]
fn wav_validates_rate_guid_and_exact_float_precision() {
    let mut bad = wave_format(1, 16);
    bad[8] ^= 1;
    assert!(!check(&wave(&bad, &[1, 2]), None));
    let mut guid = extensible(1, 16);
    guid[39] ^= 1;
    assert!(!check(&wave(&guid, &[1, 2]), None));
    let double = wave(&wave_format(3, 64), &[1; 8]);
    assert!(check(
        &double,
        Some((Container::Wav, Some(SampleFormat::Double)))
    ));
    assert!(!check(
        &double,
        Some((Container::Wav, Some(SampleFormat::Float)))
    ));
}
