use blue_data::project::{
    CompileError, CsdOptions, MeterChannelKind, ProjectDocument, RenderCsdResult,
};

const STUDY: &str = include_str!("../../../fixtures/mixer-insert-study.blue");
const METERS: CsdOptions = CsdOptions {
    emit_metering: true,
};
type Generate = fn(&ProjectDocument, CsdOptions) -> Result<RenderCsdResult, CompileError>;
const MODES: [Generate; 3] = [
    ProjectDocument::to_csd_with_options,
    ProjectDocument::to_realtime_playback_csd_with_options,
    ProjectDocument::to_blue_live_csd_with_options,
];

fn load(xml: &str) -> ProjectDocument {
    let mut doc = ProjectDocument::default();
    let report = doc.load_xml(xml, "meters.blue", "meters-test");
    assert!(report.ok, "{report:?}");
    doc
}

#[test]
fn metering_only_adds_taps_to_each_realtime_profile() {
    let doc = load(STUDY);
    let before = doc.project().unwrap().save_xml();
    let playback = doc.to_realtime_playback_csd().unwrap();
    let live = doc.to_blue_live_csd().unwrap();
    let expected = [doc.to_csd().unwrap(), playback.csd_text, live.csd_text];
    for (generate, expected) in MODES.into_iter().zip(expected) {
        let default = generate(&doc, CsdOptions::default()).unwrap();
        let metered = generate(&doc, METERS).unwrap();
        assert_eq!(default.csd_text, expected);
        assert_no_meters(default);
        let window_removed = metered.csd_text.replace(
            concat!(
                "kMeterSamples init 0\n",
                "kMeterWindow = sr / 30\n",
                "kMeterSamples += ksmps\n",
                "if kMeterSamples >= kMeterWindow then\n",
                "  kMeterTrig = 1\n",
                "  kMeterBlocks = kMeterSamples / ksmps\n",
                "  kMeterSamples = 0\n",
                "else\n",
                "  kMeterTrig = 0\n",
                "endif\n",
            ),
            "",
        );
        assert_eq!(remove_taps_and_declarations(&window_removed), expected);
        let map = metered.meter_binding_map.unwrap();
        assert_eq!(map.nchnls, 2);
        assert_eq!(
            map.entries
                .iter()
                .map(|entry| (
                    entry.kind,
                    entry.csd_key.as_str(),
                    entry.display_name.as_str(),
                    entry.channel_index
                ))
                .collect::<Vec<_>>(),
            [
                (MeterChannelKind::Source, "0", "1", Some(0)),
                (MeterChannelKind::Sub, "sub_Bus", "Bus", Some(0)),
                (MeterChannelKind::Master, "sub_Master", "Master", None),
            ]
        );
    }
    assert_eq!(doc.project().unwrap().save_xml(), before);
}

fn remove_taps_and_declarations(csd: &str) -> String {
    let mut output = String::new();
    let mut tap_open = false;
    for line in csd.split_inclusive('\n') {
        if line.starts_with("if kMeterTrig == 1 then") {
            tap_open = true;
        } else if tap_open && line == "endif\n" {
            tap_open = false;
        } else if !tap_open
            && !line.starts_with("kMeter_")
            && !line.starts_with("chn_k\t\"bm_meter_")
        {
            output.push_str(line);
        }
    }
    assert!(!tap_open);
    output
}

fn assert_no_meters(result: RenderCsdResult) {
    assert!(!result.csd_text.contains("bm_meter_"));
    assert!(!result.csd_text.contains("kMeterWindow"));
    assert!(result.meter_binding_map.is_none());
    assert!(
        serde_json::to_value(result)
            .unwrap()
            .get("meterBindingMap")
            .is_none()
    );
}

#[test]
fn disabled_mixer_and_disk_suppress_even_explicit_requests() {
    let saved_preference = STUDY.replacen(
        "<enabled>true</enabled>",
        "<enabled>true</enabled><enableMeters>true</enableMeters>",
        1,
    );
    let doc = load(&saved_preference);
    for generate in MODES {
        assert_no_meters(generate(&doc, CsdOptions::default()).unwrap());
    }
    let disk = doc.to_disk_csd_with_options(METERS).unwrap();
    assert_eq!(disk.csd_text, doc.to_disk_csd().unwrap());
    assert_no_meters(disk);

    let doc = load(&saved_preference.replacen("<enabled>true", "<enabled>false", 1));
    for generate in MODES {
        assert_no_meters(generate(&doc, METERS).unwrap());
    }
}

