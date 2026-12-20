use super::*;
use crate::engine::{
    AutomationUpdate, Control, Curve, CurveKind, DeliveryError, EngineSession, Pass,
};
use std::{io::Write, os::unix::fs::PermissionsExt};

fn pass(id: u64) -> Pass {
    Pass {
        document: "host-test".into(),
        revision: 1,
        id,
    }
}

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

fn script_path(private: &Private, name: &str, body: &str) -> PathBuf {
    let script = private.dir.join(name);
    fs::write(&script, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o700)).unwrap();
    script
}

// This harness becomes a deliberately small owned REP/PUB child when the
// opt-in tests below exec its unit test binary as the supplied engine.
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
    let control = context.test_binder(4, &arguments("BLUE_ENGINE_SCRIPTED_CONTROL"));
    let _events = context.test_binder(1, &arguments("BLUE_ENGINE_SCRIPTED_PUB"));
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
    let mut writer = Vec::new();
    let mut bytes = vec![0; 4096];
    loop {
        let Some(n) = control.recv(&mut bytes).unwrap() else {
            thread::sleep(TICK);
            continue;
        };
        assert!(n >= 5);
        let code = bytes[0];
        trace.write_all(&[code]).unwrap();
        if code == 2 && mode == "lost" {
            loop {
                thread::sleep(POLL)
            }
        }
        let (status, payload) = match code {
            9 if mode == "bad-meter" => (0,protocol::CAPABILITIES.replace("\"engine-state-v1\"", "\"engine-state-v1\",\"ordinary-terminal-v1\",\"ordinary-meter-windows-v1\"").into_bytes()),
            8 if mode == "bad-meter" => {
                state_requests += 1;
                let frames=state_requests*32;
                (0, format!(r#"{{"state":"running","stopReason":"none","engineCreated":true,"running":true,"sampleFrames":{frames},"sampleRate":48000,"ksmps":32,"sequence":4,"passId":1,"lastError":""}}"#).into_bytes())
            }
            0x0d if mode == "bad-meter" => (0,vec![1,2]),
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
            0x27 if mode.starts_with("automation-") => {
                let mut ids = vec![2, 0];
                ids.extend_from_slice(&1_u32.to_le_bytes());
                ids.extend_from_slice(&2_u32.to_le_bytes());
                (0, ids)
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
                        "ordered-gates" | "ordered-bad-echo" => receipt.push(0),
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
        assert!(control.send(&reply).unwrap());
    }
}

fn shell_arg(path: &std::path::Path) -> String {
    format!("'{}'", path.to_str().unwrap().replace('\'', "'\"'\"'"))
}

fn scripted(private: &Private, mode: &str) -> (EngineConfig, PathBuf) {
    let trace = private.dir.join(mode);
    let bin = std::env::current_exe().unwrap();
    let body = format!(
        "export BLUE_ENGINE_SCRIPTED_PEER={mode} BLUE_ENGINE_SCRIPTED_ZMQ={} \
         BLUE_ENGINE_SCRIPTED_TRACE={} BLUE_ENGINE_SCRIPTED_CONTROL=\"$2\" \
         BLUE_ENGINE_SCRIPTED_PUB=\"$4\" BLUE_ENGINE_SCRIPTED_NAME=\"$6\"\n\
         exec {} --exact engine::unix::tests::scripted_peer",
        shell_arg(&zmq_library()),
        shell_arg(&trace),
        shell_arg(&bin)
    );
    let path = script_path(private, &format!("{mode}.sh"), &body);
    let mut config = EngineConfig::new(path, zmq_library());
    config.request_timeout = Duration::from_millis(500);
    (config, trace)
}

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

    let (config, trace) = scripted(&private, "lost");
    let error = EngineSession::start(config, pass(2), program()).unwrap_err();
    assert!(
        matches!(error, EngineError::Timeout("COMPILE_ORC")),
        "{error}"
    );
    assert_eq!(fs::read(trace).unwrap(), [9, 0x13, 0x0a, 4, 4, 4, 4, 2]);

    let (config, trace) = scripted(&private, "reject");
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
