use blue_data::project::{HostReply, HostRequest, PreparedTrackScore, ProjectDocument};

const EXCERPT: &str = include_str!("../../../fixtures/scheduled-track-excerpt.blue");
const TRACK: &str = include_str!("../../../fixtures/scheduled-track-media.blue");

fn document(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "track.blue", "media");
    assert!(report.ok, "{report:?}");
    document
}

fn source() -> HostReply {
    HostReply::Audio {
        path: "/verified/source.wav".into(),
        channels: 2,
        sample_rate: 32000,
        frames: 9600,
    }
}

fn prepare(document: &ProjectDocument) -> PreparedTrackScore {
    prepare_from(document, source())
}

fn prepare_from(document: &ProjectDocument, recording: HostReply) -> PreparedTrackScore {
    let mut calls = 0;
    let plan = document
        .prepare_track_score(&mut |request| {
            calls += 1;
            assert_eq!(
                request,
                HostRequest::Audio {
                    path: "source.wav".into()
                }
            );
            Ok(recording.clone())
        })
        .unwrap();
    assert_eq!(calls, 1);
    plan
}

#[test]
fn fixed_track_owns_its_half_open_span_and_resolved_source() {
    let document = document(TRACK);
    let original_xml = document.project().unwrap().save_xml();
    let plan = prepare(&document);
    assert_eq!(document.project().unwrap().save_xml(), original_xml);
    assert_eq!(plan.document, document.document_id());
    assert_eq!(plan.revision, document.revision());
    assert_eq!(
        (plan.start_beat, plan.end_beat, plan.bounded),
        (1.25, 1.625, true)
    );
    assert_eq!(plan.tempo[0].bpm, 60.);
    assert_eq!(plan.tail_seconds, 0.);
    assert!(plan.events[0].track_key > 0 && plan.events[0].key > 0);
    assert_eq!(plan.events[0].start_beat, 1.);
    assert_eq!(plan.events[0].end_beat, 1.75);
    assert_eq!(plan.events[0].path, "/verified/source.wav");
    assert_eq!(
        (
            plan.events[0].channels,
            plan.events[0].sample_rate,
            plan.events[0].frames
        ),
        (2, 32000, 9600)
    );
    assert_eq!(
        (
            plan.events[0].rendered_start,
            plan.events[0].rendered_end,
            plan.events[0].entry_frame
        ),
        (0, 36000, 0)
    );
    assert_eq!(
        plan.events[0].pfields,
        [
            1., 1., 0.75, 0., 0.125, 0., 0.75, 0., 0., 0., 0., 0., 0., 1.
        ]
    );
    let csd = &plan.startup.csd_text;
    assert!(!csd.contains("source.wav"));
    assert!(!csd.contains("diskin2"));
    assert!(!csd.contains("BlueMixer"));
    assert!(csd.contains(";@blue-shared-prepared-readers 1"));
    assert!(csd.contains("blueSharedReader iSeek, iWrap"));
    assert!(csd.contains("outs aChannel1, aChannel2\nendif"));
    assert!(plan.startup.parameters.is_empty());
    assert!(plan.startup.meter_binding_map.is_none());
    let repeat = prepare(&document);
    assert_eq!(repeat.events[0].key, plan.events[0].key);
    assert_eq!(repeat.events[0].track_key, plan.events[0].track_key);
    assert_eq!(
        repeat.startup_dependency_signature,
        plan.startup_dependency_signature
    );
    let serialized = serde_json::to_value(&plan).unwrap();
    assert_eq!(
        serialized["events"][0]["key"],
        plan.events[0].key.to_string()
    );
}

#[test]
fn original_excerpt_keeps_the_source_offset_and_exclusive_end() {
    let recording = HostReply::Audio {
        path: "/verified/source.wav".into(),
        channels: 2,
        sample_rate: 32_000,
        frames: 32_000,
    };
    let doc = document(EXCERPT);
    let plan = prepare_from(&doc, recording.clone());
    assert_eq!(plan.events[0].start_beat, 1.);
    assert_eq!(plan.events[0].end_beat, 1. + 0.503_f64);
    assert_eq!(plan.start_beat, 1.25);
    assert_eq!(plan.end_beat, 1.625);
    assert_eq!(plan.events[0].pfields[4..8], [0.125, 0., 0.503, 0.]);
    assert_eq!(plan.events[0].pfields[11], 0., "excerpts never wrap");
    assert_eq!(plan.events[0].rendered_end, 24_144);
    assert_eq!(
        plan.events[0].entry_frame, 0,
        "native adds the selected start offset"
    );
    assert!(
        plan.startup
            .csd_text
            .contains("aClipGate cmp round(aClipFrame), \"<\", iClipFrames")
    );
    assert_eq!(
        prepare_from(&doc, recording).events[0].key,
        plan.events[0].key
    );
}

