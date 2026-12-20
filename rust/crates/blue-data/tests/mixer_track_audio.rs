use blue_data::project::{CsdOptions, HostReply, HostRequest, ProjectDocument};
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
    let error = doc
        .compile_with_host_audio_layout(true, false, &seed, &mut |_| Err("denied".into()))
        .unwrap_err();
    assert!(error.message.contains("denied: mono.wav"));
}

#[test]
fn unsupported_audio_and_output_preserve_diagnostics() {
    for change in ["<looping>true</looping>", "<fadeIn>0.1</fadeIn>"] {
        let xml = XML.replacen("<looping>false</looping>", change, 1);
        let error = load(&xml)
            .compile_with_host(false, &mut |_| panic!("unsupported clip dispatched"))
            .unwrap_err();
        assert!(
            error.message.contains("fades, excerpts or looping"),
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
