pub fn stereo_take() -> Vec<u8> {
    const RATE: u32 = 48000;
    let mut bytes = b"RIFF".to_vec();
    bytes.extend((RATE * 4 + 36).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(RATE.to_le_bytes());
    bytes.extend((RATE * 4).to_le_bytes());
    bytes.extend(4u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((RATE * 4).to_le_bytes());
    for frame in 0..RATE {
        let (left, right): (i16, i16) = if (12000..36000).contains(&frame) {
            (4096, -8192)
        } else {
            (-16384, 8192)
        };
        bytes.extend(left.to_le_bytes());
        bytes.extend(right.to_le_bytes());
    }
    bytes
}