#[test]
fn unresolved_excerpt_uses_the_existing_ordinary_path() {
    let past_end = document(EXCERPT)
        .prepare_track_score(&mut |_| Ok(source()))
        .unwrap_err();
    assert!(past_end.message.contains("source passage"), "{past_end}");

    let faded = EXCERPT.replace("<audioTiming", "<fadeIn>0.1</fadeIn><audioTiming");
    let sync = EXCERPT.replace(
        "<subjectiveDuration type=\"SECONDS\"><totalSeconds>0.503</totalSeconds></subjectiveDuration>",
        "<duration>0.503</duration>",
    ).replace("mode=\"original\"", "mode=\"sync\" sourceBpm=\"60\"");
    let processed = EXCERPT.replace(
        "<audioTiming",
        "<audioProcessing version=\"1\" reverse=\"true\"/><audioTiming",
    );
    let global_tempo = EXCERPT.replace(
        "<arrangement/>",
        "<arrangement/><globalOrcSco><globalSco>t 0 60</globalSco></globalOrcSco>",
    );
    for (xml, reason) in [
        (faded, "fades"),
        (sync, "mid-clip entry"),
        (processed, "processing"),
        (global_tempo, "project tempo map"),
    ] {
        let error = document(&xml)
            .prepare_track_score(&mut |_| panic!("must preflight before reading"))
            .unwrap_err();
        assert!(error.message.contains(reason), "{error}");
    }

    let fractional = EXCERPT
        .replace("<fileStart>0.125", "<fileStart>0.125001")
        .replace("<totalSeconds>0.503", "<totalSeconds>0.502999");
    let error = document(&fractional)
        .prepare_track_score(&mut |_| {
            Ok(HostReply::Audio {
                path: "/verified/source.wav".into(),
                channels: 2,
                sample_rate: 32_000,
                frames: 32_000,
            })
        })
        .unwrap_err();
    assert!(
        error.message.contains("sample-aligned source start"),
        "{error}"
    );
}

#[test]
fn linked_dry_mixer_preserves_route_and_allows_wrapped_playback() {
    let xml = TRACK
        .replace("<enabled>false</enabled>", "<enabled>true</enabled>")
        .replace("<looping>false</looping>", "<looping>true</looping>")
        .replace(
            "<fileStart>0.125</fileStart>",
            "<fileStart>0.625</fileStart>",
        );
    let plan = prepare(&document(&xml));
    assert_eq!(plan.events[0].pfields[4], 0.625);
    assert_eq!(plan.events[0].pfields[11], 1.);
    let csd = &plan.startup.csd_text;
    assert!(csd.contains("ga_bluemix_0_0 += aChannel1"));
    assert!(csd.contains("i\"BlueMixer\"\t0.0\t-1"));
    let mixer = plan.startup.mixer_gate_bindings.unwrap();
    assert_eq!(mixer.gates[0].locator.association, "media-track");
    assert_eq!(mixer.gates[0].initial, 1);
}

#[test]
fn unsupported_project_or_window_requests_no_media() {
    for (xml, reason) in [
        (TRACK.replace("<renderStartTime>1.25", "<renderStartTime>2").replace("<renderEndTime>1.625", "<renderEndTime>3"), "render window"),
        (TRACK.replace("<renderEndTime>1.625", "<renderEndTime>1.25000001"), "audible frames"),
        (TRACK.replace("<duration>0.75", "<duration>1e20"), "output frame range"),
        (TRACK.replace("<looping>", "<fadeIn>0.1</fadeIn><looping>"), "processing or fades"),
        (TRACK.replace("<track name=", "<track muted=\"true\" name="), "enabled Track"),
        (TRACK.replace("<arrangement/>", "<arrangement><instrumentAssignment arrangementId=\"1\"><instrument type=\"blue.orchestra.GenericInstrument\"/></instrumentAssignment></arrangement>"), "authored orchestra"),
        (TRACK.replace("<channels>2", "<channels>4"), "mono or stereo output"),
        (TRACK.replace("<score track", "<globalOrcSco><globalSco>t 0 60 2 90</globalSco></globalOrcSco><score track"), "fixed Global Score tempo"),
    ] {
        let document = document(&xml);
        let error = document.prepare_track_score(&mut |_| panic!("must preflight before reading")).unwrap_err();
        assert!(error.message.contains(reason), "{error}");
    }
}

