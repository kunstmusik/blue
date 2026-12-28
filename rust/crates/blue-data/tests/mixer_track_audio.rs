use blue_data::project::{
    CsdOptions, HostReply, HostRequest, MixerEdit, ProjectDocument, ProjectOperation,
};
use std::collections::{HashMap, HashSet};

const XML: &str = include_str!("../../../fixtures/mixer-track-audio.blue");

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "track-audio.blue", "track-audio");
    assert!(report.ok, "{:?}", report.diagnostics);
    document
}

fn audio(path: String, channels: u32) -> HostReply {
    HostReply::Audio {
        path: format!("fixtures/{path}"),
        channels,
        sample_rate: 44_100,
        frames: 44_100,
    }
}

fn render(doc: &ProjectDocument, disk: bool) -> String {
    let mut paths = vec![];
    let csd = doc
        .compile_with_host(disk, &mut |request| {
            let HostRequest::Audio { path } = request else {
                panic!("{request:?}")
            };
            paths.push(path.clone());
            let channels = if path == "mono.wav" { 1 } else { 2 };
            Ok(audio(path, channels))
        })
        .unwrap();
    assert_eq!(paths, ["mono.wav", "stereo.wav"]);
    csd
}

#[test]
fn standalone_metering_uses_one_host_session_and_preserves_layout_on_error() {
    let doc = load(XML);
    let saved = doc.project().unwrap().save_xml();
    let options = CsdOptions {
        emit_metering: true,
    };
    let seed = HashMap::new();
    let mut denied = vec![];
    let error = doc
        .compile_with_host_audio_layout_and_options(false, false, &seed, options, &mut |request| {
            let HostRequest::Audio { path } = request else {
                panic!("{request:?}")
            };
            denied.push(path.clone());
            if path == "mono.wav" {
                Ok(audio(path, 1))
            } else {
                Err("denied".into())
            }
        })
        .unwrap_err();
    assert!(error.message.contains("denied"));
    assert_eq!(denied, ["mono.wav", "stereo.wav"]);
    for disk in [false, true] {
        let mut requests = vec![];
        let result = doc
            .compile_with_host_audio_layout_and_options(
                disk,
                false,
                &seed,
                options,
                &mut |request| {
                    let HostRequest::Audio { path } = request else {
                        panic!("{request:?}")
                    };
                    requests.push(path.clone());
                    let channels = if path == "mono.wav" { 1 } else { 2 };
                    Ok(audio(path, channels))
                },
            )
            .unwrap();
        assert_eq!(requests, ["mono.wav", "stereo.wav"]);
        if disk {
            assert_eq!(result.csd_text, render(&doc, true));
            assert!(result.meter_binding_map.is_none());
        } else {
            let map = result.meter_binding_map.unwrap();
            assert_eq!(map.nchnls, 2);
            assert_eq!(
                map.entries
                    .iter()
                    .map(|entry| entry.display_name.as_str())
                    .collect::<Vec<_>>(),
                ["Mono", "Stereo", "Master"]
            );
            assert!(
                result
                    .csd_text
                    .contains("ga_bluemix_0_0 *= 1.4142135623730951 * k_pan_l")
            );
            assert!(
                !result
                    .csd_text
                    .contains("ga_bluemix_1_0 *= 1.4142135623730951")
            );
            for strip in &map.entries {
                for lane in 0..map.nchnls {
                    for quantity in ["rms", "peak"] {
                        let name = format!("\"bm_meter_{quantity}_{}_{lane}\"", strip.csd_key);
                        assert_eq!(result.csd_text.matches(&name).count(), 2, "{name}");
                    }
                }
            }
        }
    }
    assert_eq!(doc.project().unwrap().save_xml(), saved);
}

#[test]
fn linked_clips_feed_only_their_strips_and_follow_output_count() {
    let doc = load(XML);
    for disk in [false, true] {
        let csd = render(&doc, disk);
        assert_eq!(csd.matches("aUpmix = aChannel1 / sqrt(2)").count(), 1);
        assert_eq!(csd.matches("ga_bluemix_0_0 += aUpmix").count(), 1);
        assert_eq!(csd.matches("ga_bluemix_0_1 += aUpmix").count(), 1);
        assert_eq!(
            csd.matches("ga_bluemix_0_0 *= 1.4142135623730951 * k_pan_l")
                .count(),
            1
        );
        assert_eq!(
            csd.matches("ga_bluemix_0_1 *= 1.4142135623730951 * k_pan_r")
                .count(),
            1
        );
        assert!(csd.contains("ga_bluemix_1_0 += aChannel1"));
        assert!(csd.contains("ga_bluemix_1_1 += aChannel2"));
        assert!(!csd.contains("ga_bluemix_1_0 *= 1.4142135623730951"));
        assert!(!csd.contains("outs aChannel"));
        assert!(csd.contains("outc ga_bluesub_Master_0, ga_bluesub_Master_1"));
    }

    let mono = XML
        .replace("<channels>2", "<channels>1")
        .replace("<diskChannels>2", "<diskChannels>1");
    let mono = load(&mono);
    for disk in [false, true] {
        let csd = render(&mono, disk);
        assert!(csd.contains("ga_bluemix_0_0 += aChannel1"));
        assert!(csd.contains("ga_bluemix_1_0 += (aChannel1 + aChannel2) * 0.5"));
        assert!(csd.contains("outc ga_bluesub_Master_0\n"));
        assert!(!csd.contains("ga_bluemix_0_1"));
        assert!(!csd.contains("sqrt(2)"));
        assert!(!csd.contains("BLUE_MIXER_CALC_PAN_GAINS"));
    }
}

