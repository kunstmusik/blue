use super::*;
use std::io::Cursor;

fn stereo(frames: u32) -> Vec<u8> {
    let layout = FloatWave::new(2, 48_000, u64::from(frames), 64).unwrap();
    let mut bytes = layout.header();
    for frame in 0..frames {
        let sample = f64::from(frame) * 0.03125;
        bytes.extend_from_slice(&sample.to_le_bytes());
        bytes.extend_from_slice(&(-sample).to_le_bytes());
    }
    bytes
}

fn read(wave: &FloatWave, bytes: &[u8]) -> Result<Recording, EngineError> {
    wave.read(Cursor::new(bytes), bytes.len() as u64, &mut || Ok(()))
}

#[test]
fn keeps_exact_frames_and_signed_double_samples_from_a_complete_final_block() {
    let layout = FloatWave::new(2, 48_000, 65, 64).unwrap();
    let rendered = stereo(128);
    let recording = read(&layout, &rendered).unwrap();
    assert_eq!(recording.bytes, stereo(65));
    assert_eq!(
        &recording.bytes[WAVE_HEADER_BYTES as usize..],
        &rendered[56..56 + 65 * 16]
    );
}

#[test]
fn rejects_truncated_or_overlong_invalid_or_nonfinite_worker_output() {
    let layout = FloatWave::new(2, 48_000, 65, 64).unwrap();
    for invalid in [stereo(64), stereo(127), stereo(129)] {
        assert!(matches!(
            read(&layout, &invalid),
            Err(EngineError::Performance(_))
        ));
    }

    let wave = stereo(65);
    assert!(read(&layout, &wave[..wave.len() - 1]).is_err());
    assert!(read(&FloatWave::new(2, 44_100, 65, 64).unwrap(), &wave).is_err());
    assert!(read(&FloatWave::new(1, 48_000, 65, 64).unwrap(), &wave).is_err());
    let mut trailing = wave.clone();
    trailing.push(0);
    assert!(read(&layout, &trailing).is_err());

    let mut wrong_format = wave.clone();
    wrong_format[20] = 1;
    assert!(read(&layout, &wrong_format).is_err());
    let mut nonfinite = wave;
    nonfinite[56..64].copy_from_slice(&f64::NAN.to_le_bytes());
    assert!(read(&layout, &nonfinite).is_err());
}

#[test]
fn cancelled_read_does_not_return_a_partial_recording() {
    let layout = FloatWave::new(2, 48_000, 8192, 64).unwrap();
    let wave = stereo(8192);
    let mut checks = 0;
    assert!(matches!(
        layout.read(Cursor::new(&wave), wave.len() as u64, &mut || {
            checks += 1;
            if checks == 3 {
                Err(EngineError::Cancelled)
            } else {
                Ok(())
            }
        }),
        Err(EngineError::Cancelled)
    ));
    assert_eq!(checks, 3);
}

#[test]
fn abandoned_private_worker_files_are_removed() {
    let scratch = Scratch::new().unwrap();
    let path = scratch.path.clone();
    scratch
        .write(SOURCE, [b"test".as_slice()], &mut || Ok(()))
        .unwrap();
    assert!(path.join(SOURCE).is_file());
    drop(scratch);
    assert!(!path.exists());
}