#[test]
fn quantizes_reader_entry_and_end_before_resolving_the_source() {
    let exhausted = TRACK
        .replace("<duration>0.75", "<duration>0.750008")
        .replace("<renderStartTime>1.25", "<renderStartTime>1.749992")
        .replace("<renderEndTime>1.625", "<renderEndTime>1.750008");
    let fractional = TRACK.replace("<renderStartTime>1.25", "<renderStartTime>1.25001");
    for (xml, reason) in [
        (exhausted, "audible frames"),
        (fractional, "sample-aligned"),
    ] {
        let error = document(&xml)
            .prepare_track_score(&mut |_| panic!("must preflight before reading"))
            .unwrap_err();
        assert!(error.message.contains(reason), "{error}");
    }
}

#[test]
fn non_default_global_tempo_requires_play_from_the_clip_onset_or_earlier() {
    let xml = TRACK.replace(
        "<arrangement/>",
        "<arrangement/><globalOrcSco><globalSco>t 0 120</globalSco></globalOrcSco>",
    );
    let error = document(&xml)
        .prepare_track_score(&mut |_| panic!("must preflight before reading"))
        .unwrap_err();
    assert!(
        error.message.contains("non-60 Global Score tempo"),
        "{error}"
    );

    let at_onset = xml.replace("<renderStartTime>1.25", "<renderStartTime>1");
    let plan = prepare(&document(&at_onset));
    assert_eq!(plan.tempo[0].bpm, 120.);
    assert_eq!(plan.events[0].rendered_end, 18000);
    assert_eq!(plan.start_beat, plan.events[0].start_beat);
    let fixed_map = TRACK.replace(
        "<trackLayerGroup",
        "<timeContext><tempoMap><enabled>true</enabled><tempoPoint beat=\"0\" tempo=\"120\"/></tempoMap></timeContext><trackLayerGroup",
    );
    assert_eq!(prepare(&document(&fixed_map)).events[0].rendered_end, 18000);
}

#[test]
fn rejects_unsupported_channels_and_live_on_load_before_media_resolution() {
    let channels = TRACK.replace("<numChannels>2", "<numChannels>3");
    let script = TRACK.replace(
        "<arrangement/>",
        r#"<arrangement/><liveData><liveObject uniqueId="cell">
        <soundObject type="blue.soundObject.PythonObject" onLoadProcessable="true">
          <startTime>0</startTime><subjectiveDuration>1</subjectiveDuration>
          <pythonCode>on_load()</pythonCode>
        </soundObject></liveObject></liveData>"#,
    );
    for (xml, reason) in [
        (channels, "authored channel count"),
        (script.clone(), "python onLoad"),
    ] {
        let error = document(&xml)
            .prepare_track_score(&mut |_| panic!("must preflight before reading"))
            .unwrap_err();
        assert!(error.message.contains(reason), "{error}");
    }
    let error = document(&script)
        .compile_with_host(false, &mut |request| {
            assert!(matches!(request, HostRequest::Script { phase, .. } if phase == "onLoad"));
            Err("inspected ordinary on-load request".into())
        })
        .unwrap_err();
    assert!(error.message.contains("inspected ordinary on-load request"));
}

#[test]
fn failed_resolution_and_unverified_metadata_cannot_produce_a_plan() {
    let document = document(TRACK);
    let error = document
        .prepare_track_score(&mut |_| Err("source disappeared".into()))
        .unwrap_err();
    assert!(error.message.contains("source disappeared"));
    for (path, channels, sample_rate, frames) in [
        ("relative.wav", 2, 32000, 9600),
        ("/bad\0ref.wav", 2, 32000, 9600),
        ("/changed.wav", 1, 32000, 9600),
        ("/missing.wav", 2, 0, 9600),
        ("/empty.wav", 2, 32000, 0),
        ("/over-budget.wav", 2, 32000, 16_777_217),
    ] {
        assert!(
            document
                .prepare_track_score(&mut |_| Ok(HostReply::Audio {
                    path: path.into(),
                    channels,
                    sample_rate,
                    frames
                }))
                .unwrap_err()
                .message
                .contains("stable mono or stereo metadata")
        );
    }
    let huge_source_offset = TRACK.replace("<fileStart>0.125", "<fileStart>1000000");
    let error = self::document(&huge_source_offset)
        .prepare_track_score(&mut |_| Ok(source()))
        .unwrap_err();
    assert!(error.message.contains("native source cursor range"));
}