#[test]
fn mono_requires_a_linked_all_verified_clip_only_track_without_active_effects() {
    let clip = |name: &str| {
        format!("<audioClip><audioFile>{name}</audioFile><duration>1</duration></audioClip>")
    };
    let first_track_end = "        </track>";
    let add_to_mono =
        |content: &str| XML.replacen(first_track_end, &format!("{content}{first_track_end}"), 1);
    let mono = HashSet::from(["mono-track".into()]);
    let counts = HashMap::from([("mono.wav".into(), 1), ("stereo.wav".into(), 2)]);
    let doc = load(XML);
    assert_eq!(doc.track_audio_paths(), ["mono.wav", "stereo.wav"]);
    assert_eq!(doc.mono_track_associations(&counts), mono);
    assert!(doc.mono_track_associations(&HashMap::new()).is_empty());

    let two_mono = add_to_mono(&(clip("mono.wav") + &clip("other.wav")));
    assert_eq!(
        load(&two_mono).track_audio_paths(),
        ["mono.wav", "other.wav", "stereo.wav"]
    );
    assert!(load(&two_mono).mono_track_associations(&counts).is_empty());
    let mut complete = counts.clone();
    complete.insert("other.wav".into(), 1);
    assert_eq!(load(&two_mono).mono_track_associations(&complete), mono);
    assert!(
        load(&add_to_mono(&clip("stereo.wav")))
            .mono_track_associations(&counts)
            .is_empty()
    );
    let phrase = r#"<soundObject type="GenericScore"><subjectiveDuration>1</subjectiveDuration><score>i1 0 1</score></soundObject>"#;
    assert!(
        load(&add_to_mono(phrase))
            .mono_track_associations(&counts)
            .is_empty()
    );
    assert!(
        load(&XML.replace("association=\"mono-track\"", "association=\"unlinked\""))
            .mono_track_associations(&counts)
            .is_empty()
    );

    for bin in ["pre", "post"] {
        let marker = format!(r#"<effectsChain bin="{bin}"/>"#);
        let effect = |enabled| {
            format!(
                r#"<effectsChain bin="{bin}"><effect><name>Potential stereo</name><enabled>{enabled}</enabled><code>aout1 = ain1
aout2 = ain2</code></effect></effectsChain>"#
            )
        };
        assert!(
            load(&XML.replacen(&marker, &effect(true), 1))
                .mono_track_associations(&counts)
                .is_empty()
        );
        assert_eq!(
            load(&XML.replacen(&marker, &effect(false), 1)).mono_track_associations(&counts),
            mono
        );
    }
}

#[test]
fn unrendered_observations_seed_layout_without_granting_media_access() {
    let late = r#"<audioClip><audioFile>later.wav</audioFile><numChannels>0</numChannels><startTime>12</startTime><duration>1</duration></audioClip>"#;
    let xml = XML
        .replacen("</track>", &format!("{late}</track>"), 1)
        .replace("</blueData>", "<renderEndTime>4</renderEndTime></blueData>");
    let doc = load(&xml);
    assert!(
        doc.to_csd()
            .unwrap_err()
            .message
            .contains("Audio asset unavailable")
    );
    let baseline = render(&doc, false);
    assert!(!baseline.contains("ga_bluemix_0_0 *= 1.4142135623730951"));

    // A stale seed for a rendered source is replaced with the actual observation.
    let seed = HashMap::from([("mono.wav".into(), 2), ("later.wav".into(), 1)]);
    let mut requests = vec![];
    let csd = doc
        .compile_with_host_audio_layout(false, false, &seed, &mut |request| {
            let HostRequest::Audio { path } = request else {
                panic!("{request:?}")
            };
            requests.push(path.clone());
            let channels = if path == "mono.wav" { 1 } else { 2 };
            Ok(audio(path, channels))
        })
        .unwrap();
    assert_eq!(requests, ["mono.wav", "stereo.wav"]);
    assert!(csd.contains("ga_bluemix_0_0 *= 1.4142135623730951"));
    let hinted = doc
        .compile_playback_with_host(false, &seed, CsdOptions::default(), &mut |request| {
            let HostRequest::Audio { path } = request else {
                panic!("{request:?}")
            };
            let channels = if path == "mono.wav" { 1 } else { 2 };
            Ok(audio(path, channels))
        })
        .unwrap();
    assert!(
        hinted
            .playback
            .csd_text
            .contains("ga_bluemix_0_0 *= 1.4142135623730951")
    );
    assert!(doc.prepare_cold_mixer_routing(&hinted).is_err());
    // Resolving the same file for an AudioFile cannot turn an inactive
    // Track clip's mono hint into a real Track observation.
    let overlap = load(&xml.replace(
        "</score>",
        r#"
        <soundObject type="blue.soundObject.PolyObject"><soundLayer>
          <soundObject type="blue.soundObject.AudioFile">
            <soundFileName>later.wav</soundFileName><subjectiveDuration>1</subjectiveDuration>
          </soundObject>
        </soundLayer></soundObject></score>"#,
    ));
    let mut resolved_other = false;
    let cross = overlap
        .compile_playback_with_host(false, &seed, CsdOptions::default(), &mut |request| {
            let HostRequest::Audio { path } = request else {
                panic!("{request:?}")
            };
            resolved_other |= path == "later.wav";
            let channels = if path == "mono.wav" { 1 } else { 2 };
            Ok(audio(path, channels))
        })
        .unwrap();
    assert!(resolved_other);
    assert!(!cross.matches_track_observation("later.wav", &audio("later.wav".into(), 1)));
    assert!(!cross.matches_track_observation("later.wav", &audio("later.wav".into(), 2)));
    assert!(overlap.prepare_cold_mixer_routing(&cross).is_err());
    let error = doc
        .compile_with_host_audio_layout(true, false, &seed, &mut |_| Err("denied".into()))
        .unwrap_err();
    assert!(error.message.contains("denied: mono.wav"));
}

#[test]
fn unsupported_audio_and_output_preserve_diagnostics() {
    let looped = XML.replace("<looping>false", "<looping>true");
    let synced = looped.replacen(
        "<duration>1</duration>",
        r#"<subjectiveDuration>1</subjectiveDuration><audioTiming version="1" mode="sync" endSeconds="1" sourceBpm="60"/>"#,
        1,
    );
    assert!(render(&load(&synced), false).contains("BlueScoreSyncMincer"));
    for source in [looped, synced] {
        let unsupported = source.replacen(
            "</audioClip>",
            r#"<audioProcessing version="1" gainDb="3"/></audioClip>"#,
            1,
        );
        let error = load(&unsupported)
            .compile_with_host(false, &mut |_| panic!("unsupported clip dispatched"))
            .unwrap_err();
        assert!(
            error
                .message
                .contains("does not support these processing or synchronization settings"),
            "{error}"
        );
    }
    let doc = load(&XML.replace("<channels>2", "<channels>4"));
    let error = doc
        .compile_with_host(false, &mut |_| panic!("unsupported output dispatched"))
        .unwrap_err();
    assert!(error.message.contains("mono or stereo output"));
    for (channels, message) in [
        (3, "Expected mono or stereo audio"),
        (2, "Track channel count changed"),
    ] {
        let error = load(XML)
            .compile_with_host(false, &mut |_| Ok(audio("mono.wav".into(), channels)))
            .unwrap_err();
        assert!(error.message.contains(message), "{error}");
    }
}
#[test]
fn subsequent_audio_replies_cannot_change_a_previously_rendered_source() {
    let clip = "<audioClip><audioFile>mono.wav</audioFile><numChannels>0</numChannels><startTime>0.5</startTime><duration>1</duration><looping>false</looping></audioClip>";
    let xml = XML.replace("<numChannels>1", "<numChannels>0").replacen(
        "</track>",
        &format!("{clip}</track>"),
        1,
    );
    let mut replies = [2, 1].into_iter();
    let error = load(&xml)
        .compile_with_host(false, &mut |request| {
            assert_eq!(
                request,
                HostRequest::Audio {
                    path: "mono.wav".into()
                }
            );
            Ok(audio("mono.wav".into(), replies.next().unwrap()))
        })
        .unwrap_err();
    assert!(
        error.message.contains("count changed during generation"),
        "{error}"
    );
}

#[test]
fn active_pan_rejects_multichannel_profiles_even_without_audible_clips() {
    let xml = XML
        .replace("<channels>2", "<channels>4")
        .replace("<diskChannels>2", "<diskChannels>4")
        .replace("<startTime>0", "<startTime>10")
        .replace("<startTime>2", "<startTime>12")
        .replace("</blueData>", "<renderEndTime>1</renderEndTime></blueData>");
    let project = load(&xml);
    for result in [project.to_csd(), project.to_disk_csd()] {
        assert!(
            result
                .unwrap_err()
                .message
                .contains("Unsupported project output channel count (4)")
        );
    }
    let direct = xml.replace("<enabled>true</enabled>", "<enabled>false</enabled>");
    assert!(load(&direct).to_csd().unwrap().contains("nchnls=4"));
}

#[test]
fn direct_stereo_track_without_pan_writes_mono_to_left_only() {
    let xml = XML
        .replace("panningEnabled=\"true\"", "panningEnabled=\"false\"")
        .replace("<enabled>true</enabled>", "<enabled>false</enabled>");
    let doc = load(&xml);
    for disk in [false, true] {
        let csd = render(&doc, disk);
        assert!(csd.contains("aDirectR = 0\nouts aChannel1, aDirectR"));
        assert!(!csd.contains("aUpmix"));
    }
}

fn loops() -> String {
    XML.replace("<duration>1</duration>", "<duration>3</duration>")
        .replacen(
            "<looping>false</looping>",
            "<audioDuration>99</audioDuration><fileStart>2.125</fileStart><looping>true</looping>",
            1,
        )
        .replace(
            "<looping>false</looping>",
            "<audioDuration>99</audioDuration><fileStart>4.625</fileStart><looping>true</looping>",
        )
        .replace(
            "</blueData>",
            "<renderStartTime>0.75</renderStartTime><renderEndTime>3.25</renderEndTime></blueData>",
        )
}

fn short_audio(request: HostRequest) -> Result<HostReply, String> {
    let HostRequest::Audio { path } = request else {
        panic!("{request:?}")
    };
    let channels = match path.as_str() {
        "mono.wav" => 1,
        "stereo.wav" => 2,
        _ => panic!("unexpected path {path:?}"),
    };
    Ok(HostReply::Audio {
        path: format!("fixtures/{path}"),
        channels,
        sample_rate: 8000,
        frames: 4000,
    })
}

#[test]
fn overlapping_loop_and_one_shot_require_consistent_media_and_keep_their_buses() {
    let xml = loops()
        .replace("stereo.wav", "mono.wav")
        .replace("<numChannels>2", "<numChannels>1")
        .replace(
            "<fileStart>4.625</fileStart><looping>true",
            "<fileStart>0.125</fileStart><looping>false",
        );
    let doc = load(&xml);
    for disk in [false, true] {
        let csd = doc.compile_with_host(disk, &mut short_audio).unwrap();
        let mut voices = csd.split("diskin2\t\"fixtures/mono.wav\", 1, p4").skip(1);
        for (wrap, bus) in [(", 1\n", "ga_bluemix_0_0"), ("\n", "ga_bluemix_1_0")] {
            let voice = voices.next().unwrap().split("endin").next().unwrap();
            assert!(voice.starts_with(wrap) && voice.contains(bus), "{voice}");
        }
        assert!(voices.next().is_none());
        assert!(csd.contains("i1\t0.0\t2.25\t0.375"));
        assert!(csd.contains("i2\t1.25\t1.25\t0.125"));
    }
    for (sample_rate, frames, path) in [
        (8000, 2000, "fixtures/mono.wav"),
        (16000, 4000, "fixtures/mono.wav"),
        (8000, 4000, "different.wav"),
    ] {
        let mut second = false;
        let error = doc
            .compile_with_host(false, &mut |request| {
                if std::mem::replace(&mut second, true) {
                    Ok(HostReply::Audio {
                        path: path.into(),
                        channels: 1,
                        sample_rate,
                        frames,
                    })
                } else {
                    short_audio(request)
                }
            })
            .unwrap_err();
        assert!(
            error.message.contains("source changed during generation"),
            "{error}"
        );
    }
}

#[test]
fn looping_streams_original_mono_and_stereo_and_releases_at_clipped_end() {
    let doc = load(&loops());
    let saved = doc.project().unwrap().save_xml();
    let reopened = load(&saved);
    for disk in [false, true] {
        let csd = doc.compile_with_host(disk, &mut short_audio).unwrap();
        assert!(csd.contains("aChannel1\tdiskin2\t\"fixtures/mono.wav\", 1, p4, 1"));
        assert!(csd.contains("aChannel1, aChannel2\tdiskin2\t\"fixtures/stereo.wav\", 1, p4, 1"));
        // Both offsets exceed EOF. The first clip is entered .75 s late.
        // The second is clipped by renderEnd rather than its natural end.
        assert!(
            csd.lines().any(|line| line == "i1\t0.0\t2.25\t0.375"),
            "{csd}"
        );
        assert!(
            csd.lines().any(|line| line == "i2\t1.25\t1.25\t0.125"),
            "{csd}"
        );
        assert!(csd.contains("ga_bluemix_0_0 += aUpmix"));
        assert!(csd.contains("ga_bluemix_1_1 += aChannel2"));
        assert_eq!(
            csd,
            reopened.compile_with_host(disk, &mut short_audio).unwrap()
        );
    }
    assert_eq!(doc.project().unwrap().save_xml(), saved);
    let outside = loops()
        .replace("<renderStartTime>0.75", "<renderStartTime>5")
        .replace("<renderEndTime>3.25", "<renderEndTime>6");
    assert!(
        load(&outside)
            .compile_with_host(false, &mut |_| panic!("outside window"))
            .is_ok()
    );
}

#[test]
fn loop_phase_uses_performed_entry_time_and_exact_period_boundaries() {
    let xml = loops()
        .replace("<renderStartTime>0.75", "<renderStartTime>1.75")
        .replace(
            "</score>",
            "<timeContext><tempoMap><enabled>true</enabled><tempoPoint beat=\"0\" tempo=\"120\" curve=\"CONSTANT\"/></tempoMap></timeContext></score>",
        );
    let doc = load(&xml);
    let csd = doc.compile_with_host(false, &mut short_audio).unwrap();
    // Mono: 2.125 s into source + .875 s elapsed = six exact .5 s periods.
    // Stereo enters later at its authored nonzero position within the file.
    assert!(csd.lines().any(|line| line == "i1\t0.0\t1.25\t0"), "{csd}");
    assert!(
        csd.lines().any(|line| line == "i2\t0.25\t1.25\t0.125"),
        "{csd}"
    );
}

#[test]
fn looped_readers_stay_in_the_playback_graph_when_linked_mixer_gates_close() {
    let mut doc = load(&loops());
    let compile = |doc: &ProjectDocument| {
        let playback = doc
            .compile_playback_with_host(
                false,
                &HashMap::new(),
                CsdOptions::default(),
                &mut short_audio,
            )
            .unwrap()
            .playback;
        let gates = playback
            .mixer_gate_bindings
            .unwrap()
            .gates
            .into_iter()
            .map(|gate| gate.initial)
            .collect::<Vec<_>>();
        (playback.csd_text, gates)
    };
    let (initial, gates) = compile(&doc);
    assert_eq!(gates, [1, 1, 1]);
    let target = doc.mixer_snapshot().channels[0].id.clone();
    for (muted, solo, expected) in [
        (None, Some(true), [1, 0, 1]),
        (Some(true), Some(false), [0, 1, 1]),
    ] {
        let patch = doc.mixer_patch(MixerEdit::SetChannelGates {
            target: target.clone(),
            muted,
            solo,
        });
        let change = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
        let (csd, gates) = compile(&doc);
        assert_eq!(gates, expected);
        assert_eq!(csd.matches(", 1, p4, 1").count(), 2);
        assert_eq!(
            csd.split("<CsScore>").nth(1),
            initial.split("<CsScore>").nth(1)
        );
        doc.replay(&change.inverse).unwrap();
        assert_eq!(compile(&doc).1, [1, 1, 1]);
    }
}

#[test]
fn historical_mixer_enabled_survives_linked_tracks_history_and_reopen() {
    for enabled in [false, true] {
        let lists = format!(
            r#"<blueData><mixer enabled="{enabled}"><channels/><subChannels/></mixer></blueData>"#
        );
        let linked = XML
            .replace("<mixer ", &format!(r#"<mixer enabled="{enabled}" "#))
            .replace("<enabled>true</enabled>", "");
        for source in [lists, linked] {
            let mut doc = ProjectDocument::default();
            let report = doc.load_xml(&source, "old.blue", "old");
            assert!(report.ok, "{:?}", report.diagnostics);
            let warning = report
                .diagnostics
                .iter()
                .find(|d| d.issue.code == "P-MIXER-ENABLED")
                .unwrap();
            assert_eq!(warning.issue.severity, "warning");
            assert!(warning.issue.path.ends_with("/mixer[1]/@enabled"));
            assert_eq!(doc.mixer_snapshot().enabled, enabled);
            let saved = doc.project().unwrap().save_xml();
            if source.contains("mono-track") {
                assert!(saved.contains(r#"association="mono-track""#));
                assert!(saved.contains(r#"association="stereo-track""#));
            }
            let patch = doc.mixer_patch(MixerEdit::SetEnabled { enabled: !enabled });
            let edit = doc.submit(ProjectOperation::Mixer(patch)).unwrap().unwrap();
            assert_ne!(doc.mixer_snapshot().enabled, enabled);
            doc.replay(&edit.inverse).unwrap();
            assert_eq!(doc.project().unwrap().save_xml(), saved);
            let reopened = doc.load_xml(&saved, "saved.blue", "saved");
            assert!(reopened.ok);
            assert!(
                !reopened
                    .diagnostics
                    .iter()
                    .any(|d| d.issue.code == "P-MIXER-ENABLED")
            );
            assert_eq!(doc.mixer_snapshot().enabled, enabled);
            assert_eq!(doc.project().unwrap().save_xml(), saved);
        }
    }
}

#[test]
fn historical_mixer_enabled_refuses_invalid_or_competing_values_atomically() {
    let mut doc = load(XML);
    let saved = doc.project().unwrap().save_xml();
    let revision = doc.revision();
    let id = doc.document_id().to_owned();
    for (raw, child, code, path) in [
        ("FALSE", "false", "value", "@enabled"),
        (" false ", "false", "value", "@enabled"),
        ("1", "true", "value", "@enabled"),
        ("false", "true", "conflict", "@enabled"),
        ("true", "false", "conflict", "@enabled"),
        ("true", "invalid", "value", "enabled[1]"),
    ] {
        let bad = format!(
            r#"<blueData><mixer enabled="{raw}"><enabled>{child}</enabled></mixer></blueData>"#
        );
        let report = doc.load_xml(&bad, "bad.blue", "bad");
        assert!(!report.ok);
        let error = report.diagnostics.last().unwrap();
        assert_eq!(error.issue.code, code);
        assert!(error.issue.path.ends_with(path));
        assert_eq!(doc.document_id(), id);
        assert_eq!(doc.revision(), revision);
        assert_eq!(doc.project().unwrap().save_xml(), saved);
    }
}

#[test]
fn a_verified_mono_track_switches_pan_law_only_in_the_ordered_score() {
    use blue_data::project::{EffectEdit, MixerPanControl, MixerTap};

    let mut doc = load(XML);
    let strip = doc.mixer_snapshot().channels[0].id.clone();
    let apply = |doc: &mut ProjectDocument, edit| {
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
            .unwrap()
            .unwrap();
    };
    apply(
        &mut doc,
        MixerEdit::SetPanValue {
            target: strip.clone(),
            control: MixerPanControl::Position,
            value: 0.25,
        },
    );
    let plan = doc
        .compile_playback_with_host(
            false,
            &HashMap::new(),
            CsdOptions {
                emit_metering: true,
            },
            &mut |request| {
                let HostRequest::Audio { path } = request else {
                    panic!("{request:?}")
                };
                let channels = if path == "mono.wav" { 1 } else { 2 };
                Ok(audio(path, channels))
            },
        )
        .unwrap();
    let marker = "ga_bluemix_0_0 *= 1.4142135623730951";
    assert!(plan.playback.csd_text.contains(marker));
    let routing = doc.prepare_dynamic_mixer_routing(&plan).unwrap();
    let fixed = doc.prepare_dynamic_mixer_fallback(&plan).unwrap();
    for text in [&plan.playback.csd_text, &fixed.csd_text, &routing.csd_text] {
        assert!(text.contains(marker));
        assert!(!text.contains("blueMixerStereo"));
    }
    let cold = doc.prepare_cold_mixer_routing(&plan).unwrap();
    cold.live_state(&plan, &doc).unwrap();
    let text = &cold.csd_text;
    assert_eq!(text.matches("blueMixerStereo").count(), 1);
    let mut tail = text.as_str();
    for expected in [
        "kBlueSite = kBlueRouteSlot * 2 + 0",
        "kBlueSite = kBlueRouteSlot * 2 + 1",
        "blueMixerStereo 0, 1",
        "kBlueSmoothTopology = 1",
        marker,
        "if gk_blue_pan_mode_0 < 0.5",
        "ga_bluemix_0_0 = ga_bluemix_0_0 * kMixGateState_0",
        "kMeter_power_0 downsamp ga_bluemix_0_0",
        "if gk_blue_pan_mode_1 < 0.5",
        "if gk_blue_pan_mode_2 < 0.5",
        "if kBlueSmoothTopology == 1 then",
    ] {
        tail = tail
            .split_once(expected)
            .unwrap_or_else(|| panic!("missing {expected}"))
            .1;
    }

    for (tap, right) in [(MixerTap::Pre, "ain2"), (MixerTap::Post, "ain2 * 0.5")] {
        let mut changed = doc.clone();
        let patch = changed.mixer_patch(MixerEdit::AddEffect {
            channel: strip.clone(),
            tap,
            edits: vec![EffectEdit::Definition {
                name: "Stereo gain".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: format!("aout1 = ain1 * 0.5\naout2 = {right}"),
                comments: String::new(),
            }],
        });
        let change = changed
            .submit(ProjectOperation::Mixer(patch))
            .unwrap()
            .unwrap();
        assert!(!render(&changed, false).contains(marker));
        assert!(changed.live_mixer_routing_update(&routing).is_err());
        let mut insert = changed.live_mixer_routing_update(&cold).unwrap();
        let installed = insert
            .resolve_dynamic(&cold.dynamic_owners().unwrap(), 16, 16)
            .unwrap();
        let sites = installed.cold_placements();
        assert_eq!(sites.len(), 1);
        assert_eq!(sites[0].1, usize::from(tap == MixerTap::Post));
        let undo = changed.replay(&change.inverse).unwrap();
        let mut dry = changed.live_mixer_routing_update(&cold).unwrap();
        let removed = dry.resolve_dynamic(&installed, 16, 16).unwrap();
        assert!(removed.cold_placements().is_empty());
        changed.replay(&undo.inverse).unwrap();
        let mut restored = changed.live_mixer_routing_update(&cold).unwrap();
        let owners = restored.resolve_dynamic(&removed, 16, 16).unwrap();
        assert_eq!(owners.cold_placements(), sites);
        let channel = &changed.mixer_snapshot().channels[0];
        let entry = channel
            .pre
            .iter()
            .chain(&channel.post)
            .next()
            .unwrap()
            .id
            .clone();
        apply(
            &mut changed,
            MixerEdit::SetEntryEnabled {
                target: entry,
                enabled: false,
            },
        );
        assert!(render(&changed, false).contains(marker));
        assert!(changed.live_mixer_routing_update(&routing).is_err());
        let bypass = changed.live_mixer_routing_update(&cold).unwrap();
        assert!(!bypass.effect().processors[0].enabled);
    }
}

mod mono_admission {
    use super::*;
    use blue_data::project::{EffectEdit, EnginePlan, MixerTap, ProjectChange};
    fn compile(doc: &ProjectDocument, mono: bool) -> EnginePlan {
        doc.compile_playback_with_host(
            false,
            &HashMap::new(),
            CsdOptions::default(),
            &mut |request| {
                let HostRequest::Audio { path } = request else {
                    panic!("{request:?}")
                };
                let width = if mono && path == "mono.wav" { 1 } else { 2 };
                Ok(audio(path, width))
            },
        )
        .unwrap()
    }
    fn apply(doc: &mut ProjectDocument, edit: MixerEdit) -> ProjectChange {
        doc.submit(ProjectOperation::Mixer(doc.mixer_patch(edit)))
            .unwrap()
            .unwrap()
    }
    fn insert(channel: &str, code: &str) -> MixerEdit {
        pre_or_post(channel, code, MixerTap::Pre)
    }
    fn pre_or_post(channel: &str, code: &str, tap: MixerTap) -> MixerEdit {
        MixerEdit::AddEffect {
            channel: channel.into(),
            tap,
            edits: vec![EffectEdit::Definition {
                name: "Gain".into(),
                inputs: 2,
                outputs: 2,
                modern: true,
                code: code.into(),
                comments: String::new(),
            }],
        }
    }
    const GAIN: &str = "aout1 = ain1 * 0.5\naout2 = ain2";

    #[test]
    fn dry_routing_and_master_post_keep_automated_controls_through_mute() {
        let doc = load(&XML.replace("</score>",r#"<soundObject type="blue.soundObject.PolyObject"><soundLayer name="Automation"/></soundObject></score>"#));
        let plan = compile(&doc, true);
        let startup = doc.prepare_cold_mixer_routing(&plan).unwrap();
        let owners = startup.dynamic_owners().unwrap();
        let [mono, _, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        // The cold companion must still admit the dry routing gestures of
        // the ordinary panned graph. Adding a gain still requires a clear path.
        for edit in [
            MixerEdit::AddSubchannel {},
            MixerEdit::AddSend {
                channel: mono.id.clone(),
                tap: MixerTap::Post,
                destination: master.id.clone(),
            },
        ] {
            let mut changed = doc.clone();
            apply(&mut changed, edit);
            let mut dry = changed.live_mixer_routing_update(&startup).unwrap();
            let routed = dry.resolve_dynamic(&owners, 16, 16).unwrap();
            assert!(routed.cold_placements().is_empty());
            let channels = changed.mixer_snapshot().channels;
            assert_eq!(dry.graph().strips.len(), channels.len());
            assert_eq!(dry.graph().sends.len(), channels[0].post.len());
            let mut post_doc = changed.clone();
            apply(&mut post_doc, pre_or_post(&master.id, GAIN, MixerTap::Post));
            let ordinary = post_doc
                .live_mixer_routing_update(&doc.prepare_dynamic_mixer_routing(&plan).unwrap())
                .unwrap();
            let mut post = post_doc.live_mixer_routing_update(&startup).unwrap();
            let post_owners = post.resolve_dynamic(&routed, 16, 16).unwrap();
            assert_eq!(ordinary.effect().processors.len(), 1);
            assert_eq!(post.effect().processors.len(), 1);

            use blue_data::project::{AutomationEdit, DynamicMixerKind};
            let control = routed
                .controls()
                .iter()
                .find(|target| {
                    target.kind
                        == if channels.len() == 4 {
                            DynamicMixerKind::Level
                        } else {
                            DynamicMixerKind::Send
                        }
                })
                .unwrap();
            for (mut automated, baseline) in [(changed.clone(), &routed), (post_doc, &post_owners)]
            {
                let automation = automated.automation_snapshot();
                let target = automation
                    .parameters
                    .iter()
                    .find(|p| p.owner == control.owner && p.id == control.parameter_id)
                    .unwrap();
                let layer = automation
                    .layers
                    .iter()
                    .find(|l| l.accepts(target))
                    .unwrap()
                    .id
                    .clone();
                let patch = automated.automation_patch(
                    layer,
                    AutomationEdit::Assign {
                        owner: control.owner.clone(),
                        id: control.parameter_id.clone(),
                        enable: true,
                    },
                );
                automated
                    .submit(ProjectOperation::Automation(patch))
                    .unwrap()
                    .unwrap();
                assert!(automated.live_mixer_routing_update(&startup).is_err());
                let active = automated
                    .live_mixer_routing_with_automation(&startup, &plan)
                    .unwrap()
                    .resolve_dynamic(baseline, 16, 16)
                    .unwrap();
                assert_eq!(active.required_automation().len(), 1);
                let mut receipt = active;
                for muted in [true, false] {
                    apply(
                        &mut automated,
                        MixerEdit::SetChannelGates {
                            target: mono.id.clone(),
                            muted: Some(muted),
                            solo: None,
                        },
                    );
                    let mut gates = automated.live_mixer_routing_gates(&startup).unwrap();
                    receipt = gates.resolve_dynamic(&receipt, 16, 16).unwrap();
                    assert_eq!(gates.graph().strips[0].gate, if muted { 0. } else { 1. });
                    assert_eq!(receipt.required_automation().len(), 1);
                }
            }
            let added = apply(&mut changed, insert(&mono.id, GAIN));
            assert!(changed.live_mixer_routing_update(&startup).is_err());
            assert!(
                changed
                    .live_mixer_routing_with_automation(&startup, &plan)
                    .is_err()
            );
            changed.replay(&added.inverse).unwrap();
            let mut restored = changed.live_mixer_routing_update(&startup).unwrap();
            restored.resolve_dynamic(&routed, 16, 16).unwrap();
            assert_eq!(restored.graph(), dry.graph());
        }
    }
    #[test]
    fn mono_track_admission_excludes_unobserved_tracks_and_other_routes_even_for_unmute() {
        let stereo = load(&XML.replace("<numChannels>1", "<numChannels>2"));
        assert!(
            stereo
                .prepare_cold_mixer_routing(&compile(&stereo, false))
                .is_err()
        );

        let mut doc = load(XML);
        let plan = compile(&doc, true);
        let startup = doc.prepare_cold_mixer_routing(&plan).unwrap();
        let owners = startup.dynamic_owners().unwrap();
        let [mono, stereo, master] = doc.mixer_snapshot().channels.try_into().unwrap();
        for edit in [
            insert(&stereo.id, GAIN),
            insert(&master.id, GAIN),
            insert(&mono.id, "aout1 = ain2\naout2 = ain1"),
            insert(&mono.id, "aout1 = ain1 + ain2\naout2 = ain2"),
        ] {
            let mut changed = doc.clone();
            let undo = apply(&mut changed, edit);
            assert!(changed.live_mixer_routing_update(&startup).is_err());
            assert!(
                changed
                    .live_mixer_routing_with_automation(&startup, &plan)
                    .is_err()
            );
            let mute = apply(
                &mut changed,
                MixerEdit::SetChannelGates {
                    target: mono.id.clone(),
                    muted: Some(true),
                    solo: None,
                },
            );
            let mut close = changed.live_mixer_routing_gates(&startup).unwrap();
            let muted = close.resolve_dynamic(&owners, 16, 16).unwrap();
            assert_eq!(close.graph().strips[0].gate, 0.);
            changed.replay(&mute.inverse).unwrap();
            let mut open = changed.live_mixer_routing_gates(&startup).unwrap();
            assert!(open.resolve_dynamic(&muted, 16, 16).is_err());
            changed.replay(&undo.inverse).unwrap();
            let mut restored = changed.live_mixer_routing_gates(&startup).unwrap();
            restored.resolve_dynamic(&muted, 16, 16).unwrap();
            assert_eq!(restored.graph().strips[0].gate, 1.);
        }
        apply(&mut doc, insert(&mono.id, GAIN));
        let target = doc.mixer_snapshot().channels[0].pre[0].id.clone();
        apply(&mut doc, MixerEdit::DuplicateEffect { target });
        assert!(doc.live_mixer_routing_update(&startup).is_err());
    }
}