#[test]
fn aliases_share_capture_but_each_is_verified_and_later_play_reads_new_bytes() {
    use super::super::{
        Budget, CompileError, HostReply, TrackMediaPreparationError, capture_source,
        observe_source, verify_preparation,
    };
    use std::{collections::BTreeMap, os::unix::fs::symlink};

    let scratch = Scratch::new().unwrap();
    let root = &scratch.path;
    let original = root.join(SOURCE);
    let alias = root.join(CSD);
    let replacement = root.join(OUTPUT);
    let wave = |sample: i16| {
        let mut bytes = Vec::from(b"RIFF".as_slice());
        bytes.extend_from_slice(&38_u32.to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&1_u16.to_le_bytes());
        bytes.extend_from_slice(&48_000_u32.to_le_bytes());
        bytes.extend_from_slice(&96_000_u32.to_le_bytes());
        bytes.extend_from_slice(&2_u16.to_le_bytes());
        bytes.extend_from_slice(&16_u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&2_u32.to_le_bytes());
        bytes.extend_from_slice(&sample.to_le_bytes());
        bytes
    };
    let initial = wave(2048);
    let changed_wave = wave(-2048);
    fs::write(&original, &initial).unwrap();
    fs::write(&replacement, &changed_wave).unwrap();
    symlink(&original, &alias).unwrap();
    let mut sources = BTreeMap::new();
    let mut budget = Budget::default();
    let search = crate::media::Search::new(&crate::Options {
        audio_root: Some(root.clone()),
        ..Default::default()
    })
    .unwrap();
    for name in [SOURCE, CSD] {
        observe_source(&search, name.into(), &mut sources, &mut budget, &mut || {
            Ok(())
        })
        .unwrap();
    }
    let first = sources.get(&original).unwrap().recording.clone();
    assert_eq!(first.bytes, initial);
    assert_eq!(sources.len(), 1);
    assert_eq!(budget.retained, initial.len() as u64);
    let unsupported =
        || TrackMediaPreparationError::Media(EngineError::UnsupportedCapability("test fallback"));
    assert!(matches!(
        verify_preparation(
            Err::<(), _>(unsupported()),
            Some(&search),
            &sources,
            &mut || Ok(())
        ),
        Err(TrackMediaPreparationError::Media(
            EngineError::UnsupportedCapability(_)
        ))
    ));

    fs::remove_file(&alias).unwrap();
    symlink(&replacement, &alias).unwrap();
    let ineligible = TrackMediaPreparationError::Ineligible(CompileError {
        path: "/blueData/score",
        message: "test fallback".into(),
    });
    assert!(matches!(
        verify_preparation(
            Err::<(), _>(ineligible),
            Some(&search),
            &sources,
            &mut || Ok(())
        ),
        Err(TrackMediaPreparationError::Media(
            EngineError::InvalidInput(_)
        ))
    ));
    fs::remove_file(&alias).unwrap();
    symlink(&original, &alias).unwrap();
    fs::rename(&replacement, &original).unwrap();
    // Even a successful render must not publish derivatives after replacement.
    assert!(matches!(
        verify_preparation(Ok(()), Some(&search), &sources, &mut || Ok(())),
        Err(TrackMediaPreparationError::Media(
            EngineError::InvalidInput(_)
        ))
    ));
    assert!(matches!(
        verify_preparation(
            Err::<(), _>(unsupported()),
            Some(&search),
            &sources,
            &mut || Ok(())
        ),
        Err(TrackMediaPreparationError::Media(
            EngineError::InvalidInput(_)
        ))
    ));
    assert_eq!(first.bytes, initial);

    let (next, _) = capture_source(&original, &mut Budget::default(), &mut || Ok(())).unwrap();
    assert!(matches!(
        next.reply,
        HostReply::Audio {
            frames: 1,
            sample_rate: 48_000,
            channels: 1,
            ..
        }
    ));
    assert_eq!(next.recording.bytes, changed_wave);
}

fn two_readers() -> (
    Vec<blue_data::project::PreparedTrackEvent>,
    super::super::Source,
) {
    use super::super::{HostReply, Source};
    use blue_data::project::ProjectDocument;
    use std::{collections::BTreeSet, sync::Arc};

    const EXCERPT: &str = include_str!("../../../../../../fixtures/scheduled-track-excerpt.blue");
    let clip = |name: &str, mode: &str, start: f64| {
        format!(
            r#"<audioClip><name>{name}</name><audioFile>source.wav</audioFile><numChannels>2</numChannels>
               <fileStart>0.125</fileStart><startTime>{start}</startTime><duration>0.8</duration>
               <audioTiming version="1" mode="{mode}" endSeconds="0.525" sourceBpm="120"/>
             </audioClip>"#
        )
    };
    let (head, rest) = EXCERPT.split_once("<tracks>").unwrap();
    let (_, tail) = rest.split_once("</tracks>").unwrap();
    let xml = format!(
        r#"{head}<tracks>
             <track name="Signal" uniqueId="media-track">{}{}</track>
           </tracks>{tail}"#,
        clip("Sync", "sync", 0.2),
        clip("Re-Pitch", "repitch", 0.4),
    )
    .replace(
        r#"<score trackLayerMuteSoloMode="audio">"#,
        r#"<score trackLayerMuteSoloMode="audio">
           <timeContext><tempoMap><enabled>true</enabled><tempoPoint beat="0" tempo="60"/></tempoMap></timeContext>"#,
    )
    .replace("<renderStartTime>1.25</renderStartTime>", "<renderStartTime>0</renderStartTime>")
    .replace("<renderEndTime>1.625</renderEndTime>", "<renderEndTime>1.6</renderEndTime>");
    let mut document = ProjectDocument::default();
    let loaded = document.load_xml(&xml, "scheduled-reader.blue", "scheduled-reader");
    assert!(loaded.ok, "{loaded:?}");
    let reply = HostReply::Audio {
        path: "/original.wav".into(),
        channels: 2,
        sample_rate: 48_000,
        frames: 48_000,
    };
    let score = document
        .prepare_track_score(&mut |_| Ok(reply.clone()))
        .unwrap();
    let source = Source {
        identity: super::super::open_source(
            &std::env::current_exe().unwrap().canonicalize().unwrap(),
            &mut || Ok(()),
        )
        .unwrap()
        .1,
        authored: BTreeSet::from(["source.wav".into()]),
        reply,
        recording: Arc::new(Recording { bytes: stereo(1) }),
    };
    assert_eq!(score.events.len(), 2);
    assert_ne!(score.events[0].media_id, score.events[1].media_id);
    (score.events, source)
}