fn append_media(xml: &str, duplicate: &str) -> String {
    xml.replace("</audioClip>", &format!("</audioClip>{duplicate}"))
}

fn first_media(xml: &str) -> &str {
    let start = xml.find("<audioClip>").unwrap();
    let end = xml.find("</audioClip>").unwrap() + "</audioClip>".len();
    &xml[start..end]
}

fn calibrated_mode(mode: &str) -> String {
    EXCERPT
        .replace(
            "<subjectiveDuration type=\"SECONDS\"><totalSeconds>0.503</totalSeconds></subjectiveDuration>",
            "<duration>0.503</duration>",
        )
        .replace("mode=\"original\"", &format!("mode=\"{mode}\" sourceBpm=\"60\""))
        .replace("<renderStartTime>1.25", "<renderStartTime>1")
}

fn long_recording() -> HostReply {
    HostReply::Audio {
        path: "/verified/source.wav".into(),
        channels: 2,
        sample_rate: 32_000,
        frames: 32_000,
    }
}

#[test]
fn calibrated_prepared_readers_keep_the_same_stock_dsp_as_offline() {
    for (mode, operation) in [("sync", "mincer"), ("repitch", "aReadFraction")] {
        let xml = calibrated_mode(mode);
        let doc = document(&xml);
        let prepared = prepare_from(&doc, long_recording());
        let [event] = prepared.events.as_slice() else {
            panic!("expected one calibrated reader");
        };
        let stretch = event.stretch.as_ref().unwrap();
        assert_eq!(stretch.output_sample_rate, 48_000);
        assert_eq!(stretch.output_ksmps, 64);
        assert_eq!(stretch.output_frames, 24_144);
        assert_eq!(event.rendered_end, stretch.output_frames);
        assert_eq!(event.pfields[4], 0.);
        assert_eq!(event.pfields[11], 0.);
        assert_eq!(event.frames, 32_000);
        let worker = stretch.compile("source.wav").unwrap();
        assert!(worker.contains("ksmps = 64"));
        assert!(worker.contains(operation));
        assert!(worker.contains("outs aChannel1, aChannel2"));
        assert!(worker.contains("SRecording = \"source.wav\""));
        assert!(!worker.contains("blueSharedReader"));
        assert!(stretch.compile("bad\nsource.wav").is_err());
        let ordinary = doc
            .compile_with_host(true, &mut |_| Ok(long_recording()))
            .unwrap();
        assert!(ordinary.contains(operation));
        for csd in [&worker, &ordinary] {
            assert_eq!(csd.contains("iAttack = min(0.012, p5 / 4,"), mode == "sync");
            assert_eq!(
                csd.matches("tablei aAttackFrame, iClipTable").count(),
                if mode == "sync" { 2 } else { 0 }
            );
        }
    }
}

#[test]
fn independently_bound_overlaps_share_only_identical_material() {
    let copy = first_media(TRACK).replace("<startTime>1", "<startTime>1.125");
    let xml = append_media(TRACK, &copy);
    let plan = prepare(&document(&xml));
    let [first, second] = plan.events.as_slice() else {
        panic!("expected two readers");
    };
    assert_ne!(first.key, second.key);
    assert_eq!(first.track_key, second.track_key);
    assert_eq!(first.media_id, second.media_id);
    assert_eq!((first.source_order, second.source_order), (0, 1));
    assert_eq!((first.start_beat, second.start_beat), (1., 1.125));

    let earlier = copy.replace("<startTime>1.125", "<startTime>0.875");
    let moved = prepare(&document(&append_media(TRACK, &earlier)));
    assert_eq!(
        moved
            .events
            .iter()
            .map(|e| e.source_order)
            .collect::<Vec<_>>(),
        [1, 0]
    );

    let xml = append_media(TRACK, &copy.replace("source.wav", "other.wav"));
    let doc = document(&xml);
    let mut calls = vec![];
    let plan = doc
        .prepare_track_score(&mut |request| {
            let HostRequest::Audio { path } = request else {
                panic!("expected an audio request");
            };
            calls.push(path);
            // Two authored aliases may resolve to the same canonical file,
            // but still require independently verified fallback identities.
            Ok(source())
        })
        .unwrap();
    assert_eq!(calls, ["source.wav", "other.wav"]);
    assert_ne!(plan.events[0].media_id, plan.events[1].media_id);
    let ordinary = doc
        .compile_playback_with_host(false, &Default::default(), Default::default(), &mut |_| {
            Ok(source())
        })
        .unwrap();
    assert!(ordinary.matches_track_source(&plan));
    let changed = doc
        .compile_playback_with_host(
            false,
            &Default::default(),
            Default::default(),
            &mut |request| match request {
                HostRequest::Audio { path } if path == "other.wav" => Ok(HostReply::Audio {
                    path: "/verified/new.wav".into(),
                    channels: 2,
                    sample_rate: 32_000,
                    frames: 9_600,
                }),
                HostRequest::Audio { .. } => Ok(source()),
                _ => panic!("unexpected host request"),
            },
        )
        .unwrap();
    assert!(!changed.matches_track_source(&plan));
}

