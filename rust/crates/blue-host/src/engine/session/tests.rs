#[cfg(unix)]
mod meters;
#[cfg(unix)]
mod mixer;
#[cfg(unix)]
mod orchestra_owner;
#[cfg(unix)]
mod pause_audition;
#[cfg(unix)]
mod routing;
use super::*;
#[cfg(unix)]
use crate::engine::{
    AutomationUpdate, Control, Curve, CurveKind, DeliveryError, EngineSession, Pass,
};
#[cfg(not(unix))]
use crate::engine::{EngineSession, Pass};
#[cfg(unix)]
use std::{
    io::{Read, Write},
    os::unix::{fs::PermissionsExt, net::UnixStream},
};

fn pass(id: u64) -> Pass {
    Pass {
        document: "host-test".into(),
        revision: 1,
        id,
    }
}

#[cfg(unix)]
fn zmq_library() -> PathBuf {
    std::env::var_os("BLUE_ZMQ_LIBRARY")
        .map(PathBuf::from)
        .expect("supply absolute BLUE_ZMQ_LIBRARY")
}

fn orchestra() -> String {
    "sr=48000\nksmps=32\nnchnls=2\n0dbfs=1\ninstr 1\nendin\n".into()
}

fn program() -> EngineProgram {
    EngineProgram {
        orchestra: orchestra(),
        score: "i1 0 0.06\ne".into(),
        channels: vec![],
    }
}

#[test]
fn cancellation_and_invalid_paths_fail_before_loading() {
    let config = EngineConfig::new("/missing/blue-engine".into(), "/missing/zmq".into());
    config.cancelled.store(true, Ordering::Release);
    assert!(matches!(
        EngineSession::start(config, pass(1), program()),
        Err(EngineError::Cancelled)
    ));

    let config = EngineConfig::new("relative-engine".into(), "/missing/zmq".into());
    assert!(matches!(
        EngineSession::start(config, pass(1), program()),
        Err(EngineError::InvalidInput(_))
    ));
}