fn simple_project(outputs: u32, mixer_attributes: &str, sources: &str, returns: &str) -> String {
    let (before, after) = STUDY.split_once("<mixer>").unwrap();
    let (_, after) = after.split_once("</mixer>").unwrap();
    format!(
        r#"{before}<mixer {mixer_attributes}>
            <enabled>true</enabled>
            <channelList list="channels">{sources}</channelList>
            <channelList list="subChannels">{returns}</channelList>
        </mixer>{after}"#
    )
    .replacen(
        "<channels>2</channels>",
        &format!("<channels>{outputs}</channels>"),
        1,
    )
}

#[test]
fn rms_and_peak_cover_every_lane_and_have_distinct_duplicate_caption_owners() {
    let source = "<channel><name>Bus</name></channel>";
    let sub = "<channel><name>Bus</name></channel>";
    for outputs in [1, 2, 4] {
        let doc = load(&simple_project(outputs, "", source, sub));
        let result = doc.to_csd_with_options(METERS).unwrap();
        let csd = &result.csd_text;
        let map = result.meter_binding_map.unwrap();
        assert_eq!(map.nchnls, outputs);
        assert_eq!(map.entries[0].display_name, map.entries[1].display_name);
        assert_eq!(
            (
                map.entries[0].csd_key.as_str(),
                map.entries[1].csd_key.as_str()
            ),
            ("0", "sub_Bus"),
        );
        for (strip, (entry, bus)) in map
            .entries
            .iter()
            .zip(["ga_bluemix_0", "ga_bluesub_Bus", "ga_bluesub_Master"])
            .enumerate()
        {
            let key = &entry.csd_key;
            for lane in 0..outputs {
                let id = strip * outputs as usize + lane as usize;
                assert!(csd.contains(&format!(
                    "kMeter_power_{id} downsamp {bus}_{lane} * {bus}_{lane}, ksmps\n"
                )));
                assert!(csd.contains(&format!(
                    "kMeter_rms_{id} = sqrt(kMeter_sum_{id} / kMeterBlocks)\n"
                )));
                assert!(csd.contains(&format!(
                    "kMeter_peak_{id} maxk {bus}_{lane}, kMeterTrig, 1\n"
                )));
                for metric in ["rms", "peak"] {
                    let channel = format!("bm_meter_{metric}_{key}_{lane}");
                    assert!(csd.contains(&format!("chn_k\t\"{channel}\", 2\n")));
                    assert!(csd.contains(&format!("chnset kMeter_{metric}_{id}, \"{channel}\"\n")));
                }
            }
            assert!(!csd.contains(&format!("bm_meter_peak_{key}_{outputs}\"")));
        }
    }
}

#[test]
fn meters_read_after_pan_and_output_gates_with_a_soloed_send() {
    let source = r#"<channel><name>1</name><effectsChain bin="pre"><send>
        <sendChannel>Bus</sendChannel><level>1</level><enabled>true</enabled>
      </send></effectsChain></channel>"#;
    let sub = "<channel><name>Bus</name><solo>true</solo></channel>";
    let doc = load(&simple_project(2, "panningEnabled=\"true\"", source, sub));
    let rendered = doc.to_realtime_playback_csd_with_options(METERS).unwrap();
    let gates = rendered.mixer_gate_bindings.unwrap();
    assert_eq!(
        gates
            .gates
            .iter()
            .map(|gate| gate.initial)
            .collect::<Vec<_>>(),
        [1, 0, 1, 1]
    );
    let csd = &rendered.csd_text;
    let mut position = 0;
    for fragment in [
        "kMixSendGain = gk_blue_auto",
        "ga_bluesub_Bus_0\t+=\tga_bluemix_0_0 * kMixSendGain",
        "if gk_blue_pan_mode_0 < 0.5 then",
        "ga_bluemix_0_0 = ga_bluemix_0_0 * kMixGateState_1",
        "kMeter_power_0 downsamp ga_bluemix_0_0 * ga_bluemix_0_0, ksmps",
        "ga_bluesub_Master_0\t+=\tga_bluemix_0_0",
        "ga_bluesub_Bus_0 = ga_bluesub_Bus_0 * kMixGateState_2",
        "kMeter_power_2 downsamp ga_bluesub_Bus_0 * ga_bluesub_Bus_0, ksmps",
        "ga_bluesub_Master_0\t+=\tga_bluesub_Bus_0",
        "ga_bluesub_Master_0 = ga_bluesub_Master_0 * kMixGateState_3",
        "kMeter_power_4 downsamp ga_bluesub_Master_0 * ga_bluesub_Master_0, ksmps",
        "outc ga_bluesub_Master_0, ga_bluesub_Master_1",
        "clear ga_bluemix_0_0",
    ] {
        position += csd[position..]
            .find(fragment)
            .unwrap_or_else(|| panic!("Missing {fragment:?} in {}", &csd[position..]))
            + fragment.len();
    }
}