#[test]
fn stepped_and_ramped_tempo_leave_original_playable_and_crossing_stretch_unsupported() {
    for (curve, next_tempo) in [
        ("CONSTANT", "60.01"),
        ("LINEAR", "60.01"),
        ("CONSTANT", "120"),
        ("LINEAR", "120"),
    ] {
        let tempo = format!(
            "<timeContext><tempoMap><enabled>true</enabled><tempoPoint beat=\"0\" tempo=\"60\" curve=\"{curve}\"/><tempoPoint beat=\"1.25\" tempo=\"{next_tempo}\"/></tempoMap></timeContext><trackLayerGroup"
        );
        for mode in ["original", "sync", "repitch"] {
            let xml = if mode == "original" {
                EXCERPT.replace("<renderStartTime>1.25", "<renderStartTime>1")
            } else {
                calibrated_mode(mode)
            }
            .replace("<trackLayerGroup", &tempo);
            let overlap = first_media(&xml).replace("<startTime>1", "<startTime>1.125");
            let xml = append_media(&xml, &overlap);
            let doc = document(&xml);
            let rejected = doc
                .prepare_track_score(&mut |_| panic!("reject the clock before reading"))
                .unwrap_err();
            assert!(rejected.message.contains("steps and ramps"), "{rejected}");
            let ordinary = doc.compile_with_host(false, &mut |_| Ok(long_recording()));
            if mode == "original" {
                let csd = ordinary.unwrap();
                assert!(csd.contains("diskin2"));
                assert!(
                    csd.lines()
                        .any(|line| line.starts_with("t 0") && line.contains(next_tempo)),
                    "{csd}"
                );
            } else {
                let failure = ordinary.unwrap_err();
                assert!(
                    failure.message.contains("constant project tempo"),
                    "{failure}"
                );
            }
        }
    }
}

