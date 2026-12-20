use super::*;
use blue_data::project::ProjectDocument;

fn smf(format: u16, division: u16, tracks: &[&[u8]]) -> Vec<u8> {
    let mut file = b"MThd\0\0\0\x06".to_vec();
    file.extend(format.to_be_bytes());
    file.extend((tracks.len() as u16).to_be_bytes());
    file.extend(division.to_be_bytes());
    for track in tracks {
        file.extend(b"MTrk");
        file.extend((track.len() as u32).to_be_bytes());
        file.extend(*track);
    }
    file
}

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "MIDI Import", "midi-import-test");
    assert!(report.ok, "{:?}", report.diagnostics);
    doc
}

#[test]
fn oversized_tempo_maps_are_rejected_before_project_expansion() {
    let mut events = [1, 0xff, 0x51, 3, 7, 0xa1, 0x20].repeat(MAX_TEMPOS);
    events.extend([0, 0xff, 0x2f, 0]);
    let error = convert(&smf(0, 96, &[&events])).unwrap_err();
    assert!(error.contains("tempo changes"), "{error}");
}

#[test]
fn format_one_imports_channels_fifo_timing_and_tempo_into_reopenable_score() {
    // 100 BPM at beat zero, overwritten at beat 1 by the later track.
    let tempo = b"\0\xff\x51\x03\x09\x27\xc0\x60\xff\x51\x03\x06\x1a\x80\0\xff\x2f\0";
    let track = [
        0x30, 0x91, 60, 80, // beat 0.5, channel 2
        0x18, 60, 90, // running-status overlap at beat 0.75
        0, 0x90, 65, 100, // channel 1 in the same track
        0x18, 0x91, 60, 0, // first note ends at beat 1
        0, 0xff, 0x51, 3, 0x0b, 0x71, 0xb0, // 80 BPM
        0x30, 0x81, 60, 45, // second note ends at beat 1.5
        0, 99, 45, // unmatched note-off via running status
        0x30, 0xff, 0x2f, 0, // close channel 1's note at beat 2
    ];
    let imported = convert(&smf(1, 96, &[tempo, &track])).unwrap();
    assert_eq!(imported.stream_count, 2);
    assert_eq!(imported.note_count, 3);
    assert_eq!(imported.unmatched_note_offs, 1);
    assert_eq!(imported.closed_note_ons, 1);

    let document = load(&imported.xml);
    let before = document.to_csd().unwrap();
    assert!(before.contains("i1\t0.5\t0.5\t60\t80"), "{before}");
    assert!(before.contains("i1\t0.75\t0.75\t60\t90"), "{before}");
    assert!(before.contains("i1\t0.75\t1.25\t65\t100"), "{before}");

    let reopened = load(&document.project().unwrap().save_xml());
    assert_eq!(reopened.to_csd().unwrap(), before);
    let [group] = reopened.keyed_score_timeline().try_into().unwrap();
    assert_eq!(group.name, "MIDI Import");
    assert_eq!(group.kind, "tracks");
    assert_eq!(group.layers[0].name, "Track 1 Ch 2");
    assert_eq!(group.layers[0].objects[0].duration_beats, 1.5);
    assert_eq!(group.layers[1].name, "Track 1 Ch 1");
    assert_eq!(group.layers[1].objects[0].duration_beats, 2.);
    let timing = reopened.score_timing().unwrap();
    assert!(timing.tempo_enabled);
    let [initial, changed] = timing.tempo_points.try_into().unwrap();
    assert_eq!((initial.beat, initial.bpm), (0., 100.));
    assert_eq!((changed.beat, changed.bpm), (1., 80.));
}

#[test]
fn format_zero_supports_multi_byte_delta_and_default_tempo() {
    let track = b"\0\xc0\x03\0\x90\x45\x7f\x83\x60\x80\x45\0\0\xff\x2f\0";
    let imported = convert(&smf(0, 480, &[track])).unwrap();
    let document = load(&imported.xml);
    assert_eq!(document.score_timing().unwrap().tempo_points[0].bpm, 120.);
    assert!(
        document
            .project()
            .unwrap()
            .save_xml()
            .contains("i1 0.0 1.0 69 127")
    );
}

#[test]
fn invalid_headers_chunks_events_and_unusable_tracks_fail() {
    let end = b"\0\xff\x2f\0";
    for (bytes, expected) in [
        (smf(2, 96, &[end]), "format 2"),
        (smf(0, 0, &[end]), "PPQ"),
        (smf(0, 0xe728, &[end]), "PPQ"),
        (smf(0, 96, &[end, end]), "track count"),
        (smf(1, 96, &[]), "track count"),
        (smf(1, 96, &[end]), "importable notes"),
        (smf(0, 96, &[b"\0\x3c\x50"]), "running status"),
        (smf(0, 96, &[b"\0\x90\x3c\xff"]), "data byte"),
        (smf(0, 96, &[b"\0\xff\x51\x03\0\0\0"]), "tempo"),
        (smf(0, 96, &[b"\x81\x80\x80\x80\0"]), "four bytes"),
        (smf(0, 96, &[b"\0\xff\x2f\0\xff"]), "end-of-track"),
        (smf(0, 96, &[b"\0\x90\x3c\x50"]), "Truncated"),
        (smf(0, 96, &[end])[..24].to_vec(), "Truncated"),
        ([smf(0, 96, &[end]), vec![0]].concat(), "declared tracks"),
    ] {
        let error = convert(&bytes).unwrap_err();
        assert!(error.contains(expected), "{error}, expected {expected}");
    }
}