#[cfg(unix)]
fn script_path(private: &Private, name: &str, body: &str) -> PathBuf {
    let script = private.dir.join(name);
    fs::write(&script, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    script
}

// This harness becomes a deliberately small owned REP/PUB child when the
// opt-in tests below exec its unit test binary as the supplied engine.
#[cfg(unix)]
#[test]
fn scripted_peer() {
    let Ok(mode) = std::env::var("BLUE_ENGINE_SCRIPTED_PEER") else {
        return;
    };
    let arguments = |name| CString::new(std::env::var(name).unwrap()).unwrap();
    let api = Api::load(&PathBuf::from(
        std::env::var_os("BLUE_ENGINE_SCRIPTED_ZMQ").unwrap(),
    ))
    .unwrap();
    let context = api.context().unwrap();
    let endpoint = arguments("BLUE_ENGINE_SCRIPTED_CONTROL");
    let mut secret = [0; 41];
    let server = if endpoint.to_bytes().starts_with(b"tcp://") && mode != "plaintext" {
        let mut pipe = std::io::stdin().lock();
        pipe.read_exact(&mut secret[..40]).unwrap();
        let mut client = [0; 40];
        pipe.read_exact(&mut client).unwrap();
        assert!(client.iter().all(u8::is_ascii_graphic));
        assert!(pipe.read(&mut [0]).unwrap() == 0);
        Some(&secret)
    } else {
        None
    };
    let control = context.test_binder(4, &endpoint, server);
    let events = context.test_binder(1, &arguments("BLUE_ENGINE_SCRIPTED_PUB"), server);
    let trace_path = PathBuf::from(std::env::var_os("BLUE_ENGINE_SCRIPTED_TRACE").unwrap());
    fs::write(
        trace_path.with_extension("control"),
        arguments("BLUE_ENGINE_SCRIPTED_CONTROL").to_bytes(),
    )
    .unwrap();
    let mut trace = File::create(&trace_path).unwrap();
    let launch = std::env::var("BLUE_ENGINE_SCRIPTED_NAME").unwrap();
    let mut state_requests = 0;
    let mut writes = 0;
    let mut queries = 0;
    let mut batch_writes = 0;
    let mut automation_writes = 0;
    let mut automation_id = 0;
    let mut batch_creates = 0;
    let mut deletions = 0;
    let mut evaluations = 0;
    let mut scheduled = SharedScript::default();
    let mut orchestra_owner = orchestra_owner::Script::default();
    let mut pause_audition = pause_audition::Script::default();
    let mut mixer = mixer::Script::default();
    let mut routing = routing::Script::default();
    let mut meters = meters::Script::default();
    let mut writer = Vec::new();
    let mut bytes = vec![0; 65536];
    loop {
        let Some(n) = control.recv(&mut bytes).unwrap() else {
            thread::sleep(if mode.starts_with("automation-read-") {
                Duration::from_millis(1)
            } else {
                TICK
            });
            continue;
        };
        assert!(n >= 5);
        let code = bytes[0];
        trace.write_all(&[code]).unwrap();
        // The meter Park scenario drives a Clips session, which the shared
        // script only recognizes by its own mode prefix.
        let script_mode = if mode == "meters-park" || mode == "meters-transition" {
            "clips-audition-park"
        } else {
            mode.as_str()
        };
        if code == 2 && mode == "lost" {
            loop {
                thread::sleep(POLL)
            }
        }
        // Natural completion changes the run with no command.
        let completion = trace_path.with_extension("complete");
        let completing = fs::read_to_string(&completion)
            .ok()
            .filter(|_| mode == "meters-transition" && code == 0x38)
            .and_then(|end| end.parse().ok());
        if let Some(end) = completing {
            fs::remove_file(&completion).unwrap();
            pause_audition.complete(end);
        }
        let (status, payload) = match code {
            9 if mode.starts_with("meters-orchestra") => (0, orchestra_owner::capabilities(&mode)),
            0x50..=0x54 if mode.starts_with("meters-orchestra") => (
                0,
                orchestra_owner.reply(&mode, code, &bytes[5..n], pause_audition.revision()),
            ),
            9 if mode == "meters-transition" => {
                let mut capabilities: serde_json::Value =
                    serde_json::from_slice(&pause_audition::capabilities(script_mode)).unwrap();
                let features = capabilities["features"].as_array_mut().unwrap();
                features.push("project-input-v1".into());
                (0, serde_json::to_vec(&capabilities).unwrap())
            }
            9 if mode.starts_with("scheduled-pause")
                || mode.starts_with("clips-audition-")
                || mode.starts_with("meters-") =>
            {
                (0, pause_audition::capabilities(script_mode))
            }
            0x36..=0x38 | 0x65..=0x67
                if mode.starts_with("scheduled-pause")
                    || mode.starts_with("clips-audition-")
                    || mode.starts_with("meters-") =>
            {
                (0, pause_audition.reply(script_mode, code, &bytes[5..n]))
            }
            0x36..=0x38 if mode.starts_with("routing-gain-automated-shared-") => {
                (0, pause_audition.reply("clips-audition-park", code, &bytes[5..n]))
            }
            9 if mode.starts_with("routing-") => (0, routing::capabilities(&mode)),
            0x45..=0x4c if mode.starts_with("routing-") => {
                (0, routing.reply(&mode, code, &bytes[5..n]))
            }
            9 if mode.starts_with("mixer-") => (0, mixer::capabilities(mode != "mixer-old")),
            0x40..=0x44 if mode.starts_with("mixer-") => (0, mixer.reply(&mode, code, &bytes[5..n])),
            9 if mode.starts_with("automation-read-") => {
                let mut capabilities: serde_json::Value =
                    serde_json::from_str(protocol::CAPABILITIES).unwrap();
                let features = capabilities["features"].as_array_mut().unwrap();
                features.push("ordinary-terminal-v1".into());
                if mode != "automation-read-disabled" {
                    features.push("batch-channels-v1".into());
                }
                features.push("batch-gate-writes-v1".into());
                (0, serde_json::to_vec(&capabilities).unwrap())
            }
            8 if mode.starts_with("routing-gain-automated-") => {
                (0, routing.gain_state(&mode))
            }
            8 if mode.starts_with("automation-read-") => {
                state_requests += 1;
                let frames = (state_requests - 1) * 32;
                let pass = if mode == "automation-read-stale" && state_requests == 3 {2} else {1};
                (0, format!(r#"{{"state":"running","stopReason":"none","engineCreated":true,"running":true,"sampleFrames":{frames},"sampleRate":48000,"ksmps":32,"sequence":4,"passId":{pass},"lastError":""}}"#).into_bytes())
            }
            0x15 if mode.starts_with("automation-read-") => {
                if matches!(mode.as_str(), "automation-read-late" | "automation-read-cancel") {
                    // Release only after the optional read has given up.
                    while !trace_path.with_extension("release").exists() {
                        thread::sleep(TICK);
                    }
                }
                match mode.as_str() {
                    "automation-read-rejected" => (1, b"missing channel".to_vec()),
                    "automation-read-invalid" => (0, vec![1, 0]),
                    _ => {
                        let values: &[f64] = match &bytes[5..n] {
                            b"\x02\0\x03\0two\x03\0one" => &[62., 41.],
                            b"\x01\0\x03\0one" => &[41.],
                            _ => panic!("unexpected parameter batch"),
                        };
                        let mut reply = (values.len() as u16).to_le_bytes().to_vec();
                        for value in values {
                            reply.extend(value.to_le_bytes());
                        }
                        (0, reply)
                    }
                }
            }
            9 if mode == "bad-meter" => (0,protocol::CAPABILITIES.replace("\"engine-state-v1\"", "\"engine-state-v1\",\"ordinary-terminal-v1\",\"ordinary-meter-windows-v1\"").into_bytes()),
            8 if mode == "bad-meter" => {
                state_requests += 1;
                let frames=state_requests*32;
                (0, format!(r#"{{"state":"running","stopReason":"none","engineCreated":true,"running":true,"sampleFrames":{frames},"sampleRate":48000,"ksmps":32,"sequence":4,"passId":1,"lastError":""}}"#).into_bytes())
            }
            0x0d if mode == "bad-meter" => (0,vec![1,2]),
            9 if mode.starts_with("scheduled-evaluate-") => {
                let mut capabilities: serde_json::Value =
                    serde_json::from_str(protocol::CAPABILITIES).unwrap();
                let features = capabilities["features"].as_array_mut().unwrap();
                features.push("runtime-score-shared-v1".into());
                features.push("project-input-v1".into());
                if mode != "scheduled-evaluate-old" {
                    features.push("project-evaluate-v1".into());
                }
                (0, serde_json::to_vec(&capabilities).unwrap())
            }
            0x64 if mode.starts_with("scheduled-evaluate-") => {
                let mut receipt = bytes[5..n].to_vec();
                assert_eq!(receipt.len(), 25);
                assert_eq!(receipt[0], 1);
                assert_eq!(SharedScript::integer(&receipt, 1), scheduled.owner);
                receipt.extend_from_slice(&0_u16.to_le_bytes());
                (0, receipt)
            }
            0x63 if mode.starts_with("scheduled-evaluate-") => {
                evaluations += 1;
                let payload = &bytes[5..n];
                let mut receipt = payload[..25].to_vec();
                assert_eq!(receipt[0], 1);
                assert_eq!(SharedScript::integer(&receipt, 1), scheduled.owner);
                assert_eq!(SharedScript::integer(&receipt, 9), 23);
                assert_eq!(SharedScript::integer(&receipt, 17), evaluations);
                assert_eq!(payload[25], (evaluations - 1) as u8);
                assert_eq!(&payload[30..], b"; explicit source\r\n");
                assert_eq!(
                    u32::from_le_bytes(payload[26..30].try_into().unwrap()) as usize,
                    payload.len() - 30
                );
                if mode == "scheduled-evaluate-stale" {
                    receipt[17] ^= 0x04;
                }
                if matches!(mode.as_str(), "scheduled-evaluate-lost" | "scheduled-evaluate-cancelled") {
                    thread::sleep(Duration::from_secs(2));
                }
                receipt.extend_from_slice(&[8 - payload[25], 1]);
                receipt.extend_from_slice(&64_u64.to_le_bytes());
                receipt.extend_from_slice(&0_u32.to_le_bytes());
                (0, receipt)
            }
            9 if mode.starts_with("scheduled-") || mode == "stock-old" => (
                0,
                protocol::CAPABILITIES.replace(
                    r#""batch-automations-v1""#,
                    r#""batch-automations-v1","runtime-score-shared-v1""#,
                ).into_bytes(),
            ),
            9 if mode.starts_with("stock-") => (
                0,
                protocol::CAPABILITIES.replace(
                    r#""batch-automations-v1""#,
                    r#""batch-automations-v1","runtime-score-shared-v1","runtime-score-shared-stock-v1""#,
                ).into_bytes(),
            ),
            0x36..=0x38 if mode.starts_with("scheduled-") || mode.starts_with("stock-") => {
                (0, scheduled.reply(&mode, code, &bytes[5..n]))
            }
            9 if mode == "automation-no-batch" => (
                0,
                protocol::CAPABILITIES
                    .replace("batch-automations-v1", "missing")
                    .into_bytes(),
            ),
            9 if mode == "no-state" => (
                0,
                protocol::CAPABILITIES
                    .replace("engine-state-v1", "missing")
                    .into_bytes(),
            ),
            9 if mode.starts_with("ordered-") || mode == "legacy-gates" => {
                let mut capabilities: serde_json::Value =
                    serde_json::from_str(protocol::CAPABILITIES).unwrap();
                let features = capabilities["features"].as_array_mut().unwrap();
                features.push("batch-channels-v1".into());
                if mode.starts_with("ordered-") {
                    features.push("batch-gate-writes-v1".into());
                }
                (0, serde_json::to_vec(&capabilities).unwrap())
            }
            9 => (0, protocol::CAPABILITIES.as_bytes().to_vec()),
            0x0a => {
                writer = bytes[5..21].to_vec();
                (0, Vec::new())
            }
            0x27 | 0x22 | 0x21 | 0x28 if mode.starts_with("routing-gain-automated-") => {
                routing.gain_automation_reply(&mode, code, &bytes[5..n])
            }
            0x27 | 0x22 | 0x21 if mode == "routing-dynamic-automation" => {
                let body = &bytes[if code == 0x27 { 7 } else { 5 }..n];
                assert!(body.starts_with(b"blue_route_level_3_"));
                match code {
                    0x27 => (0, vec![1, 0, 1, 0, 0, 0]),
                    0x21 => (1, b"[AUTOMATION_BUSY] injected update refusal".to_vec()),
                    _ => (0, Vec::new()),
                }
            }
            0x27 if mode.starts_with("automation-") => {
                batch_creates += 1;
                let count = u16::from_le_bytes([bytes[5], bytes[6]]);
                let mut ids = count.to_le_bytes().to_vec();
                for _ in 0..count {
                    automation_id += 1;
                    ids.extend_from_slice(&u32::to_le_bytes(automation_id));
                }
                match mode.as_str() {
                    "automation-owner-reject" if batch_creates == 2 => {
                        (1, b"[AUTOMATION_PREPARE_REJECTED] injected".to_vec())
                    }
                    "automation-create-lost" if batch_creates == 2 => {
                        thread::sleep(Duration::from_secs(2));
                        (0, ids)
                    }
                    _ => (0, ids),
                }
            }
            0x22 if mode.starts_with("automation-") => {
                deletions += 1;
                match mode.as_str() {
                    "automation-owner-reject" if deletions == 1 => {
                        (1, b"[AUTOMATION_BUSY] injected".to_vec())
                    }
                    "automation-delete-lost" => {
                        thread::sleep(Duration::from_secs(2));
                        (0, Vec::new())
                    }
                    "automation-delete-missing" => {
                        (1, b"[AUTOMATION_NOT_FOUND] no automation for channel".to_vec())
                    }
                    _ => (0, Vec::new()),
                }
            }
            0x21 | 0x28 if mode.starts_with("automation-") => {
                automation_writes += 1;
                let body = &bytes[if code == 0x21 { 5 } else { 7 }..n];
                assert_eq!(&body[..3], b"one");
                assert_eq!(&body[3..6], &[0, 1, 1]);
                assert_eq!(&body[6..10], &5_u32.to_le_bytes());
                assert_eq!(&body[10..15], b"0.250");
                // The updated definition has exactly the same point count
                // and LIST metadata as the installed one.
                assert_eq!(&body[15..19], &2_u32.to_le_bytes());
                assert_eq!(&body[27..35], &0.75_f64.to_le_bytes());
                match mode.as_str() {
                    "automation-lost" | "automation-delayed" => {
                        if mode == "automation-lost" {
                            fs::write(trace_path.with_extension("applied"), body).unwrap();
                        }
                        thread::sleep(Duration::from_secs(2));
                        fs::write(trace_path.with_extension("delivered"), body).unwrap();
                        (0, Vec::new())
                    }
                    "automation-reject" if automation_writes == 1 => {
                        (1, b"[AUTOMATION_PREPARE_REJECTED] injected".to_vec())
                    }
                    "automation-missing" | "automation-missing-one" => (1,b"[AUTOMATION_NOT_FOUND] no automation for channel".to_vec()),
                    "automation-bad-ack" => (0, vec![1]),
                    _ => (0, Vec::new()),
                }
            }
            0x16 => {
                let payload = &bytes[5..n];
                assert_eq!(&payload[..16], writer.as_slice());
                let id = u64::from_le_bytes(payload[16..24].try_into().unwrap());
                let mut receipt = payload[..24].to_vec();
                if payload.len() > 24 {
                    writes += 1;
                    queries = 0;
                    assert_eq!(id, writes);
                    match mode.as_str() {
                        "ordered-lost" | "ordered-fenced" => {
                            thread::sleep(Duration::from_millis(300));
                            receipt.push(4);
                        }
                        "ordered-foreign" => {
                            receipt[0] ^= 1;
                            receipt.push(0);
                        }
                        "ordered-gates" if writes == 2 => {
                            thread::sleep(Duration::from_millis(300));
                            receipt.push(4);
                        }
                        "ordered-gates" | "ordered-bad-echo" | "automation-read-live" => receipt.push(0),
                        _ => receipt.push(4),
                    }
                } else {
                    queries += 1;
                    assert_eq!(id, writes);
                    receipt.push(match mode.as_str() {
                        "ordered-fenced" => 2,
                        "ordered-queued" if queries == 1 => 4,
                        _ => 0,
                    });
                }
                (0, receipt)
            }
            0x14 if mode == "legacy-gates" => {
                batch_writes += 1;
                if batch_writes == 2 {
                    thread::sleep(Duration::from_millis(300));
                }
                (0, Vec::new())
            }
            0x15 => {
                let mut echo = vec![1, 0];
                let token: f64 = if mode == "ordered-bad-echo" { 2. } else { 1. };
                echo.extend_from_slice(&token.to_le_bytes());
                (0, echo)
            }
            0x13 if mode == "foreign" => (0, b"launch-name-v1:other-process".to_vec()),
            0x13 => (0, format!("launch-name-v1:{launch}").into_bytes()),
            2 if mode == "reject" => (1, b"injected compile failure".to_vec()),
            8 => {
                state_requests += 1;
                let sequence = if state_requests == 1 || mode != "stale" {
                    4
                } else {
                    3
                };
                (0, format!(r#"{{"state":"running","stopReason":"none","engineCreated":true,"running":true,"sampleFrames":24,"sampleRate":48000,"ksmps":32,"sequence":{sequence},"lastError":""}}"#).into_bytes())
            }
            _ => (0, Vec::new()),
        };
        let mut reply = vec![status];
        reply.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        reply.extend_from_slice(&payload);
        // Park and StopAll controls queue readings ahead of their reply.
        if mode == "meters-transition" && code == 0x37 && matches!(bytes[45], 6 | 11) {
            for _ in 0..5 {
                meters.publish_now(&events);
            }
            thread::sleep(Duration::from_millis(50));
        }
        assert!(control.send(&reply).unwrap());
        // A frame that trails the reply, as the independent sockets allow.
        let parked = code == 0x37 && matches!(bytes.get(45), Some(6 | 11));
        if mode == "meters-transition" && (parked || completing.is_some()) {
            thread::sleep(Duration::from_millis(10));
            meters.publish_now(&events);
        }
        if mode == "meters-transition" && trace_path.with_extension("publish").exists() {
            meters.publish_now(&events);
        }
        // The SUB connection is asynchronous, so meter frames are published
        // on every request rather than once.
        if mode.starts_with("meters-") && mode != "meters-transition" {
            meters.publish(&mode, pause_audition.playing(), &events);
        }
    }
}

#[cfg(unix)]
fn shell_arg(path: &std::path::Path) -> String {
    format!("'{}'", path.to_str().unwrap().replace('\'', "'\"'\"'"))
}

#[cfg(unix)]
fn scripted(private: &Private, mode: &str) -> (EngineConfig, PathBuf) {
    let trace = private.dir.join(mode);
    let bin = std::env::current_exe().unwrap();
    let body = format!(
        "export BLUE_ENGINE_SCRIPTED_PEER={mode} BLUE_ENGINE_SCRIPTED_ZMQ={} \
         BLUE_ENGINE_SCRIPTED_TRACE={} BLUE_ENGINE_SCRIPTED_CONTROL=\"$2\" \
         BLUE_ENGINE_SCRIPTED_PUB=\"$4\" BLUE_ENGINE_SCRIPTED_NAME=\"$6\"\n\
         exec {} --exact engine::session::tests::scripted_peer",
        shell_arg(&zmq_library()),
        shell_arg(&trace),
        shell_arg(&bin)
    );
    let path = script_path(private, &format!("{mode}.sh"), &body);
    let mut config = EngineConfig::new(path, zmq_library());
    config.request_timeout = Duration::from_millis(500);
    (config, trace)
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn ordinary_capability_refusal_releases_sockets_and_bad_meters_leave_progress_alive() {
    let private = Private::new().unwrap();
    let (mut config, trace) = scripted(&private, "old");
    config.project = Some(crate::engine::ProjectOutput {
        meter_manifest: None,
    });
    let err = EngineSession::start(config, pass(1), program()).unwrap_err();
    assert!(matches!(
        err,
        EngineError::UnsupportedCapability("ordinary-terminal-v1")
    ));
    assert_eq!(fs::read(&trace).unwrap(), [9, 0x13]);
    let address = fs::read(trace.with_extension("control")).unwrap();
    let socket = std::path::Path::new(std::ffi::OsStr::from_bytes(&address[b"ipc://".len()..]));
    assert!(!socket.parent().unwrap().exists());

    let (mut config, trace) = scripted(&private, "bad-meter");
    config.project = Some(crate::engine::ProjectOutput {
        meter_manifest: Some("1:2:master".into()),
    });
    let mut run = EngineSession::start(config, pass(2), program()).unwrap();
    let first = run.state().unwrap();
    assert!(first.meters_unavailable && first.meters.is_none());
    let second = run.state().unwrap();
    assert!(second.sample_frames > first.sample_frames);
    assert_eq!(second.sequence, first.sequence);
    run.stop().unwrap();
    assert_eq!(
        fs::read(trace)
            .unwrap()
            .iter()
            .filter(|&&b| b == 0x0d)
            .count(),
        1
    );
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn private_peer_failure_never_advances_or_retries_mutation() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, "no-state");
    let error = EngineSession::start(config, pass(0), program()).unwrap_err();
    assert!(
        matches!(
            error,
            EngineError::Protocol("missing engine state capability")
        ),
        "{error}"
    );
    assert_eq!(fs::read(&trace).unwrap(), [9]);
    let address = fs::read(trace.with_extension("control")).unwrap();
    let socket = std::path::Path::new(std::ffi::OsStr::from_bytes(&address[b"ipc://".len()..]));
    fs::remove_dir_all(socket.parent().unwrap()).unwrap();

    let (config, trace) = scripted(&private, "foreign");
    let error = EngineSession::start(config, pass(1), program()).unwrap_err();
    assert!(matches!(error, EngineError::WrongPeer), "{error}");
    assert_eq!(fs::read(&trace).unwrap(), [9, 0x13]);
    let address = fs::read(trace.with_extension("control")).unwrap();
    let socket = std::path::Path::new(std::ffi::OsStr::from_bytes(&address[b"ipc://".len()..]));
    fs::remove_dir_all(socket.parent().unwrap()).unwrap();

    let (mut config, trace) = scripted(&private, "lost");
    config.startup_recovery = Some(Arc::default());
    let error = EngineSession::start(config, pass(2), program()).unwrap_err();
    assert!(
        matches!(error, EngineError::Timeout("COMPILE_ORC")),
        "{error}"
    );
    assert_eq!(fs::read(trace).unwrap(), [9, 0x13, 0x0a, 4, 4, 4, 4, 2]);

    let (mut config, trace) = scripted(&private, "reject");
    config.startup_recovery = Some(Arc::default());
    let error = EngineSession::start(config, pass(3), program()).unwrap_err();
    assert!(
        matches!(
            error,
            EngineError::Rejected {
                command: "COMPILE_ORC",
                ..
            }
        ),
        "{error}"
    );
    assert_eq!(
        fs::read(trace).unwrap(),
        [9, 0x13, 0x0a, 4, 4, 4, 4, 2, 0x13, 6, 7]
    );

    let (config, trace) = scripted(&private, "stale");
    let mut first = EngineSession::start(config, pass(4), program()).unwrap();
    let launch = first.launch_name().to_string();
    assert!(matches!(
        first.state(),
        Err(EngineError::Protocol("stale lifecycle sequence"))
    ));
    assert_eq!(
        fs::read(trace).unwrap(),
        [9, 0x13, 0x0a, 4, 4, 4, 4, 2, 3, 0x0b, 8, 8, 0x13, 6, 7]
    );
    let (config, _) = scripted(&private, "fresh");
    let second = EngineSession::start(config, pass(5), program()).unwrap();
    assert_ne!(second.launch_name(), launch);
    assert_eq!(second.pass(), &pass(5));
    second.stop().unwrap();
    fs::remove_dir_all(&private.dir).unwrap();
}

#[test]
fn unchanged_staged_recording_is_cleaned_up() {
    let mut private = Private::new().unwrap();
    let path = private.dir.join("owned.wav");
    private
        .remember_recording(path.clone(), &File::create_new(&path).unwrap())
        .unwrap();
    drop(private);
    assert!(!path.exists());
}

#[test]
fn replaced_staged_recording_survives_private_cleanup() {
    let mut private = Private::new().unwrap();
    let path = private.dir.join("m.wav");
    let staged = File::create_new(&path).unwrap();
    private.remember_recording(path.clone(), &staged).unwrap();
    drop(staged);
    fs::remove_file(&path).unwrap();
    #[cfg(unix)]
    assert_eq!(private.track_copies[0].1.metadata().unwrap().nlink(), 0);
    fs::write(&path, b"replacement").unwrap();
    drop(private);
    assert_eq!(fs::read(&path).unwrap(), b"replacement");
    fs::remove_file(&path).unwrap();
    fs::remove_dir(path.parent().unwrap()).unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn replacement_endpoint_receives_no_writes_or_cleanup() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, "rebound");
    let mut session = EngineSession::start(config, pass(1), program()).unwrap();
    let address = fs::read(trace.with_extension("control")).unwrap();
    let socket = std::path::Path::new(std::ffi::OsStr::from_bytes(&address[b"ipc://".len()..]));
    fs::remove_file(socket).unwrap();
    let listener = std::os::unix::net::UnixListener::bind(socket).unwrap();
    listener.set_nonblocking(true).unwrap();

    let error = session
        .call(Action::Set("verified".into(), 1.))
        .unwrap_err();
    assert!(matches!(error, EngineError::WrongPeer), "{error}");
    let transport = UnixStream::connect(socket).expect("replacement socket still bound");
    drop(transport);
    listener
        .accept()
        .expect("only the test connects to the replacement");
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
    assert_eq!(
        fs::read(&trace).unwrap(),
        [9, 0x13, 0x0a, 4, 4, 4, 4, 2, 3, 0x0b, 8]
    );
    fs::remove_file(socket).unwrap();
    fs::remove_dir(socket.parent().unwrap()).unwrap();
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn child_startup_abort_and_early_exit_reap_without_waiting_on_output() {
    let private = Private::new().unwrap();
    let path = script_path(
        &private,
        "flood.sh",
        "while :; do printf 'engine-diagnostic %.128d\\n' 0; done",
    );
    let mut config = EngineConfig::new(path, zmq_library());
    config.startup_timeout = Duration::from_secs(4);
    let cancelled = config.cancelled.clone();
    let worker = thread::spawn(move || EngineSession::start(config, pass(1), program()));
    thread::sleep(Duration::from_millis(80));
    cancelled.store(true, Ordering::Release);
    assert!(matches!(
        worker.join().unwrap(),
        Err(EngineError::Cancelled)
    ));

    let path = script_path(
        &private,
        "exit.sh",
        "echo 'Csound SDK unavailable' >&2\nexit 1",
    );
    let config = EngineConfig::new(path, zmq_library());
    let error = EngineSession::start(config, pass(2), program()).unwrap_err();
    assert!(
        matches!(error, EngineError::Exited { output, .. } if output.contains("Csound SDK unavailable"))
    );

    let config = EngineConfig::new(private.dir.join("missing"), zmq_library());
    let error = EngineSession::start(config, pass(3), program()).unwrap_err();
    assert!(matches!(
        error,
        EngineError::Io("Launch Blue Engine executable", _)
    ));
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ENGINE_PATH and BLUE_ZMQ_LIBRARY"]
fn real_exports_capacity_and_performance_failure() {
    let executable =
        PathBuf::from(std::env::var_os("BLUE_ENGINE_PATH").expect("supply BLUE_ENGINE_PATH"));
    let config = || EngineConfig::new(executable.clone(), zmq_library());
    let mut missing = program();
    missing.channels.push(Control {
        name: "unexported".into(),
        initial: 0.,
        manual_locked: false,
        automation: None,
    });
    let error = EngineSession::start(config(), pass(1), missing).unwrap_err();
    assert!(
        matches!(error, EngineError::Rejected { command: "START_QUALIFIED", message } if message.contains("unexported"))
    );
    let curve = || Curve {
        kind: CurveKind::Step,
        resolution: "-1".into(),
        points: vec![(0., 1.), (0.02, 2.)],
    };
    let wide = |count| {
        let mut wide = program();
        wide.orchestra
            .truncate(wide.orchestra.find("instr 1").unwrap());
        for i in 0..count {
            wide.orchestra
                .push_str(&format!("gkX{i} chnexport \"x{i}\", 3\n"));
            wide.channels.push(Control {
                name: format!("x{i}"),
                initial: 1.,
                manual_locked: false,
                automation: Some(curve()),
            });
        }
        wide.orchestra.push_str("instr 1\nkSum = 0\n");
        for i in 0..count {
            wide.orchestra.push_str(&format!("kSum += gkX{i}\n"));
        }
        wide.orchestra
            .push_str("aSum interp kSum\nout aSum / 512, aSum / 1024\nendin\n");
        wide
    };
    assert!(matches!(
        EngineSession::start(config(), pass(2), wide(257)),
        Err(EngineError::InvalidInput(_))
    ));
    let private = Private::new().unwrap();
    let capture = private.dir.join("capacity.bin");
    let mut captured = config();
    captured.capture_path = Some(capture.clone());
    let mut maximum = EngineSession::start(captured, pass(3), wide(256)).unwrap();
    let end = maximum.wait_for_completion(Duration::from_secs(3)).unwrap();
    assert!(end.sample_frames > 0);
    assert_eq!(end.stop_reason, StopReason::Completed);
    maximum.stop().unwrap();
    let bytes = fs::read(&capture).unwrap();
    assert_eq!(&bytes[..8], b"BLUEMAST");
    assert_eq!(u32::from_ne_bytes(bytes[8..12].try_into().unwrap()), 48_000);
    assert_eq!(u32::from_ne_bytes(bytes[12..16].try_into().unwrap()), 2);
    for (frame, left, right) in [(250, 0.5, 0.25), (1500, 1., 0.5)] {
        let offset = 16 + frame * 16;
        let measure = |lane: usize| {
            f64::from_ne_bytes(bytes[offset + lane..offset + lane + 8].try_into().unwrap())
        };
        assert!((measure(0) - left).abs() < 1e-6);
        assert!((measure(8) - right).abs() < 1e-6);
    }
    fs::remove_file(capture).unwrap();

    let mut failing = program();
    failing.orchestra = orchestra().replace("instr 1\n", "instr 1\nexitnow -17\n");
    let result = match EngineSession::start(config(), pass(4), failing) {
        Err(error) => Err(error),
        Ok(mut session) => session
            .wait_for_completion(Duration::from_secs(3))
            .map(|_| ()),
    };
    assert!(
        matches!(result, Err(EngineError::Performance(_))),
        "{result:?}"
    );

    let mut fresh = EngineSession::start(config(), pass(5), program()).unwrap();
    assert_eq!(
        fresh
            .wait_for_completion(Duration::from_secs(3))
            .unwrap()
            .stop_reason,
        StopReason::Completed
    );
    fresh.stop().unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn manual_writes_require_drain_and_resolve_only_the_exact_identity() {
    let private = Private::new().unwrap();
    let program = || {
        let mut program = program();
        for (name, locked) in [("manual", false), ("fixed-automation", true)] {
            program.channels.push(Control {
                name: name.into(),
                initial: 1.,
                manual_locked: locked,
                automation: None,
            });
        }
        program
    };
    let manual = |value| vec![("manual".into(), value)];
    for (mode, wire) in [
        ("ordered-queued", &[0x16; 6][..]),
        ("ordered-lost", &[0x16; 4][..]),
        ("ordered-fenced", &[0x16; 2][..]),
        ("ordered-foreign", &[0x16][..]),
        ("fresh", &[][..]),
    ] {
        let (config, trace) = scripted(&private, mode);
        let mut engine = EngineSession::start(config, pass(1), program()).unwrap();
        for entries in [
            vec![],
            vec![("unknown".into(), 2.)],
            vec![("fixed-automation".into(), 2.)],
            manual(f64::INFINITY),
            [manual(1.), manual(2.)].concat(),
        ] {
            assert!(matches!(
                engine.write_controls(entries),
                Err(DeliveryError::InvalidInput(_))
            ));
        }
        match (mode, engine.write_controls(manual(2.))) {
            ("ordered-queued" | "ordered-lost", Ok(())) => {
                // Restore A only after the delayed preview B is drained.
                engine.write_controls(manual(1.)).unwrap();
                engine.stop().unwrap();
            }
            ("ordered-fenced", Err(DeliveryError::Fenced))
            | ("fresh", Err(DeliveryError::Unsupported)) => engine.stop().unwrap(),
            ("ordered-foreign", Err(DeliveryError::Unresolved(_))) => {
                assert!(engine.state().is_err());
                assert!(matches!(
                    engine.write_controls(manual(1.)),
                    Err(DeliveryError::Unresolved(_))
                ));
            }
            (_, result) => panic!("{mode}: {result:?}"),
        }
        let delivered = fs::read(trace)
            .unwrap()
            .into_iter()
            .filter(|&command| command == 0x16 || command == 0x11)
            .collect::<Vec<_>>();
        assert_eq!(delivered, wire, "{mode}");
    }
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn gate_switch_recovers_a_lost_reply_only_with_the_applied_echo() {
    let private = Private::new().unwrap();
    let gates = || GateCatalog {
        signature: "current".into(),
        banks: vec![["bank0".into(), "bank1".into()]],
        commit: "commit",
        applied: "applied",
    };
    for (mode, expected) in [
        ("ordered-gates", &[0x16, 0x16, 0x16, 0x15][..]),
        ("legacy-gates", &[0x14, 0x14, 0x15][..]),
        ("ordered-bad-echo", &[0x16, 0x16, 0x15][..]),
    ] {
        let (config, trace) = scripted(&private, mode);
        let mut engine =
            EngineSession::start_with_gates(config, pass(1), program(), Some(gates())).unwrap();
        assert!(matches!(
            engine.publish_gates("obsolete".into(), vec![1]),
            Err(DeliveryError::InvalidInput(_))
        ));
        assert!(matches!(
            engine.publish_gates("current".into(), vec![2]),
            Err(DeliveryError::InvalidInput(_))
        ));
        let result = engine.publish_gates("current".into(), vec![0]);
        if mode == "ordered-bad-echo" {
            assert!(matches!(result, Err(DeliveryError::Unresolved(_))));
            assert!(engine.state().is_err());
        } else {
            result.unwrap();
            engine.stop().unwrap();
        }
        let delivered = fs::read(trace)
            .unwrap()
            .into_iter()
            .filter(|command| (0x14..=0x16).contains(command))
            .collect::<Vec<_>>();
        assert_eq!(delivered, expected, "{mode}");
    }
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(unix)]
fn automation_program() -> EngineProgram {
    let mut result = program();
    for name in ["one", "two", "fixed", "manual"] {
        result.channels.push(Control {
            name: name.into(),
            initial: 0.,
            manual_locked: name != "manual",
            automation: matches!(name, "one" | "two")
                .then(|| test_automation("ignored", 0.25).curve),
        });
    }
    result
}

#[cfg(unix)]
fn test_automation(name: &str, value: f64) -> AutomationUpdate {
    AutomationUpdate {
        channel: name.into(),
        curve: Curve {
            kind: CurveKind::Linear,
            resolution: "0.250".into(),
            points: vec![(0., value), (2., value)],
        },
    }
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn parameter_observation_requires_qualified_exports_and_current_automation() {
    let private = Private::new().unwrap();
    let (mut config, trace) = scripted(&private, "automation-read-live");
    config.project = Some(Default::default());
    let mut engine = EngineSession::start(config, pass(9), automation_program()).unwrap();
    let names = ["two".into(), "one".into()];
    let startup = fs::read(&trace).unwrap();
    assert_eq!(engine.observe_automated(1, &names), None); // before first block
    assert_eq!(fs::read(&trace).unwrap(), startup);
    let native = engine.state().unwrap().pass_id.unwrap();
    let confirmed = fs::read(&trace).unwrap();
    assert_eq!(engine.observe_automated(9, &names), None);
    for invalid in [
        vec![],
        vec!["fixed".into()],
        vec!["missing".into()],
        vec!["manual".into()],
        vec!["one".into(), "one".into()],
    ] {
        assert_eq!(engine.observe_automated(native, &invalid), None);
    }
    assert_eq!(fs::read(&trace).unwrap(), confirmed);
    assert_eq!(
        engine.observe_automated(native, &names),
        Some(vec![Some(62.), Some(41.)])
    );
    engine.delete_automation("two".into()).unwrap();
    assert_eq!(
        engine.observe_automated(native, &names),
        Some(vec![None, Some(41.)])
    );
    engine
        .create_automations(vec![test_automation("two", 0.75)])
        .unwrap();
    assert_eq!(
        engine.observe_automated(native, &names),
        Some(vec![Some(62.), Some(41.)])
    );
    engine.delete_automation("two".into()).unwrap();
    engine.write_controls(vec![("two".into(), 0.5)]).unwrap();
    engine
        .create_automations(vec![test_automation("two", 0.75)])
        .unwrap();
    // A previously written channel may have a staged fallback.
    assert_eq!(engine.observe_automated(native, &names[..1]), None);
    let mixed = ["fixed", "two", "one", "missing", "manual"].map(String::from);
    assert_eq!(
        engine.observe_automated(native, &mixed),
        Some(vec![None, None, Some(41.), None, None])
    );
    assert_eq!(
        engine.observe_automated(native, &names[1..]),
        Some(vec![Some(41.)])
    );
    engine.stop().unwrap();
    assert_eq!(
        fs::read(trace)
            .unwrap()
            .iter()
            .filter(|&&code| code == 0x15)
            .count(),
        5
    );
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn parameter_observation_failure_leaves_commands_and_stop_usable() {
    let private = Private::new().unwrap();
    for mode in [
        "automation-read-disabled",
        "automation-read-rejected",
        "automation-read-invalid",
        "automation-read-stale",
        "automation-read-late",
    ] {
        let (mut config, trace) = scripted(&private, mode);
        config.project = Some(Default::default());
        let mut engine = EngineSession::start(config, pass(9), automation_program()).unwrap();
        let native = engine.state().unwrap().pass_id.unwrap();
        let names = ["one".into()];
        let before = fs::read(&trace).unwrap();
        assert_eq!(engine.observe_automated(native, &names), None, "{mode}");
        if mode == "automation-read-disabled" {
            assert_eq!(fs::read(&trace).unwrap(), before);
        }
        if mode == "automation-read-late" {
            fs::write(trace.with_extension("release"), []).unwrap();
        }
        assert_eq!(engine.observe_automated(native, &names), None);
        engine
            .update_automations(vec![test_automation("one", 0.75)])
            .unwrap();
        assert!(engine.state().unwrap().running);
        if mode == "automation-read-late" {
            // State completed after the failed pipe retired. Request a new
            // sample with a different shape once backoff has elapsed.
            let prior = fs::read(&trace).unwrap();
            thread::sleep(parameters::BACKOFF);
            assert_eq!(
                engine.observe_automated(native, &["two".into(), "one".into()]),
                Some(vec![Some(62.), Some(41.)])
            );
            assert_eq!(&fs::read(&trace).unwrap()[prior.len()..], &[0x13, 0x15, 8]);
        }
        engine.stop().unwrap();
        let codes = fs::read(trace).unwrap();
        assert_eq!(
            codes.iter().filter(|&&code| code == 0x15).count(),
            usize::from(mode != "automation-read-disabled")
                + usize::from(mode == "automation-read-late"),
            "{mode}"
        );
        assert!(codes.ends_with(&[6, 7]));
    }
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn parameter_observation_cancellation_drops_the_pending_reply() {
    let private = Private::new().unwrap();
    let (mut config, trace) = scripted(&private, "automation-read-cancel");
    config.project = Some(Default::default());
    let cancelled = config.cancelled.clone();
    let mut engine = EngineSession::start(config, pass(9), automation_program()).unwrap();
    let native = engine.state().unwrap().pass_id.unwrap();
    let cancel = thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(2);
        while !fs::read(&trace).unwrap().contains(&0x15) {
            assert!(
                Instant::now() < deadline,
                "parameter observation was never sent"
            );
            thread::sleep(TICK);
        }
        cancelled.store(true, Ordering::Release);
        fs::write(trace.with_extension("release"), []).unwrap();
    });
    assert_eq!(engine.observe_automated(native, &["one".into()]), None);
    cancel.join().unwrap();
    assert!(matches!(engine.state(), Err(EngineError::Cancelled)));
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn live_automation_sends_one_qualified_request_and_keeps_authority_on_rejection() {
    let private = Private::new().unwrap();
    let (config, unsupported) = scripted(&private, "automation-no-batch");
    assert!(matches!(
        EngineSession::start(config, pass(1), automation_program()),
        Err(EngineError::Protocol(
            "missing batch automations capability"
        ))
    ));
    assert_eq!(fs::read(&unsupported).unwrap(), [9]);
    let address = fs::read(unsupported.with_extension("control")).unwrap();
    let socket = std::path::Path::new(std::ffi::OsStr::from_bytes(&address[b"ipc://".len()..]));
    fs::remove_dir_all(socket.parent().unwrap()).unwrap();

    let (config, trace) = scripted(&private, "automation-reject");
    let mut engine = EngineSession::start(config, pass(2), automation_program()).unwrap();
    let single = || vec![test_automation("one", 0.75)];
    let group = || vec![test_automation("one", 0.75), test_automation("two", 0.5)];

    for request in [
        vec![],
        vec![test_automation("one", 0.75), test_automation("missing", 1.)],
        vec![test_automation("one", 0.75), test_automation("one", 0.5)],
        vec![test_automation("fixed", 0.75)],
        vec![test_automation("manual", 0.75)],
    ] {
        assert!(matches!(
            engine.update_automations(request),
            Err(DeliveryError::InvalidInput(_))
        ));
    }
    assert!(
        matches!(engine.update_automations(group()), Err(DeliveryError::Rejected(message)) if message.contains("injected"))
    );
    assert!(matches!(
        engine.write_controls(vec![("one".into(), 0.)]),
        Err(DeliveryError::InvalidInput(_))
    ));
    let observed = engine.state().unwrap();
    assert!(observed.running);
    engine.update_automations(single()).unwrap();
    engine.update_automations(group()).unwrap();
    engine.stop().unwrap();
    let sent: Vec<_> = fs::read(trace)
        .unwrap()
        .into_iter()
        .filter(|operation| (0x20..=0x28).contains(operation))
        .collect();
    assert_eq!(sent, [0x27, 0x28, 0x21, 0x28]);
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn uncertain_equal_count_automation_retires_before_any_conflicting_write() {
    let private = Private::new().unwrap();
    for mode in [
        "automation-lost",
        "automation-delayed",
        "automation-bad-ack",
        "automation-missing",
        "automation-missing-one",
    ] {
        let (config, trace) = scripted(&private, mode);
        let mut engine = EngineSession::start(config, pass(1), automation_program()).unwrap();
        let original = engine.launch_name().to_owned();
        let single = mode == "automation-missing-one";
        let update = || {
            if single {
                vec![test_automation("one", 0.75)]
            } else {
                vec![test_automation("one", 0.75), test_automation("two", 0.5)]
            }
        };
        assert!(matches!(
            engine.update_automations(update()),
            Err(DeliveryError::Unresolved(_))
        ));
        assert_eq!(
            trace.with_extension("applied").is_file(),
            mode == "automation-lost"
        );
        assert!(!trace.with_extension("delivered").exists());
        assert!(matches!(
            engine.write_controls(vec![("manual".into(), 0.)]),
            Err(DeliveryError::Unresolved(_))
        ));
        assert!(matches!(
            engine.update_automations(update()),
            Err(DeliveryError::Unresolved(_))
        ));
        let old_control = fs::read(trace.with_extension("control")).unwrap();
        let old_socket =
            std::path::Path::new(std::ffi::OsStr::from_bytes(&old_control[b"ipc://".len()..]));
        assert!(!old_socket.exists(), "retired pass kept its socket");
        let sent: Vec<_> = fs::read(trace)
            .unwrap()
            .into_iter()
            .filter(|operation| {
                (0x20..=0x28).contains(operation) || *operation == 0x10 || *operation == 0x16
            })
            .collect();
        assert_eq!(
            sent,
            [0x27, if single { 0x21 } else { 0x28 }],
            "{mode} must not retry, query LIST or send a competing write"
        );
        let (config, _) = scripted(&private, "automation-fresh");
        let restored = EngineSession::start(config, pass(2), automation_program()).unwrap();
        assert_ne!(restored.launch_name(), original);
        restored.stop().unwrap();
    }
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn automation_definitions_move_the_owner_of_a_running_channel() {
    let private = Private::new().unwrap();
    let (config, trace) = scripted(&private, "automation-owner-reject");
    let mut engine = EngineSession::start(config, pass(1), automation_program()).unwrap();
    let create = |name: &str| vec![test_automation(name, 0.5)];

    // A refused deletion keeps the owner and the pass.
    assert!(matches!(
        engine.delete_automation("one".into()),
        Err(DeliveryError::Rejected(_))
    ));
    assert!(matches!(
        engine.write_controls(vec![("one".into(), 0.)]),
        Err(DeliveryError::InvalidInput(_))
    ));
    engine.delete_automation("one".into()).unwrap();
    // A channel that never had a definition needs no request.
    engine.delete_automation("fixed".into()).unwrap();
    for request in [create("two"), create("missing")] {
        assert!(matches!(
            engine.create_automations(request),
            Err(DeliveryError::InvalidInput(_))
        ));
    }
    assert!(matches!(
        engine.create_automations(create("manual")),
        Err(DeliveryError::Rejected(_))
    ));
    assert!(matches!(
        engine.update_automations(create("manual")),
        Err(DeliveryError::InvalidInput(_))
    ));
    engine.create_automations(create("manual")).unwrap();
    assert!(matches!(
        engine.write_controls(vec![("manual".into(), 0.)]),
        Err(DeliveryError::InvalidInput(_))
    ));
    assert!(engine.state().unwrap().running);
    engine.delete_automation("manual".into()).unwrap();
    engine.stop().unwrap();
    let sent: Vec<_> = fs::read(trace)
        .unwrap()
        .into_iter()
        .filter(|operation| (0x20..=0x28).contains(operation))
        .collect();
    assert_eq!(sent, [0x27, 0x22, 0x22, 0x27, 0x27, 0x22]);

    for mode in [
        "automation-delete-lost",
        "automation-delete-missing",
        "automation-create-lost",
    ] {
        let (config, trace) = scripted(&private, mode);
        let mut engine = EngineSession::start(config, pass(2), automation_program()).unwrap();
        let result = if mode == "automation-create-lost" {
            engine.create_automations(create("manual"))
        } else {
            engine.delete_automation("one".into())
        };
        assert!(
            matches!(result, Err(DeliveryError::Unresolved(_))),
            "{mode}: {result:?}"
        );
        assert!(matches!(
            engine.delete_automation("two".into()),
            Err(DeliveryError::Unresolved(_))
        ));
        let sent = fs::read(trace)
            .unwrap()
            .into_iter()
            .filter(|operation| (0x20..=0x28).contains(operation))
            .count();
        assert_eq!(sent, 2, "{mode} must not retry or send another change");
    }
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(unix)]
#[derive(Default)]
struct SharedScript {
    owner: u64,
    revision: u64,
    command: u64,
    frame: u64,
    run: u64,
    transport: u8,
    records: Vec<(u64, Vec<u8>)>,
    publication_attempts: usize,
    admission_before_rejection: Option<u64>,
}

#[cfg(unix)]
impl SharedScript {
    fn reply(&mut self, mode: &str, code: u8, payload: &[u8]) -> Vec<u8> {
        const GENERATION: u64 = 23;
        match code {
            0x36 => {
                self.publication_attempts += 1;
                if self.owner == 0 {
                    self.owner = Self::integer(payload, 4);
                }
                assert_eq!(Self::integer(payload, 4), self.owner);
                assert_eq!(Self::integer(payload, 12), GENERATION);
                let id = Self::integer(payload, 20);
                let base = Self::integer(payload, 28);
                assert_eq!(base, self.revision);
                let body_size = u32::from_le_bytes(payload[..4].try_into().unwrap()) as usize;
                let tracks_and_order = &payload[4 + body_size..];
                assert_eq!(&tracks_and_order[..2], &[0, 0]);
                if mode.starts_with("stock-") {
                    assert_eq!(tracks_and_order, [0; 4]);
                    assert_eq!(base, 0);
                    self.revision = id;
                    self.records
                        .push((1, Self::receipt(id, 0, 2, 0, id, Some(0))));
                    return Self::receipt(id, 0, 1, 0, id, None);
                }
                for (row, fields) in tracks_and_order[2..34].chunks_exact(8).enumerate() {
                    assert_eq!(Self::integer(fields, 0), (row as u64) << 32);
                }
                assert_eq!(&tracks_and_order[34..], &[0, 0]);
                if base != 0 {
                    match mode {
                        "scheduled-rejected" => return Self::receipt(id, 0, 5, self.run, id, None),
                        "scheduled-wrong-rejection" => {
                            return Self::receipt(id, 0, 5, self.run, base, None);
                        }
                        "scheduled-boundary-rejected" => {
                            // A Ready reply followed by reclamation of the rejected revision.
                            return Self::receipt(id, 0, 1, self.run, id, None);
                        }
                        "scheduled-lost-then-boundary-rejected"
                        | "scheduled-lost-without-admission" => {
                            if mode == "scheduled-lost-then-boundary-rejected" {
                                self.admission_before_rejection = Some(id);
                            }
                            thread::sleep(Duration::from_millis(300));
                            return Self::receipt(id, 0, 1, self.run, id, None);
                        }
                        _ => {}
                    }
                }
                self.revision = id;
                if base == 0 {
                    return Self::receipt(id, 0, 1, 0, id, None);
                }
                self.frame = if mode == "scheduled-late" {
                    10 * 48_000
                } else {
                    96
                };
                let record = Self::receipt(id, 0, 2, self.run, id, Some(self.frame));
                self.records.push((2, record));
                if mode == "scheduled-lost" {
                    // The new revision applies, but the original REQ
                    // times out before the submission reply is available.
                    thread::sleep(Duration::from_millis(300));
                }
                Self::receipt(id, 0, 1, self.run, id, None)
            }
            0x37 => {
                assert_eq!(Self::integer(payload, 0), self.owner);
                assert_eq!(Self::integer(payload, 8), GENERATION);
                self.command = Self::integer(payload, 16);
                assert_eq!(Self::integer(payload, 24), self.revision);
                assert_eq!(Self::integer(payload, 32), self.run);
                let kind = payload[40];
                if mode == "stock-lost-control" {
                    assert_eq!(kind, 1);
                    self.run = 1;
                    self.transport = 1;
                    self.records.push((
                        2,
                        Self::receipt(self.command, kind, 2, self.run, self.revision, Some(0)),
                    ));
                    thread::sleep(Duration::from_secs(2));
                    return Self::receipt(self.command, kind, 1, 0, self.revision, None);
                }
                assert!(matches!(kind, 1 | 6));
                self.frame += 32;
                self.run += 1;
                self.transport = u8::from(kind == 1);
                let record = Self::receipt(
                    self.command,
                    kind,
                    2,
                    self.run,
                    self.revision,
                    Some(self.frame),
                );
                let sequence = self.records.last().map_or(1, |(id, _)| id + 1);
                self.records.push((sequence, record));
                let response = Self::receipt(self.command, kind, 1, self.run, self.revision, None);
                if kind == 1 && mode == "scheduled-completed-before-observation" {
                    self.run += 1;
                    self.frame += 32;
                    self.transport = 0;
                }
                response
            }
            0x38 => {
                let query = !payload.is_empty();
                let after = if query {
                    assert_eq!(Self::integer(payload, 0), self.owner);
                    assert_eq!(Self::integer(payload, 8), GENERATION);
                    Self::integer(payload, 16)
                } else {
                    0
                };
                let ready = u8::from(
                    matches!(mode, "scheduled-layout" | "stock-foreign-layout") && !query
                        || mode == "stock-failed-after-publication" && query,
                ) * 5;
                let mut bytes = vec![ready];
                let foreign = mode == "scheduled-foreign" && self.publication_attempts > 1;
                let accepted = self
                    .admission_before_rejection
                    .take()
                    .unwrap_or(self.revision);
                for value in [
                    if mode == "stock-foreign-layout" {
                        123
                    } else {
                        self.owner
                    },
                    GENERATION + u64::from(foreign),
                    accepted,
                    self.revision,
                    self.command,
                    self.frame,
                    self.run,
                ] {
                    bytes.extend_from_slice(&value.to_le_bytes());
                }
                bytes.extend_from_slice(&(self.frame as f64 / 48_000.).to_le_bytes());
                bytes.extend_from_slice(&0_u64.to_le_bytes());
                let transport = if mode == "stock-already-running" {
                    1
                } else {
                    self.transport
                };
                bytes.extend_from_slice(&[transport, transport]);
                bytes.extend_from_slice(&48_000_f64.to_le_bytes());
                let quantum = if mode == "scheduled-post-play-layout" && self.command != 0 {
                    128_u32
                } else {
                    64_u32
                };
                bytes.extend_from_slice(&quantum.to_le_bytes());
                let budget = if mode == "scheduled-byte-limit" {
                    128_u32
                } else {
                    4 * 1024 * 1024
                };
                let events = if mode == "scheduled-event-limit" {
                    3_u32
                } else {
                    8192
                };
                for limit in [
                    budget,
                    events,
                    16,
                    32,
                    if mode == "scheduled-due-limit" { 1 } else { 64 },
                    1,
                    if mode == "scheduled-voice-limit" {
                        2
                    } else {
                        4096
                    },
                    if mode == "scheduled-terminal-limit" {
                        2
                    } else {
                        4096
                    },
                    2,
                    128,
                    128,
                    8192,
                    32,
                ] {
                    bytes.extend_from_slice(&limit.to_le_bytes());
                }
                bytes.extend_from_slice(&0_u16.to_le_bytes()); // Tracks
                bytes.extend_from_slice(&0_u16.to_le_bytes()); // Command results
                bytes.push(u8::from(
                    mode == "scheduled-overflow" && self.publication_attempts > 1,
                ));
                let records: Vec<_> = self.records.iter().filter(|(id, _)| *id > after).collect();
                bytes.extend_from_slice(&(records.len() as u16).to_le_bytes());
                for (id, receipt) in records {
                    bytes.extend_from_slice(&id.to_le_bytes());
                    bytes.extend_from_slice(receipt);
                    bytes.extend_from_slice(&0_u32.to_le_bytes()); // Releases
                    bytes.push(0); // No loop
                }
                bytes
            }
            _ => unreachable!(),
        }
    }

    fn integer(bytes: &[u8], offset: usize) -> u64 {
        u64::from_le_bytes(bytes[offset..offset + 8].try_into().unwrap())
    }

    fn receipt(
        id: u64,
        kind: u8,
        code: u8,
        run: u64,
        revision: u64,
        frame: Option<u64>,
    ) -> Vec<u8> {
        let mut bytes = id.to_le_bytes().to_vec();
        bytes.extend_from_slice(&[kind, code]);
        for field in [run, revision, 0] {
            bytes.extend_from_slice(&field.to_le_bytes());
        }
        bytes.extend_from_slice(&[0, 0, u8::from(frame.is_some())]);
        if let Some(frame) = frame {
            bytes.extend_from_slice(&frame.to_le_bytes());
            bytes.extend_from_slice(&0_u32.to_le_bytes());
        }
        bytes.extend_from_slice(&0_u16.to_le_bytes());
        bytes
    }
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn shared_publication_uses_exact_evidence_after_lost_replies_and_retires_uncertain_runs() {
    use blue_data::project::{PianoRollEdit, ProjectDocument, ProjectOperation};
    const FIXTURE: &str = include_str!("../../../../../fixtures/scheduled-piano-roll.blue");
    let private = Private::new().unwrap();
    let mut score = ProjectDocument::default();
    // The wire check orders simultaneous equal-duration rows by authored position.
    let xml = FIXTURE.replace("<duration>0.75</duration>", "<duration>0.5</duration>");
    assert!(score.load_xml(&xml, "scheduled.blue", "scripted-score").ok);
    let initial = score.prepare_scheduled_score().unwrap();
    let roll = score.piano_roll_targets()[0].id.clone();
    let note = score.piano_roll(&roll).unwrap().notes[1].clone();
    let edit = score.piano_roll_patch(
        roll,
        PianoRollEdit::MoveNote {
            index: 1,
            start: 11.,
            octave: note.octave,
            scale_degree: note.scale_degree,
        },
    );
    score
        .submit(ProjectOperation::PianoRoll(edit))
        .unwrap()
        .unwrap();
    let candidate = score.prepare_scheduled_score().unwrap();

    let (config, trace) = scripted(&private, "scheduled-layout");
    assert!(matches!(
        EngineSession::start_scheduled(config, &initial, 1),
        Err(EngineError::UnsupportedCapability(
            "The device rejected the shared Score layout"
        ))
    ));
    assert!(!fs::read(trace).unwrap().contains(&0x36));
    for (mode, limit) in [
        ("scheduled-event-limit", "scheduled event limit"),
        ("scheduled-byte-limit", "scheduled byte limit"),
        ("scheduled-due-limit", "scheduled starts per block"),
        ("scheduled-voice-limit", "scheduled voice limit"),
        ("scheduled-terminal-limit", "scheduled voice limit"),
    ] {
        let (config, trace) = scripted(&private, mode);
        assert!(matches!(
            EngineSession::start_scheduled(config, &initial, 1),
            Err(EngineError::UnsupportedCapability(reason)) if reason.contains(limit)
        ));
        assert!(!fs::read(trace).unwrap().contains(&0x36));
    }

    let (config, trace) = scripted(&private, "scheduled-post-play-layout");
    assert!(
        matches!(EngineSession::start_scheduled(config, &initial, 1),
        Err(EngineError::Performance(message)) if message.contains("layout"))
    );
    assert!(fs::read(trace).unwrap().contains(&0x37));

    let (config, _) = scripted(&private, "scheduled-completed-before-observation");
    let mut completed = EngineSession::start_scheduled(config, &initial, 1).unwrap();
    let finished = completed.scheduled_state().unwrap();
    assert_eq!(
        finished.transport,
        crate::engine::ScheduledTransport::Completed
    );
    assert_eq!(finished.run_token, 2);
    assert_eq!(finished.applied_revision, initial.revision);
    completed.stop().unwrap();

    for mode in [
        "scheduled-lost",
        "scheduled-rejected",
        "scheduled-boundary-rejected",
        "scheduled-lost-then-boundary-rejected",
        "scheduled-lost-without-admission",
        "scheduled-wrong-rejection",
        "scheduled-overflow",
        "scheduled-foreign",
        "scheduled-late",
    ] {
        let (config, trace) = scripted(&private, mode);
        let mut run = EngineSession::start_scheduled(config, &initial, 1).unwrap();
        let outcome = run.publish_scheduled(candidate.clone());
        match mode {
            "scheduled-lost" => {
                assert_eq!(outcome.unwrap().frame, 96);
                assert_eq!(
                    run.scheduled_state().unwrap().applied_revision,
                    candidate.revision
                );
                run.stop().unwrap();
            }
            "scheduled-rejected"
            | "scheduled-boundary-rejected"
            | "scheduled-lost-then-boundary-rejected" => {
                assert!(matches!(outcome, Err(DeliveryError::Rejected(_))));
                assert_eq!(
                    run.scheduled_state().unwrap().applied_revision,
                    initial.revision
                );
                run.stop().unwrap();
            }
            _ => {
                assert!(
                    matches!(outcome, Err(DeliveryError::Unresolved(_))),
                    "{mode}: {outcome:?}"
                );
                assert!(run.scheduled_state().is_err());
            }
        }
        let commands = fs::read(trace).unwrap();
        assert_eq!(
            commands.iter().filter(|&&code| code == 0x36).count(),
            2,
            "{mode} replayed a publication"
        );
        assert!(
            !commands.contains(&0x30),
            "{mode} used the legacy Score query"
        );
    }
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn stock_score_fallback_ends_at_publication_and_lost_play_retires_the_child() {
    use crate::engine::shared::StockPreparation;
    use blue_data::time::{Curve as TempoCurve, TempoPoint};

    let private = Private::new().unwrap();
    let start = |config| {
        EngineSession::start_worker(
            config,
            pass(1),
            program(),
            None,
            Some(Preparation::Stock(StockPreparation {
                revision: 1,
                start: 0.,
                end: 0.,
                tempo: vec![TempoPoint {
                    beat: 0.,
                    bpm: 60.,
                    curve: TempoCurve::Constant,
                }],
                rate: 48_000.,
                quantum: 64,
            })),
        )
    };

    let (config, trace) = scripted(&private, "stock-old");
    assert!(matches!(
        start(config),
        Err(EngineError::UnsupportedCapability(
            "The engine lacks shared stock Csound Score playback"
        ))
    ));
    assert_eq!(fs::read(trace).unwrap(), [9, 0x13]);

    for mode in ["stock-foreign-layout", "stock-already-running"] {
        let (config, trace) = scripted(&private, mode);
        assert!(
            matches!(start(config), Err(error) if !matches!(error, EngineError::UnsupportedCapability(_)))
        );
        let wire = fs::read(trace).unwrap();
        assert!(!wire.contains(&0x36) && !wire.contains(&0x37) && !wire.contains(&0x0b));
    }

    let (config, trace) = scripted(&private, "stock-failed-after-publication");
    assert!(
        matches!(start(config), Err(EngineError::Performance(reason)) if reason.contains("layout"))
    );
    let wire = fs::read(trace).unwrap();
    assert!(wire.contains(&0x36));
    assert!(!wire.contains(&0x37) && !wire.contains(&0x0b));

    let (config, trace) = scripted(&private, "stock-lost-control");
    let mut session = start(config).unwrap();
    assert!(matches!(
        session.play_stock(),
        Err(EngineError::Timeout("RUNTIME_SCORE_SHARED_CONTROL"))
    ));
    assert!(session.resume_stock().is_err());
    let wire = fs::read(&trace).unwrap();
    assert_eq!(wire.iter().filter(|&&code| code == 0x37).count(), 1);
    assert!(!wire.contains(&0x0b));
    let address = fs::read(trace.with_extension("control")).unwrap();
    let socket = std::path::Path::new(std::ffi::OsStr::from_bytes(&address[b"ipc://".len()..]));
    assert!(!socket.parent().unwrap().exists());
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn evaluation_negotiates_once_and_retires_unproven_delivery() {
    use crate::engine::{EvaluationDisposition, EvaluationLanguage};
    use blue_data::project::ProjectDocument;

    let private = Private::new().unwrap();
    let mut doc = ProjectDocument::default();
    let xml = include_str!("../../../../../fixtures/scheduled-piano-roll.blue");
    assert!(doc.load_xml(xml, "scheduled.blue", "evaluate").ok);
    let score = doc.prepare_scheduled_score().unwrap();
    let source = "; explicit source\r\n";

    for (mode, expected_requests) in [
        ("scheduled-evaluate-old", 0),
        ("scheduled-evaluate-valid", 2),
        ("scheduled-evaluate-stale", 1),
        ("scheduled-evaluate-lost", 1),
        ("scheduled-evaluate-cancelled", 1),
    ] {
        let (mut config, trace) = scripted(&private, mode);
        if mode == "scheduled-evaluate-cancelled" {
            config.request_timeout = Duration::from_secs(4);
        }
        let cancellation = config.cancelled.clone();
        let mut session = EngineSession::prepare_input(config, &score, 1).unwrap();
        assert!(session.supports_managed_input().unwrap());
        assert!(matches!(
            session.evaluate_project_code(EvaluationLanguage::Orchestra, " "),
            Err(DeliveryError::InvalidInput(_))
        ));
        if mode == "scheduled-evaluate-valid" {
            let admission = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let guard = admission.clone();
            assert!(matches!(
                session.evaluate_project_code_if(
                    EvaluationLanguage::Orchestra,
                    source,
                    move || { guard.fetch_add(1, Ordering::Relaxed) == 0 }
                ),
                Err(DeliveryError::Fenced)
            ));
            assert_eq!(admission.load(Ordering::Relaxed), 2);
            assert!(!fs::read(&trace).unwrap().contains(&0x63));
            assert!(session.state().unwrap().running);
        }
        let cancel_pending = (mode == "scheduled-evaluate-cancelled").then(|| {
            let trace = trace.clone();
            thread::spawn(move || {
                let deadline = Instant::now() + Duration::from_secs(2);
                while !fs::read(&trace).unwrap().contains(&0x63) {
                    assert!(Instant::now() < deadline, "evaluation was never sent");
                    thread::sleep(TICK);
                }
                cancellation.store(true, Ordering::Release);
            })
        });
        let result = session.evaluate_project_code(EvaluationLanguage::Orchestra, source);
        if let Some(cancel) = cancel_pending {
            cancel.join().unwrap();
            assert!(matches!(
                &result,
                Err(DeliveryError::Unresolved(EngineError::Cancelled))
            ));
        }
        match mode {
            "scheduled-evaluate-old" => {
                assert!(matches!(result, Err(DeliveryError::Unsupported)));
                assert!(session.state().unwrap().running);
                session.stop().unwrap();
            }
            "scheduled-evaluate-valid" => {
                assert_eq!(result.unwrap(), EvaluationDisposition::Evaluated);
                assert_eq!(
                    session
                        .evaluate_project_code(EvaluationLanguage::Score, source)
                        .unwrap(),
                    EvaluationDisposition::Submitted
                );
                session.stop().unwrap();
            }
            _ => {
                assert!(
                    matches!(result, Err(DeliveryError::Unresolved(_))),
                    "{result:?}"
                );
                assert!(session.state().is_err());
                let address = fs::read(trace.with_extension("control")).unwrap();
                let socket = std::ffi::OsStr::from_bytes(address.strip_prefix(b"ipc://").unwrap());
                assert!(!std::path::Path::new(socket).exists());
            }
        }
        let commands = fs::read(&trace).unwrap();
        assert_eq!(
            commands.iter().filter(|&&code| code == 0x63).count(),
            expected_requests
        );
    }
    fs::remove_dir_all(&private.dir).unwrap();
}

#[test]
fn loopback_tcp_allocates_distinct_non_zero_ports_and_formats_endpoints() {
    let (control_port, pub_port) = allocate_tcp_pair().unwrap();
    assert_ne!(control_port, 0);
    assert_ne!(pub_port, 0);
    assert_ne!(control_port, pub_port);

    let private = Private::with_transport(EngineTransport::LoopbackTcp).unwrap();
    let (private_control, private_pub) = match private.endpoints {
        EndpointKind::LoopbackTcp {
            control_port,
            pub_port,
        } => (control_port, pub_port),
        #[cfg(unix)]
        EndpointKind::Ipc { .. } => panic!("expected loopback TCP endpoints"),
    };
    assert_ne!(private_control, 0);
    assert_ne!(private_pub, 0);
    assert_ne!(private_control, private_pub);
    assert_eq!(
        private.endpoint("c").to_str().unwrap(),
        format!("tcp://127.0.0.1:{private_control}")
    );
    assert_eq!(
        private.endpoint("p").to_str().unwrap(),
        format!("tcp://127.0.0.1:{private_pub}")
    );
    assert!(private.unchanged().is_ok());

    let default = resolve_transport(EngineTransport::PlatformDefault);
    #[cfg(unix)]
    assert_eq!(default, ResolvedTransport::UnixIpc);
    #[cfg(not(unix))]
    assert_eq!(default, ResolvedTransport::LoopbackTcp);
    assert_eq!(
        resolve_transport(EngineTransport::LoopbackTcp),
        ResolvedTransport::LoopbackTcp
    );
}

#[test]
fn only_loopback_launches_request_the_curve_bootstrap() {
    let config = EngineConfig::new("engine".into(), "zmq".into());
    for transport in [
        EngineTransport::PlatformDefault,
        EngineTransport::LoopbackTcp,
    ] {
        let private = Private::with_transport(transport).unwrap();
        let command = configure_engine_command(&config, &private);
        let flags = command
            .get_args()
            .filter(|arg| *arg == "--curve-stdin-v1")
            .count();
        assert_eq!(
            flags,
            usize::from(cfg!(windows) || transport == EngineTransport::LoopbackTcp)
        );
    }
}

#[test]
fn log_tail_bounds_output_and_drains_pending_bytes() {
    let mut log = LogTail::new();
    assert_eq!(log.take_pending(), Vec::<u8>::new());
    assert_eq!(log.snapshot(), "");

    log.push(b"hello ");
    log.push(b"world");
    assert_eq!(log.take_pending(), b"hello world");
    assert_eq!(log.take_pending(), Vec::<u8>::new());
    assert_eq!(log.snapshot(), "hello world");

    let oversized = vec![b'x'; LOG_TAIL + 500];
    log.push(&oversized);
    assert_eq!(log.tail.len(), LOG_TAIL);
    assert_eq!(log.pending, LOG_TAIL);
    assert_eq!(log.take_pending().len(), LOG_TAIL);
    assert_eq!(log.take_pending().len(), 0);

    let mut suffix = vec![b'a'; LOG_TAIL - 4];
    suffix.extend_from_slice(b"tail");
    log.push(b"prefix");
    log.push(&suffix);
    assert_eq!(log.tail.len(), LOG_TAIL);
    assert!(log.snapshot().ends_with("tail"));
    assert_eq!(log.take_pending().len(), LOG_TAIL);
}

#[test]
fn loopback_tcp_bound_probes_both_ports_before_reporting_ready() {
    let control = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let events = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let control_port = control.local_addr().unwrap().port();
    let pub_port = events.local_addr().unwrap().port();
    let mut private = Private {
        dir: std::env::temp_dir(),
        name: "probe-test".into(),
        writer: [0; 16],
        endpoints: EndpointKind::LoopbackTcp {
            control_port,
            pub_port,
        },
        track_copies: Vec::new(),
        mixer_samples: Default::default(),
        child_reaped: false,
        verified: false,
    };
    assert!(private.bound().unwrap());
    drop(events);
    assert!(!private.bound().unwrap());
    drop(control);
    assert!(!private.bound().unwrap());
    // Prevent Drop from attempting to remove temp_dir().
    private.dir = PathBuf::from("/nonexistent-blue-probe-dir");
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn loopback_tcp_rejects_mismatched_launch_name_with_wrong_peer() {
    let private = Private::new().unwrap();
    let (mut config, trace) = scripted(&private, "foreign");
    config.transport = EngineTransport::LoopbackTcp;
    let error = EngineSession::start(config, pass(1), program()).unwrap_err();
    assert!(matches!(error, EngineError::WrongPeer), "{error}");
    let control = fs::read_to_string(trace.with_extension("control")).unwrap();
    assert!(control.starts_with("tcp://127.0.0.1:"), "{control}");
    assert_eq!(fs::read(&trace).unwrap(), [9, 0x13]);
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5 with CURVE"]
fn loopback_tcp_never_sends_requests_to_a_plaintext_engine() {
    let private = Private::new().unwrap();
    let (mut config, trace) = scripted(&private, "plaintext");
    config.transport = EngineTransport::LoopbackTcp;
    config.startup_timeout = Duration::from_secs(2);
    let error = EngineSession::start(config, pass(1), program()).unwrap_err();
    assert!(matches!(error, EngineError::Timeout(_)), "{error}");
    assert!(fs::read(&trace).unwrap().is_empty());
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn loopback_tcp_rejects_foreign_tcp_listener_without_hanging() {
    let private = Private::new().unwrap();
    // Bind plain TCP listeners directly on the child's endpoints so a non-ZMQ
    // peer accepts the probe and stalls or rejects ZMTP framing.
    let path = script_path(
        &private,
        "foreign-tcp.sh",
        "python3 -c 'import socket, sys, time
def port(ep): return int(ep.rsplit(\":\", 1)[1])
c = socket.create_server((\"127.0.0.1\", port(sys.argv[1])))
p = socket.create_server((\"127.0.0.1\", port(sys.argv[2])))
conns = []
deadline = time.time() + 10
while time.time() < deadline:
    for s in (c, p):
        s.settimeout(0.05)
        try:
            conn, _ = s.accept()
            conns.append(conn)
        except OSError:
            pass
' \"$2\" \"$4\"",
    );
    let mut config = EngineConfig::new(path, zmq_library());
    config.transport = EngineTransport::LoopbackTcp;
    config.startup_timeout = Duration::from_millis(900);
    config.request_timeout = Duration::from_millis(350);
    let error = EngineSession::start(config, pass(1), program()).unwrap_err();
    assert!(
        matches!(
            error,
            EngineError::WrongPeer | EngineError::Protocol(_) | EngineError::Timeout(_)
        ),
        "{error}"
    );
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn startup_recovery_reaps_before_one_retry_and_admits_only_one_performer() {
    let private = Private::new().unwrap();
    let (mut config, trace) = scripted(&private, "fresh");
    let attempts = private.dir.join("attempts");
    let script = format!(
        r#"log={}
if [ ! -f "$log" ]; then
    echo first > "$log"
    trap 'echo retired >> "$log"; exit 0' TERM
    while :; do :; done
fi
echo second >> "$log"
exec {} "$@""#,
        shell_arg(&attempts),
        shell_arg(&config.executable)
    );
    config.executable = script_path(&private, "slow.sh", &script);
    config.startup_timeout = Duration::from_secs(2);
    let startup = Arc::new(crate::engine::StartupRecovery::default());
    config.startup_recovery = Some(startup.clone());
    let session = EngineSession::start(config, pass(42), program()).unwrap();
    session.stop().unwrap();
    assert!(startup.take_recovered());
    assert!(!startup.take_recovered());
    assert_eq!(
        fs::read_to_string(attempts).unwrap(),
        "first\nretired\nsecond\n"
    );
    let commands = fs::read(trace).unwrap();
    assert_eq!(commands.iter().filter(|&&code| code == 2).count(), 1);
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(unix)]
#[test]
#[ignore = "requires BLUE_ZMQ_LIBRARY 4.3.5"]
fn startup_recovery_failed_manual_restart_cannot_offer_or_launch_again() {
    let private = Private::new().unwrap();
    let trace = private.dir.join("attempts");
    let path = script_path(
        &private,
        "fail.sh",
        &format!("echo launch >> {}\nexit 1", shell_arg(&trace)),
    );
    let mut config = EngineConfig::new(path, zmq_library());
    let startup = Arc::new(crate::engine::StartupRecovery::default());
    config.startup_recovery = Some(startup.clone());
    let worker = thread::spawn(move || EngineSession::start(config, pass(42), program()));
    let start = Instant::now();
    loop {
        if let Some(prompt) = startup.take_prompt() {
            assert_eq!(prompt.failure, StartupFailure::Exited);
            assert!(!prompt.automatic_attempted);
            prompt.restart();
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(5));
        thread::sleep(TICK);
    }
    assert!(matches!(
        worker.join().unwrap(),
        Err(EngineError::Exited { .. })
    ));
    assert!(startup.take_prompt().is_none());
    assert_eq!(fs::read_to_string(trace).unwrap(), "launch\nlaunch\n");
    fs::remove_dir_all(&private.dir).unwrap();
}

#[cfg(windows)]
#[test]
fn staged_recording_sharing_violation_preserves_file_until_reader_closes() {
    use std::os::windows::fs::OpenOptionsExt;
    let mut private = Private::new().unwrap();
    let path = private.dir.join("owned.wav");
    fs::write(&path, b"owned").unwrap();
    private
        .remember_recording(path.clone(), &File::open(&path).unwrap())
        .unwrap();
    let reader = fs::OpenOptions::new()
        .read(true)
        .share_mode(3)
        .open(&path)
        .unwrap();
    let (bound, _pin) = &private.track_copies[0];
    let error = bound.identity.remove_if_same(&path).unwrap_err();
    assert_eq!(error.raw_os_error(), Some(32)); // ERROR_SHARING_VIOLATION
    assert_eq!(fs::read(&path).unwrap(), b"owned");
    drop(reader);
    drop(private);
    assert!(!path.exists());
    assert!(!path.parent().unwrap().exists());
}
