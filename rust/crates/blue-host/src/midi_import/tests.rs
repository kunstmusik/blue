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

fn convert(bytes: &[u8]) -> Result<MidiImport, String> {
    let preview = parse(bytes, "test.mid".into())?;
    preview.build(&preview.default_settings(), MidiImportLayerGroup::Track)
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

#[test]
fn unmatched_offs_do_not_create_importable_layers() {
    let off = b"\0\x80\x3c\0\0\xff\x2f\0";
    assert!(
        convert(&smf(0, 96, &[off]))
            .unwrap_err()
            .contains("importable notes")
    );
    let notes = b"\0\x90\x40\x7f\x60\x80\x40\0\0\xff\x2f\0";
    let preview = parse(&smf(1, 96, &[off, notes]), "notes.mid".into()).unwrap();
    let mut rows = preview.default_settings();
    assert!(!rows[0].selected);
    assert_eq!(
        preview
            .build(&rows, MidiImportLayerGroup::Track)
            .unwrap()
            .unmatched_note_offs,
        1
    );
    rows[0].selected = true;
    assert!(
        preview
            .build(&rows, MidiImportLayerGroup::Track)
            .unwrap_err()
            .contains("no importable notes")
    );
}

fn mapped_preview() -> MidiImportPreview {
    let track = [
        0, 0xff, 3, 4, b'P', b'i', b'&', b'o', // user-authored track label
        48, 0x91, 69, 90, // channel 2 at beat 0.5
        24, 0x90, 60, 100, // channel 1 at beat 0.75
        24, 0x81, 69, 0, // channel 2 ends at beat 1
        48, 0x80, 60, 0, // channel 1 ends at beat 1.5
        12, 0xff, 0x2f, 0, // track ends at beat 1.625
    ];
    let excluded = b"\0\x92\x40\x7f\x60\x82\x40\0\0\xff\x2f\0";
    parse(&smf(1, 96, &[&track, excluded]), "demo.mid".into()).unwrap()
}

#[test]
fn maps_multiple_selected_streams_and_trim_without_moving_the_notes_in_either_group() {
    let preview = mapped_preview();
    assert_eq!(preview.file_name(), "demo.mid");
    assert_eq!((preview.format(), preview.ticks_per_beat()), (1, 96));
    let [first, second, excluded] = preview.streams() else {
        panic!("expected three streams")
    };
    assert_eq!(first.track_name.as_deref(), Some("Pi&o"));
    assert_eq!(
        (
            &*first.stream_key,
            first.channel,
            first.first_beat,
            first.last_beat
        ),
        ("0:1", 1, 0.5, 1.625)
    );
    assert_eq!(
        (
            &*second.stream_key,
            second.channel,
            second.first_beat,
            second.last_beat
        ),
        ("0:0", 0, 0.75, 1.625)
    );
    assert_eq!(
        (
            &*excluded.stream_key,
            excluded.track_index,
            excluded.note_count
        ),
        ("1:2", 1, 1)
    );

    let mut mappings = preview.default_settings();
    mappings[0].instrument_id = "  12  ".into();
    mappings[0].trim_time = true;
    mappings[1].instrument_id = "27".into();
    mappings[1].note_template = "i<INSTR_ID> <START> <DUR> <KEY_PCH> <KEY_CPS>".into();
    mappings[2].selected = false;
    mappings[2].instrument_id.clear();
    mappings.reverse();
    for (group, kind) in [
        (MidiImportLayerGroup::Track, "tracks"),
        (MidiImportLayerGroup::SoundObject, "poly"),
    ] {
        let imported = preview.build(&mappings, group).unwrap();
        assert_eq!((imported.stream_count, imported.note_count), (2, 2));
        assert!(imported.xml.contains("<score>i12 0.0 0.5 69 90</score>"));
        // 60 = 8.00 PCH at C4.
        assert!(
            imported
                .xml
                .contains("<score>i27 0.75 0.75 8.00 261.6255653005986</score>")
        );
        if group == MidiImportLayerGroup::SoundObject {
            assert!(imported.xml.contains(
                "<subjectiveDuration type=\"BEATS\"><csoundBeats>1.5</csoundBeats></subjectiveDuration><soundLayer"
            ));
        }
        let document = load(&imported.xml);
        let [group] = document.keyed_score_timeline().try_into().unwrap();
        assert_eq!((group.name.as_str(), group.kind), ("MIDI Import", kind));
        let [trimmed, untrimmed] = group.layers.as_slice() else {
            panic!("expected two layers")
        };
        assert_eq!(trimmed.name, "Track 0 Ch 2");
        assert_eq!(untrimmed.name, "Track 0 Ch 1");
        let first = &trimmed.objects[0];
        let second = &untrimmed.objects[0];
        assert_eq!((first.start_beat, first.duration_beats), (0.5, 0.5));
        assert_eq!((second.start_beat, second.duration_beats), (0., 1.5));
        let csd = document.to_csd().unwrap();
        assert!(csd.contains("i12\t0.5\t0.5\t69\t90"), "{csd}");
        assert!(csd.contains("i27\t0.75\t0.75\t8.00\t261.625"), "{csd}");
        let reopened = load(&document.project().unwrap().save_xml());
        assert_eq!(reopened.to_csd().unwrap(), csd);
    }
}

#[test]
fn validates_every_stream_key_and_only_the_selected_fields_before_conversion() {
    let preview = mapped_preview();
    let mut mappings = preview.default_settings();
    let err = |mappings: &[MidiImportSettings]| {
        preview
            .build(mappings, MidiImportLayerGroup::Track)
            .unwrap_err()
    };
    assert!(err(&mappings[..2]).contains("do not match"));
    mappings[2].stream_key = mappings[0].stream_key.clone();
    assert!(err(&mappings).contains("more than once"));
    mappings[2].stream_key = "77:15".into();
    assert!(err(&mappings).contains("do not match"));
    mappings = preview.default_settings();
    for zero in ["0", " 0.0 ", "-0", "0x00", "0b0", "0o0"] {
        mappings[0].instrument_id = zero.into();
        assert!(err(&mappings).contains("must not be zero"));
    }
    mappings[0].instrument_id = " \t".into();
    assert!(err(&mappings).contains("Instrument ID is required"));
    mappings[0].instrument_id = format!("{}a", " ".repeat(256));
    assert!(err(&mappings).contains("at most 256 bytes"));
    mappings[0].instrument_id = "1".into();
    mappings[0].note_template = " ".into();
    assert!(err(&mappings).contains("Note template is required"));
    mappings[0].note_template = "i<INSTR_ID> 0 1\0".into();
    assert!(err(&mappings).contains("valid text"));
    mappings[0].note_template = format!("{}x", " ".repeat(4096));
    assert!(err(&mappings).contains("at most 4096 bytes"));
    for mapping in &mut mappings {
        mapping.selected = false;
    }
    assert!(err(&mappings).contains("Select at least one"));
    mappings[1].selected = true;
    assert_eq!(
        preview
            .build(&mappings, MidiImportLayerGroup::Track)
            .unwrap()
            .note_count,
        1
    );
}

#[test]
fn expands_every_placeholder_once_and_escapes_element_text() {
    let bytes = smf(0, 96, &[b"\0\x90\x45\x7f\x60\x80\x45\0\0\xff\x2f\0"]);
    let preview = parse(&bytes, "template.mid".into()).unwrap();
    let mut mappings = preview.default_settings();
    mappings[0].instrument_id = "\"A<&<DUR>\"".into();
    mappings[0].note_template = format!(
        "i{} ; & <literal> ]]>\r\n; trailing",
        NOTE_PLACEHOLDERS.join(" ")
    );
    let imported = preview
        .build(&mappings, MidiImportLayerGroup::Track)
        .unwrap();
    assert!(
        imported.xml.contains(
            "i\"A&lt;&amp;&lt;DUR&gt;\" 0.0 1.0 69 8.09 8.75 440.0 127 32546.035593324712"
        )
    );
    assert!(
        imported
            .xml
            .contains("&amp; &lt;literal&gt; ]]&gt;&#13;\n; trailing")
    );
    let canonical = load(&imported.xml).project().unwrap().save_xml();
    assert!(canonical.contains("&lt;DUR&gt;"));
    assert!(canonical.contains("&lt;literal&gt;"));
}

#[test]
fn input_note_count_stream_count_and_escaped_output_are_bounded() {
    assert!(
        parse(&vec![0; MAX_FILE_BYTES as usize + 1], "large.mid".into())
            .unwrap_err()
            .contains("16 MiB")
    );
    let too_many_notes = [0, 0x90, 60, 127].repeat(MAX_NOTES + 1);
    assert!(
        parse(&smf(0, 96, &[&too_many_notes]), "notes.mid".into())
            .unwrap_err()
            .contains("250,000 notes")
    );

    let mut channel_events = Vec::new();
    for channel in 0..16 {
        channel_events.extend([0, 0x80 | channel, 60, 0]);
    }
    channel_events.extend([0, 0xff, 0x2f, 0]);
    let tracks = vec![channel_events.as_slice(); MAX_STREAMS / 16 + 1];
    assert!(
        parse(&smf(1, 96, &tracks), "streams.mid".into())
            .unwrap_err()
            .contains("Too many MIDI track")
    );

    let mut events = [0, 0x90, 60, 127, 1, 0x80, 60, 0].repeat(900);
    events.extend([0, 0xff, 0x2f, 0]);
    let preview = parse(&smf(0, 96, &[&events]), "expansion.mid".into()).unwrap();
    let mut settings = preview.default_settings();
    settings[0].note_template = "&".repeat(4096);
    assert!(
        preview
            .build(&settings, MidiImportLayerGroup::Track)
            .unwrap_err()
            .contains("expanded MIDI project")
    );
    assert_eq!(
        preview
            .build(&preview.default_settings(), MidiImportLayerGroup::Track)
            .unwrap()
            .note_count,
        900
    );
}

#[test]
fn file_preview_is_retained_after_the_source_is_replaced() {
    use std::{
        fs::{self, OpenOptions},
        io::Write as _,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };
    struct Source(PathBuf);
    impl Drop for Source {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path =
        std::env::temp_dir().join(format!("blue-midi-test-{}-{nonce}.mid", std::process::id()));
    let bytes = smf(0, 96, &[b"\0\x90\x45\x7f\x60\x80\x45\0\0\xff\x2f\0"]);
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&path)
        .unwrap();
    let source = Source(path);
    file.write_all(&bytes).unwrap();
    drop(file);
    let preview = preview_file(&source.0).unwrap();
    assert_eq!(fs::read(&source.0).unwrap(), bytes);
    fs::write(&source.0, b"replacement").unwrap();
    assert!(preview_file(&source.0).is_err());
    assert!(
        preview
            .build(&preview.default_settings(), MidiImportLayerGroup::Track)
            .unwrap()
            .xml
            .contains("i1 0.0 1.0 69 127")
    );
}