#[test]
fn crowded_prefix_skips_a_naturally_occupied_suffix_and_keeps_greedy_order() {
    let stem = "b".repeat(38);
    let mut returns = format!("<channel><name>{}_2</name></channel>", &stem[..36]);
    for i in 0..12 {
        returns.push_str(&format!("<channel><name>{stem}{i}</name></channel>"));
    }
    let doc = load(&simple_project(
        2,
        "",
        "<channel><name>1</name></channel>",
        &returns,
    ));
    let result = doc.to_csd_with_options(METERS).unwrap();
    let map = result.meter_binding_map.unwrap();
    let base = format!("sub_{stem}");
    assert_eq!(map.entries[1].csd_key, format!("{}_2", &base[..40]));
    assert_eq!(map.entries[2].csd_key, base);
    for i in 3..=13 {
        let suffix = format!("_{i}");
        assert_eq!(
            map.entries[i].csd_key,
            format!("{}{suffix}", &base[..42 - suffix.len()])
        );
    }
}

#[test]
fn excessive_meter_expansion_fails_before_emitting_taps_and_disk_still_works() {
    let sources = "<channel><name>1</name></channel>".repeat(128);
    let doc = load(&simple_project(256, "", &sources, ""));
    let err = doc.to_csd_with_options(METERS).unwrap_err();
    assert!(err.message.contains("32768 strip output lanes"), "{err:?}");
    assert_no_meters(doc.to_disk_csd_with_options(METERS).unwrap());
}

#[test]
fn colliding_aliases_keep_original_owners_after_reordering() {
    let stem = "é".repeat(12);
    let first = format!("{stem}A");
    let second = format!("{stem}B");
    let doc = load(
        &simple_project(
            1,
            "",
            "",
            &format!(
                "<channel><name>{first}</name></channel><channel><name>{second}</name><outChannel>{first}</outChannel></channel>"
            ),
        )
        .replace(
            "blueMixerOut aTone, aTone",
            &format!("blueMixerOut \"{first}\",aTone\nblueMixerOut \"{second}\",aTone * 0.5"),
        ),
    );
    let rendered = doc.to_csd_with_options(METERS).unwrap();
    let map = rendered.meter_binding_map.unwrap();
    let encoded = "e9_".repeat(12);
    let first_bus = format!("ga_bluesub__bluebus_{encoded}41_0");
    let second_bus = format!("ga_bluesub__bluebus_{encoded}42_0");
    let base = format!("sub__bluebus_{encoded}");
    let first_key = &base[..42];
    let second_key = format!("{}_2", &base[..40]);
    let keys = [(first_key, first.as_str()), (&second_key, second.as_str())];
    for (index, (key, display_name)) in keys.into_iter().enumerate() {
        let entry = &map.entries[index];
        assert_eq!(entry.channel_index, Some(index));
        assert_eq!(entry.display_name, display_name);
        assert_eq!(entry.csd_key, key);
        assert_eq!(entry.csd_key.len(), 42);
    }

    let csd = rendered.csd_text;
    assert!(csd.contains(&format!("{first_bus} += aTone\n")));
    assert!(csd.contains(&format!("{second_bus} += aTone * 0.5\n")));
    let before = csd
        .find(&format!("chn_k\t\"bm_meter_peak_{first_key}_0\", 2"))
        .unwrap();
    let after = csd
        .find(&format!("chn_k\t\"bm_meter_peak_{second_key}_0\", 2"))
        .unwrap();
    assert!(before < after);
    let mut position = after;
    for fragment in [
        format!("kMeter_power_0 downsamp {second_bus} * {second_bus}, ksmps"),
        format!("chnset kMeter_peak_0, \"bm_meter_peak_{second_key}_0\""),
        format!("{first_bus}\t+=\t{second_bus}"),
        format!("kMeter_power_1 downsamp {first_bus} * {first_bus}, ksmps"),
        format!("chnset kMeter_peak_1, \"bm_meter_peak_{first_key}_0\""),
    ] {
        position += csd[position..]
            .find(&fragment)
            .unwrap_or_else(|| panic!("Missing {fragment:?}"))
            + fragment.len();
    }
}