#[test]
fn multi_track_prepared_score_routes_independent_dry_mixer_channels_and_mono_classification() {
    let xml = r#"<blueData version="2.10.1">
  <projectProperties>
    <sampleRate>48000</sampleRate><ksmps>64</ksmps><channels>2</channels>
    <useZeroDbFS>true</useZeroDbFS><zeroDbFS>1</zeroDbFS>
  </projectProperties>
  <renderStartTime>0</renderStartTime><renderEndTime>2</renderEndTime>
  <arrangement/>
  <mixer panningEnabled="true" panLawDb="-3" panOffCenterBoost="false">
    <enabled>true</enabled>
    <channelListGroups>
      <channelList listName="Tracks" association="g1">
        <channel association="t-mono"><name>Mono</name><outChannel>Master</outChannel><level>0</level><effectsChain bin="pre"/><effectsChain bin="post"/></channel>
        <channel association="t-stereo"><name>Stereo</name><outChannel>Master</outChannel><level>0</level><effectsChain bin="pre"/><effectsChain bin="post"/></channel>
        <channel association="t-empty"><name>Empty</name><outChannel>Master</outChannel><level>0</level><effectsChain bin="pre"/><effectsChain bin="post"/></channel>
      </channelList>
    </channelListGroups>
    <channel><name>Master</name><outChannel>Master</outChannel><level>0</level><effectsChain bin="pre"/><effectsChain bin="post"/></channel>
  </mixer>
  <score trackLayerMuteSoloMode="audio">
    <trackLayerGroup name="Tracks" uniqueId="g1">
      <tracks>
        <track name="Mono" uniqueId="t-mono">
          <audioClip><name>M1</name><audioFile>mono.wav</audioFile><numChannels>1</numChannels><startTime>0.5</startTime><duration>1</duration><looping>false</looping></audioClip>
        </track>
        <track name="Stereo" uniqueId="t-stereo">
          <audioClip><name>S1</name><audioFile>stereo.wav</audioFile><numChannels>2</numChannels><startTime>0</startTime><duration>1</duration><looping>false</looping></audioClip>
        </track>
        <track name="Empty" uniqueId="t-empty"/>
      </tracks>
    </trackLayerGroup>
  </score>
</blueData>"#;
    let doc = document(xml);
    let plan = doc
        .prepare_track_score(&mut |request| match request {
            HostRequest::Audio { path } if path == "mono.wav" => Ok(HostReply::Audio {
                path: "/verified/mono.wav".into(),
                channels: 1,
                sample_rate: 48_000,
                frames: 48_000,
            }),
            HostRequest::Audio { path } if path == "stereo.wav" => Ok(HostReply::Audio {
                path: "/verified/stereo.wav".into(),
                channels: 2,
                sample_rate: 48_000,
                frames: 48_000,
            }),
            other => panic!("unexpected request: {other:?}"),
        })
        .unwrap();
    assert_eq!(plan.events.len(), 2);
    // Events are sorted by start_beat: stereo at 0, mono at 0.5.
    assert_eq!(plan.events[0].authored_path, "stereo.wav");
    assert_eq!(plan.events[1].authored_path, "mono.wav");
    assert_ne!(plan.events[0].track_key, plan.events[1].track_key);
    assert_ne!(plan.events[0].source_order, plan.events[1].source_order);
    let csd = &plan.startup.csd_text;
    assert!(csd.contains(";@blue-shared-prepared-readers 1 2"));
    assert!(csd.contains("ga_bluemix_0_0"));
    assert!(csd.contains("ga_bluemix_1_0"));
    // Reject if a Track lacks a linked mixer source channel.
    let unlinked = xml.replace(
        r#"<channel association="t-stereo">"#,
        r#"<channel association="other">"#,
    );
    assert!(
        document(&unlinked)
            .prepare_track_score(&mut |_| panic!("must reject before media resolution"))
            .is_err()
    );
    // Reject if any mixer source carries an effect or send.
    let effected = xml.replacen(
        r#"<effectsChain bin="post"/>"#,
        r#"<effectsChain bin="post"><send><sendChannel>Master</sendChannel><level>1</level><enabled>true</enabled></send></effectsChain>"#,
        1,
    );
    assert!(
        document(&effected)
            .prepare_track_score(&mut |_| panic!("must reject before media resolution"))
            .is_err()
    );
    // Mono Track routes through pan::mono compensation; stereo Track does not.
    assert!(
        csd.contains("ga_bluemix_0_0 *= 1.4142135623730951 * k_pan_l"),
        "{csd}"
    );
    assert!(
        !csd.contains("ga_bluemix_1_0 *= 1.4142135623730951 * k_pan_l"),
        "{csd}"
    );
    // If Track A has stereo.wav outside the window while Track B loads stereo.wav inside,
    // Track A must NOT be classified as mono.
    let mixed_out_of_window = xml.replace(
        r#"<audioClip><name>M1</name><audioFile>mono.wav</audioFile><numChannels>1</numChannels><startTime>0.5</startTime><duration>1</duration><looping>false</looping></audioClip>"#,
        r#"<audioClip><name>M1</name><audioFile>mono.wav</audioFile><numChannels>1</numChannels><startTime>0.5</startTime><duration>1</duration><looping>false</looping></audioClip><audioClip><name>LaterStereo</name><audioFile>stereo.wav</audioFile><numChannels>2</numChannels><startTime>4</startTime><duration>1</duration><looping>false</looping></audioClip>"#,
    );
    let mixed_plan = document(&mixed_out_of_window)
        .prepare_track_score(&mut |request| match request {
            HostRequest::Audio { path } if path == "mono.wav" => Ok(HostReply::Audio {
                path: "/verified/mono.wav".into(),
                channels: 1,
                sample_rate: 48_000,
                frames: 48_000,
            }),
            HostRequest::Audio { path } if path == "stereo.wav" => Ok(HostReply::Audio {
                path: "/verified/stereo.wav".into(),
                channels: 2,
                sample_rate: 48_000,
                frames: 48_000,
            }),
            other => panic!("unexpected request: {other:?}"),
        })
        .unwrap();
    // Both tracks use stereo mixer path (neither emits pan::mono compensation).
    assert!(
        !mixed_plan
            .startup
            .csd_text
            .contains("ga_bluemix_0_0 *= 1.4142135623730951 * k_pan_l"),
        "{}",
        mixed_plan.startup.csd_text
    );
    assert!(
        !mixed_plan
            .startup
            .csd_text
            .contains("ga_bluemix_1_0 *= 1.4142135623730951 * k_pan_l"),
        "{}",
        mixed_plan.startup.csd_text
    );
    // Reject duplicate named mixer.sources association.
    let dup_assoc = xml.replace(
        r#"<channel association="t-empty"><name>Empty</name>"#,
        r#"<channel association="t-mono"><name>DupMono</name>"#,
    );
    assert!(
        document(&dup_assoc)
            .prepare_track_score(&mut |_| panic!("must reject duplicate association"))
            .is_err()
    );
    // Reject soloed Track (even empty) when mixer is disabled / Event mode.
    let event_solo = xml
        .replace(r#"<enabled>true</enabled>"#, r#"<enabled>false</enabled>"#)
        .replace(
            r#"<track name="Empty" uniqueId="t-empty"/>"#,
            r#"<track solo="true" name="Empty" uniqueId="t-empty"/>"#,
        );
    assert!(
        document(&event_solo)
            .prepare_track_score(&mut |_| panic!("must reject soloed Event track"))
            .is_err()
    );
}

#[test]
fn constant_tempo_region_in_multi_tempo_project_compiles_stretched_clip() {
    for mode in ["sync", "repitch"] {
        let tempo = "<timeContext><tempoMap><enabled>true</enabled><tempoPoint beat=\"0\" tempo=\"60\" curve=\"CONSTANT\"/><tempoPoint beat=\"1.6\" tempo=\"120\"/></tempoMap></timeContext><trackLayerGroup";
        let xml = calibrated_mode(mode)
            .replace("<trackLayerGroup", tempo)
            .replace("<renderEndTime>1.625", "<renderEndTime>2");
        let doc = document(&xml);
        let csd = doc
            .compile_with_host(false, &mut |_| Ok(long_recording()))
            .unwrap();
        let expected = if mode == "sync" {
            "mincer"
        } else {
            "aReadFraction"
        };
        assert!(csd.contains(expected), "{csd}");
        assert!(
            csd.lines()
                .any(|line| line.starts_with("t 0") && line.contains("120")),
            "{csd}"
        );
    }
}

#[test]
fn stretch_accepts_exact_tempo_edges_only_in_ordinary_profiles() {
    const STUDY: &str = include_str!("../../../fixtures/scheduled-stretch-boundaries.blue");
    for (mode, reader) in [("sync", "mincer"), ("repitch", "aReadFraction")] {
        for curve in ["LINEAR", "CONSTANT"] {
            let base = STUDY.replace("LINEAR", curve).replace("sync", mode);
            let frame = 1.0 / 48_000.;
            for (xml, supported) in [
                (base.clone(), true),
                (
                    base.replace(r#"beat="2""#, &format!(r#"beat="{}""#, 2. + frame)),
                    false,
                ),
                (
                    base.replace(r#"beat="3""#, &format!(r#"beat="{}""#, 3. - frame)),
                    false,
                ),
                (base.replace(r#"beat="2""#, r#"beat="2.01""#), false),
                (base.replace(r#"beat="3""#, r#"beat="2.99""#), false),
            ] {
                let doc = document(&xml);
                let err = doc
                    .prepare_track_score(&mut |_| panic!("unexpected media access"))
                    .unwrap_err();
                assert!(err.message.contains("steps and ramps"), "{err}");
                for disk in [false, true] {
                    let result = doc.compile_with_host(disk, &mut |_| Ok(long_recording()));
                    if supported {
                        let csd = result.unwrap();
                        assert!(csd.contains(reader), "{csd}");
                    } else {
                        let err = result.unwrap_err();
                        assert!(err.message.contains("constant project tempo"), "{err}");
                    }
                }
            }
        }
    }
}
