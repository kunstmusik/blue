use super::*;
use crate::engine::audio_io::MAX_REPORT_BYTES;
use serde_json::{Value, json};
use std::path::PathBuf;

fn probe(features: &[&str]) -> Value {
    json!({
        "schemaVersion": 1,
        "engine": {
            "schemaVersion": 1, "engineVersion": "0.1.0", "protocolVersion": 2,
            "features": features
        },
        "csound": {"major": 7, "message": "Csound ready"},
        "ready": true
    })
}

fn listing(opcodes: Value) -> Value {
    let mut value = probe(&["csound-probe-v1", CAPABILITY]);
    value["opcodes"] = opcodes;
    value
}

fn oscili() -> Value {
    json!({"name": "oscili", "outputs": "a", "inputs": "kkjo", "deprecated": false})
}

/// The arguments and output limit of one engine call.
type Call = (Vec<String>, usize);

/// Runs `list` against canned reports and records each call.
fn run(reports: &[Value]) -> (Result<Vec<Opcode>, String>, Vec<Call>) {
    let mut calls = Vec::new();
    let mut reports = reports.iter();
    let engine: PathBuf = std::env::temp_dir().join("blue-engine");
    let result = list(&engine, None, |command, limit| {
        let args = command.get_args().map(|a| a.to_string_lossy().into_owned());
        calls.push((args.collect(), limit));
        match reports.next() {
            Some(report) => Ok(report.to_string().into_bytes()),
            None => Err("Engine check cancelled.".into()),
        }
    });
    (result, calls)
}

#[test]
fn listing_follows_the_capability_probe() {
    let ordinary = probe(&["csound-probe-v1", CAPABILITY]);
    let (result, calls) = run(&[ordinary, listing(json!([oscili()]))]);
    assert_eq!(result.unwrap()[0].inputs, "kkjo");
    assert_eq!(
        calls,
        [
            (
                vec!["--probe-csound".into(), "--json".into()],
                MAX_REPORT_BYTES
            ),
            (
                vec!["--probe-csound".into(), "--json".into(), "--opcodes".into()],
                MAX_OPCODE_REPORT_BYTES
            ),
        ]
    );
}

#[test]
fn an_older_or_unready_engine_is_never_asked_for_the_list() {
    let (result, calls) = run(&[probe(&["csound-probe-v1"])]);
    assert!(result.unwrap_err().contains(CAPABILITY));
    assert_eq!(calls.len(), 1);

    let mut unready = probe(&["csound-probe-v1", CAPABILITY]);
    unready["ready"] = json!(false);
    unready["csound"]["message"] = json!("Csound not found");
    let (result, calls) = run(&[unready]);
    assert_eq!(result.unwrap_err(), "Csound not found");
    assert_eq!(calls.len(), 1);

    let (result, calls) = run(&[]);
    assert_eq!(result.unwrap_err(), "Engine check cancelled.");
    assert_eq!(calls.len(), 1);
}

#[test]
fn errors_and_malformed_lists_are_rejected_whole() {
    let mut failed = probe(&["csound-probe-v1", CAPABILITY]);
    failed["opcodesError"] = json!("Failed to list opcodes");
    let check = |value: &Value| decode(value.to_string().as_bytes());
    assert_eq!(check(&failed).unwrap_err(), "Failed to list opcodes");

    let mut incomplete = oscili();
    incomplete.as_object_mut().unwrap().remove("deprecated");
    let mut unnamed = oscili();
    unnamed["name"] = json!("");
    let mut control = oscili();
    control["inputs"] = json!("k\n");
    for bad in [incomplete, unnamed, control, json!("oscili")] {
        assert!(check(&listing(json!([oscili(), bad]))).is_err());
    }
    assert!(check(&listing(json!([]))).is_err());
    assert!(check(&probe(&[CAPABILITY])).is_err());
    let mut schema = listing(json!([oscili()]));
    schema["schemaVersion"] = json!(2);
    assert!(check(&schema).is_err());
    let truncated = listing(json!([oscili()])).to_string();
    assert!(decode(&truncated.as_bytes()[..truncated.len() - 2]).is_err());
}

#[test]
fn listing_has_its_own_size_limit() {
    let mut bytes = listing(json!([oscili()])).to_string().into_bytes();
    bytes.resize(MAX_REPORT_BYTES + 1, b' ');
    assert!(decode(&bytes).is_ok());
    bytes.resize(MAX_OPCODE_REPORT_BYTES + 1, b' ');
    assert!(decode(&bytes).unwrap_err().contains("size limit"));
}

#[test]
#[ignore = "requires BLUE_ENGINE_PATH and shared-host Csound, no audio stream"]
fn installed_engine_lists_opcodes() {
    let engine = PathBuf::from(std::env::var_os("BLUE_ENGINE_PATH").expect("BLUE_ENGINE_PATH"));
    let opcodes = list(&engine, None, |mut command, limit| {
        let output = command.output().map_err(|error| error.to_string())?;
        assert!(output.stdout.len() <= limit);
        Ok(output.stdout)
    })
    .unwrap();
    assert!(
        opcodes
            .iter()
            .any(|o| o.name == "oscili" && o.outputs == "a")
    );

    let missing = engine.with_file_name("no-such-csound-library");
    let error = list(&engine, Some(&missing), |mut command, _| {
        Ok(command.output().map_err(|error| error.to_string())?.stdout)
    })
    .unwrap_err();
    assert!(!error.is_empty());
}
