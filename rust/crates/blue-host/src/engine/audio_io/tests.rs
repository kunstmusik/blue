use super::*;
use serde_json::{Value, json};
use std::path::PathBuf;

fn report() -> Value {
    json!({
        "schemaVersion": 1,
        "engine": {
            "schemaVersion": 1, "engineVersion": "0.1.0", "protocolVersion": 2,
            "features": ["csound-probe-v1", "csound-io-v1"]
        },
        "csound": {"requestedPath": null, "loadedPath": "/lib/Csound", "major": 7, "message": "Csound ready"},
        "audioModules": [{"kind": "audio", "name": "alsa"}],
        "selectedAudioModule": "alsa",
        "audioOutputs": [{
            "kind": "audio", "direction": "output", "module": "alsa", "deviceId": "dac:hw:1,0",
            "displayName": "Interface", "interfaceName": "ALSA", "maxChannels": 4
        }],
        "ready": true
    })
}

#[test]
fn realtime_options_accept_device_selectors_only() {
    assert_eq!(RealtimeOutput::default().options().unwrap(), ["-odac"]);
    let mut output = RealtimeOutput {
        module: Some("alsa".into()),
        device: "dac:hw:1,0".into(),
        identity: Some(super::OutputIdentity {
            display_name: "Interface".into(),
            interface_name: Some("ALSA".into()),
            max_channels: Some(4),
        }),
    };
    assert_eq!(
        output.options().unwrap(),
        ["-+rtaudio=alsa", "-odac:hw:1,0"]
    );
    for invalid in [
        "adc1",
        "tone.wav",
        "dac/foo.wav",
        "dac:../foo.wav",
        "dac1 -n",
        "dac:",
        "dacḋ",
    ] {
        output.device = invalid.into();
        assert!(output.options().is_err(), "{invalid}");
    }
    output.device = "dac3".into();
    output.module = Some("alsa\n-b8".into());
    assert!(output.options().is_err());
    output.module = None;
    assert!(output.options().is_err());
}

#[test]
fn reports_keep_missing_choices_and_authenticate_direction_and_protocol() {
    let query = RuntimeQuery::AudioDevices;
    let mut value = report();
    let decode = |value: &Value| query.decode(value.to_string().as_bytes());
    let audio = decode(&value).unwrap();
    let mut selected = RealtimeOutput {
        module: Some("alsa".into()),
        device: "dac:hw:1,0".into(),
        identity: Some(super::OutputIdentity {
            display_name: "Interface".into(),
            interface_name: Some("ALSA".into()),
            max_channels: Some(4),
        }),
    };
    selected.check_availability(&audio).unwrap();
    for field in ["displayName", "interfaceName"] {
        let mut replaced = value.clone();
        replaced["audioOutputs"][0][field] = json!("Reassigned");
        assert!(
            selected
                .check_availability(&decode(&replaced).unwrap())
                .is_err()
        );
    }
    let mut replaced = value.clone();
    replaced["audioOutputs"][0]["maxChannels"] = json!(8);
    assert!(
        selected
            .check_availability(&decode(&replaced).unwrap())
            .is_err()
    );
    selected.device = "dac7".into();
    assert!(
        selected
            .check_availability(&audio)
            .unwrap_err()
            .contains("dac7")
    );
    value["audioOutputs"][0]["direction"] = json!("input");
    assert!(decode(&value).is_err());
    value["audioOutputs"] = json!([]);
    value["ready"] = json!(false);
    value["selectedAudioModule"] = Value::Null;
    value["diagnostics"] = json!(["Audio module is unavailable: previous"]);
    let absent = decode(&value).unwrap();
    assert_eq!(absent.audio_modules[0].name, "alsa");
    assert!(
        selected
            .check_availability(&absent)
            .unwrap_err()
            .contains("previous")
    );
    value["engine"]["features"] = json!(["csound-probe-v1"]);
    assert!(matches!(
        decode(&value),
        Err(EngineError::UnsupportedCapability(_))
    ));
    value["engine"]["protocolVersion"] = json!(1);
    assert!(
        RuntimeQuery::Check
            .decode(value.to_string().as_bytes())
            .is_err()
    );
    assert!(query.decode(b"invalid").is_err());
    assert!(query.decode(&vec![b' '; MAX_REPORT_BYTES + 1]).is_err());
}

#[test]
fn probes_use_exact_native_path_and_separate_arguments() {
    let directory = std::env::temp_dir();
    let engine: PathBuf = directory.join("Blue Engine");
    let library = directory.join("Csound runtime");
    let args = RuntimeQuery::AudioDevices
        .command(&engine, Some(&library), Some("pa_cb"))
        .unwrap();
    assert_eq!(args.get_program(), engine.as_os_str());
    assert_eq!(
        args.get_args().collect::<Vec<_>>(),
        [
            "--list-io".as_ref(),
            "--json".as_ref(),
            "--csound-library".as_ref(),
            library.as_os_str(),
            "--audio-module".as_ref(),
            "pa_cb".as_ref()
        ]
    );
    assert!(
        RuntimeQuery::Check
            .command(&engine, Some(Path::new("relative")), None)
            .is_err()
    );
    assert!(
        RuntimeQuery::Check
            .command(Path::new("relative"), None, None)
            .is_err()
    );
}
