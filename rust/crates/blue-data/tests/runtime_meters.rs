use blue_data::project::{CsdOptions, HostReply, HostRequest, ProjectDocument};

const PARAMETER_MIXER: &str = include_str!("../../../fixtures/scheduled-parameter-mixer.blue");
const PIANO_ROLL: &str = include_str!("../../../fixtures/scheduled-piano-roll.blue");
const SINE: &str = include_str!("../../../fixtures/sine.blue");
const TRACK: &str = include_str!("../../../fixtures/scheduled-track-media.blue");
const CLIPS: &str = include_str!("../../blue-host/tests/fixtures/clips-launcher.blue");

const METERS: CsdOptions = CsdOptions {
    emit_metering: true,
};

fn load(xml: &str) -> ProjectDocument {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(xml, "meters.blue", "runtime-meters");
    assert!(report.ok, "{report:?}");
    document
}

fn ordinary_map(document: &ProjectDocument) -> blue_data::project::MeterBindingMap {
    document
        .to_csd_with_options(METERS)
        .or_else(|_| {
            document.compile_with_host_audio_layout_and_options(
                false,
                false,
                &Default::default(),
                METERS,
                &mut audio_source,
            )
        })
        .unwrap()
        .meter_binding_map
        .unwrap()
}

fn audio_source(request: HostRequest) -> Result<HostReply, String> {
    let HostRequest::Audio { path } = request else {
        panic!("{request:?}");
    };
    assert_eq!(path, "source.wav");
    Ok(HostReply::Audio {
        path: "/verified/source.wav".into(),
        channels: 2,
        sample_rate: 32000,
        frames: 9600,
    })
}

fn assert_meter_taps(csd: &str, keys: &[&str], lanes: u32) {
    for key in keys {
        for lane in 0..lanes {
            for metric in ["rms", "peak"] {
                assert!(
                    csd.contains(&format!("chn_k\t\"bm_meter_{metric}_{key}_{lane}\", 2\n")),
                    "missing {metric} lane {lane} of {key}"
                );
            }
        }
    }
}

#[test]
fn metered_scheduled_startup_carries_the_ordinary_binding_map() {
    let document = load(PARAMETER_MIXER);
    let plain = document.prepare_scheduled_score().unwrap();
    let metered = document.prepare_scheduled_score_with(true).unwrap();
    let expected = ordinary_map(&document);
    assert_eq!(
        expected
            .entries
            .iter()
            .map(|entry| entry.csd_key.as_str())
            .collect::<Vec<_>>(),
        ["0", "sub_Master"]
    );
    assert_eq!(metered.startup.meter_binding_map, Some(expected));
    assert_meter_taps(&metered.startup.csd_text, &["0", "sub_Master"], 2);
    assert!(plain.startup.meter_binding_map.is_none());
    assert!(!plain.startup.csd_text.contains("bm_meter_"));
    assert_ne!(metered.startup.csd_text, plain.startup.csd_text);
    assert_ne!(
        metered.startup_dependency_signature,
        plain.startup_dependency_signature
    );
}

#[test]
fn metered_live_input_carries_the_ordinary_binding_map() {
    let document = load(PARAMETER_MIXER);
    let plain = document.prepare_live_input().unwrap();
    let metered = document.prepare_live_input_with(true).unwrap();
    let expected = ordinary_map(&document);
    assert_eq!(metered.startup.meter_binding_map, Some(expected));
    assert_meter_taps(&metered.startup.csd_text, &["0", "sub_Master"], 2);
    assert!(plain.startup.meter_binding_map.is_none());
    assert_ne!(
        metered.startup_dependency_signature,
        plain.startup_dependency_signature
    );
    let (score, _plan) = document.prepare_live_input_plan_with(true).unwrap();
    assert_eq!(
        score.startup.meter_binding_map,
        metered.startup.meter_binding_map
    );
}

#[test]
fn metered_track_startup_carries_the_ordinary_binding_map() {
    let xml = TRACK.replace("<enabled>false</enabled>", "<enabled>true</enabled>");
    let document = load(&xml);
    let plain = document.prepare_track_score(&mut audio_source).unwrap();
    let metered = document
        .prepare_track_score_with(&mut audio_source, true)
        .unwrap();
    let expected = ordinary_map(&document);
    let keys: Vec<String> = expected
        .entries
        .iter()
        .map(|entry| entry.csd_key.clone())
        .collect();
    assert_eq!(metered.startup.meter_binding_map, Some(expected));
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    assert_meter_taps(&metered.startup.csd_text, &keys, 2);
    assert!(plain.startup.meter_binding_map.is_none());
    assert_ne!(metered.startup.csd_text, plain.startup.csd_text);
    assert_ne!(
        metered.startup_dependency_signature,
        plain.startup_dependency_signature
    );
}

