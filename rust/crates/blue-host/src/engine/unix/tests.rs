use super::*;
use crate::engine::{Control, Curve, CurveKind, EngineSession, Pass};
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
    let mut trace = File::create(trace_path).unwrap();
    let launch = std::env::var("BLUE_ENGINE_SCRIPTED_NAME").unwrap();
    let mut state_requests = 0;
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
            9 if mode == "no-state" => (
                0,
                protocol::CAPABILITIES
                    .replace("engine-state-v1", "missing")
                    .into_bytes(),
            ),
            9 => (0, protocol::CAPABILITIES.as_bytes().to_vec()),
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

    let error = session.set_channel("verified", 1.).unwrap_err();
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