#[test]
fn all_derived_bytes_are_reserved_before_any_render_worker_starts() {
    use super::super::{Budget, prepare_recordings};
    use std::collections::BTreeMap;

    let (mut events, source) = two_readers();
    for event in &mut events {
        event.stretch.as_mut().unwrap().output_frames = 82 * 48_000;
    }
    let originals = BTreeMap::from([(PathBuf::from(&events[0].path), source)]);
    let mut budget = Budget {
        retained: 10 * 1024 * 1024,
        ..Budget::default()
    };
    let scratch = Scratch::new().unwrap();
    let absent_engine = scratch.path.join("no-renderer");
    assert!(matches!(
        prepare_recordings(&events, &originals, Some((&absent_engine,None)), &mut budget, &mut || Ok(())),
        Err(EngineError::UnsupportedCapability(message)) if message.contains("128 MiB in total")
    ));
}

#[test]
fn native_staging_reserves_every_media_id_even_when_aliases_share_captured_bytes() {
    use super::super::{Budget, MAX_STAGED_BYTES, prepare_recordings};
    use std::{collections::BTreeMap, sync::Arc};

    let (mut events, mut source) = two_readers();
    for event in &mut events {
        event.stretch = None;
        event.frames = 1;
    }
    events[1].authored_path = "alias.wav".into();
    source.authored.insert("alias.wav".into());
    // Ancillary data consumes staging bytes without enlarging the decoded reader.
    const ANCILLARY: u32 = 32 * 1024;
    let mut wave = stereo(1);
    wave.extend_from_slice(b"JUNK");
    wave.extend_from_slice(&ANCILLARY.to_le_bytes());
    wave.resize(wave.len() + ANCILLARY as usize, 0);
    let riff_size = wave.len() as u32 - 8;
    wave[4..8].copy_from_slice(&riff_size.to_le_bytes());
    source.recording = Arc::new(Recording { bytes: wave });
    let bytes = source.recording.bytes.len() as u64;
    let originals = BTreeMap::from([(PathBuf::from(&events[0].path), source)]);
    let nearly_full = || Budget {
        staged: MAX_STAGED_BYTES - bytes,
        ..Budget::default()
    };

    // Two uses of one material reserve one output. Two authored aliases get
    // distinct media IDs and stage two native files, even with one capture.
    let duplicate = vec![events[0].clone(), events[0].clone()];
    let material = prepare_recordings(
        &duplicate,
        &originals,
        None,
        &mut nearly_full(),
        &mut || Ok(()),
    )
    .unwrap();
    assert_eq!(material.len(), 1);
    assert!(matches!(
        prepare_recordings(&events, &originals, None, &mut nearly_full(), &mut || Ok(())),
        Err(EngineError::UnsupportedCapability(message)) if message.contains("staging")
    ));
}

#[test]
fn cancellation_between_readers_discards_partial_preparation_and_allows_retry() {
    use super::super::{Budget, prepare_recordings};
    use std::collections::BTreeMap;

    let (mut events, mut source) = two_readers();
    for event in &mut events {
        event.stretch = None;
        event.frames = 1;
    }
    events[1].authored_path = "alias.wav".into();
    source.authored.insert("alias.wav".into());
    let originals = BTreeMap::from([(PathBuf::from(&events[0].path), source)]);
    let mut checks = 0;
    let result = prepare_recordings(
        &events,
        &originals,
        None,
        &mut Budget::default(),
        &mut || {
            checks += 1;
            if checks == 4 {
                Err(EngineError::Cancelled)
            } else {
                Ok(())
            }
        },
    );
    assert!(matches!(result, Err(EngineError::Cancelled)));
    assert_eq!(checks, 4);
    let retry = prepare_recordings(
        &events,
        &originals,
        None,
        &mut Budget::default(),
        &mut || Ok(()),
    )
    .unwrap();
    assert_eq!(retry.len(), 2);
}