#[test]
fn metering_requests_with_no_enabled_mixer_stay_byte_identical() {
    let document = load(SINE);
    for shared in [false, true] {
        let plain = document.to_runtime_score_csd(shared).unwrap();
        let metered = document.to_runtime_score_csd_with(shared, true).unwrap();
        assert_eq!(metered.startup.csd_text, plain.startup.csd_text);
        assert_eq!(
            metered.startup_dependency_signature,
            plain.startup_dependency_signature
        );
        assert!(metered.startup.meter_binding_map.is_none());
        assert!(!metered.startup.csd_text.contains("bm_meter_"));
    }
    let clips = load(CLIPS);
    let plain = clips.prepare_clip_score().unwrap();
    let metered = clips.prepare_clip_score_with(true).unwrap();
    assert_eq!(metered.startup.csd_text, plain.startup.csd_text);
    assert!(metered.startup.meter_binding_map.is_none());

    let muted =
        load(&PARAMETER_MIXER.replacen("<enabled>true</enabled>", "<enabled>false</enabled>", 1));
    let plain = muted.prepare_scheduled_score().unwrap();
    let metered = muted.prepare_scheduled_score_with(true).unwrap();
    assert_eq!(metered.startup.csd_text, plain.startup.csd_text);
    assert_eq!(
        metered.startup_dependency_signature,
        plain.startup_dependency_signature
    );
    assert!(metered.startup.meter_binding_map.is_none());
    assert!(!metered.startup.csd_text.contains("bm_meter_"));
}

#[test]
fn stock_candidate_without_a_mixer_ignores_a_metering_request() {
    let document = load(SINE);
    let plan = document.to_realtime_engine_plan().unwrap();
    let plain = document.prepare_stock_score(&plan).unwrap();
    let metered = document.prepare_stock_score_with(&plan, true).unwrap();
    assert_eq!(metered.plan.playback.csd_text, plain.plan.playback.csd_text);
    assert!(metered.plan.playback.meter_binding_map.is_none());
}

#[test]
fn stock_candidate_refuses_an_enabled_mixer_with_or_without_metering() {
    let mixed = load(PARAMETER_MIXER);
    let metered_plan = mixed
        .compile_playback_with_host(true, &Default::default(), METERS, &mut |_| {
            panic!("no host services are expected for this project")
        })
        .unwrap();
    assert!(metered_plan.playback.meter_binding_map.is_some());
    let plain_error = mixed.prepare_stock_score(&metered_plan).unwrap_err();
    let metered_error = mixed
        .prepare_stock_score_with(&metered_plan, true)
        .unwrap_err();
    assert!(plain_error.message.contains("track-free pass"));
    assert_eq!(metered_error.message, plain_error.message);
}

#[test]
fn an_unmetered_live_orchestra_replacement_keeps_its_metering_decision() {
    let document = load(PIANO_ROLL);
    let plain = document.prepare_live_orchestra().unwrap();
    let metered = document.prepare_live_orchestra_with(true).unwrap();
    // Without a mixer both startups are identical; the decision still
    // belongs to the plan so a replacement can never mix them.
    assert_eq!(
        metered.score().startup.csd_text,
        plain.score().startup.csd_text
    );
    assert!(plain.check_replacement(&metered, plain.score()).is_err());
    assert!(metered.check_replacement(&plain, plain.score()).is_err());
    assert!(plain.check_replacement(&plain, plain.score()).is_ok());
    let note_move = metered.note_move_score(&document).unwrap();
    assert_eq!(note_move.startup.csd_text, metered.score().startup.csd_text);
}

#[test]
fn only_the_launcher_plays_an_enabled_mixer_on_a_shared_clock() {
    // The Score graph admits one dry source strip, so reuse that fixture's mixer.
    let start = PARAMETER_MIXER.find("<mixer ").unwrap();
    let end = PARAMETER_MIXER.find("</mixer>").unwrap() + "</mixer>".len();
    let mixer = PARAMETER_MIXER[start..end].replacen(
        "<enabled>true</enabled>",
        "<enabled>true</enabled><enableMeters>true</enableMeters>",
        1,
    );
    let metered_clips = load(
        &CLIPS
            .replacen("<score>\n", &format!("{mixer}\n<score>\n"), 1)
            .replace("outs aTone, aTone", "blueMixerOut aTone, aTone"),
    );
    assert!(metered_clips.realtime_meter_dimensions().is_some());
    let mixed = load(PARAMETER_MIXER);

    let plain = mixed.to_runtime_score_csd(true).unwrap_err();
    assert!(
        plain.message.contains("Scheduler mixer automation"),
        "{}",
        plain.message
    );
    assert_eq!(
        mixed
            .to_runtime_score_csd_with(true, true)
            .unwrap_err()
            .message,
        plain.message
    );
    // The launcher plays the mixer, metered on request.
    let plain = metered_clips.prepare_clip_score().unwrap();
    assert!(plain.startup.meter_binding_map.is_none());
    let metered = metered_clips.prepare_clip_score_with(true).unwrap();
    assert!(metered.startup.meter_binding_map.is_some());
}
