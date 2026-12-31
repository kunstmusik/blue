mod permission;

use super::{
    FakeStore, Keys, Service, Services, copy_config, copy_key, deselect, poll, restart,
    restart_osc_with, retire, rotate, set_enabled, start, start_saved, status, stop,
};
use crate::settings::{self, SavedKey};
use crate::test_support::{SINE, TARGETS, open_score};
use crate::workbench::Workbench;
use blue_host::mcp::{self, Query, ScoreLayerLocator, ScoreObjectsQuery};
use gpui_kit::{self as gpui, TestAppContext};
use serde_json::{Value, json};
use std::io::{self, ErrorKind, Read as _, Write as _};
use std::net::{Ipv4Addr, TcpListener, TcpStream, UdpSocket};
use std::rc::Rc;

/// Fresh settings in a folder and an empty credential store.
fn prepare(cx: &mut TestAppContext) -> (tempfile::TempDir, std::path::PathBuf, Rc<FakeStore>) {
    crate::test_support::init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    let keys = Rc::<FakeStore>::default();
    cx.update(|cx| {
        settings::install_at(path.clone(), cx);
        cx.set_global(Keys(keys.clone()));
    });
    (dir, path, keys)
}

/// A port that is free for both services.
fn free_port() -> u16 {
    loop {
        let tcp = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let port = tcp.local_addr().unwrap().port();
        if UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).is_ok() {
            return port;
        }
    }
}

/// Turn a service on and return the port that it uses.
fn enable(service: Service, cx: &mut TestAppContext) -> u16 {
    cx.update(|cx| set_enabled(service, true, Some(free_port()), cx));
    cx.run_until_parked();
    port(service, cx).expect("listening")
}

/// Drop everything that a running application holds, then start again.
fn relaunch(path: &std::path::Path, cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.set_global(Services::default());
        settings::install_at(path.to_path_buf(), cx);
        start_saved(cx);
    });
    cx.run_until_parked();
}

fn key(cx: &mut TestAppContext) -> String {
    cx.read(|cx| {
        cx.global::<Services>()
            .mcp
            .as_ref()
            .expect("MCP is listening")
            .credential()
            .to_string()
    })
}

fn port(service: Service, cx: &mut TestAppContext) -> Option<u16> {
    cx.read(|cx| status(service, cx).port)
}

/// Send one request, as a client does, and return its connection.
fn post(method: &str, params: Value, key: &str, cx: &mut TestAppContext) -> TcpStream {
    let port = port(Service::Mcp, cx).expect("MCP is listening");
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string();
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {key}\r\nAccept: application/json, text/event-stream\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len(),
    );
    stream.write_all(request.as_bytes()).unwrap();
    stream
        .set_read_timeout(Some(std::time::Duration::from_millis(1)))
        .unwrap();
    stream
}

/// Serve the interface until the answer has arrived.
fn receive(mut stream: TcpStream, cx: &mut TestAppContext) -> (u16, Value) {
    let token = cx.read(|cx| cx.global::<Services>().monitor.clone().unwrap());
    let response = read_reply(|buffer| {
        cx.update(|cx| assert!(poll(&token, cx)));
        cx.run_until_parked();
        stream.read(buffer)
    })
    .expect("read a complete MCP test response");
    let response = String::from_utf8(response).unwrap();
    let (head, body) = response.split_once("\r\n\r\n").unwrap();
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, serde_json::from_str(body).unwrap_or(Value::Null))
}

// The host sends one Content-Length frame. Windows can reset the connection
// after an early refusal, so don't wait for EOF once the reply is complete.
fn read_reply(mut read: impl FnMut(&mut [u8]) -> io::Result<usize>) -> io::Result<Vec<u8>> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut response = Vec::new();
    let mut buffer = [0; 8192];
    while std::time::Instant::now() < deadline {
        match read(&mut buffer) {
            Ok(0) => {
                return Err(io::Error::new(
                    ErrorKind::UnexpectedEof,
                    "truncated MCP reply",
                ));
            }
            Ok(n) => response.extend_from_slice(&buffer[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(e) => return Err(e),
        }
        let Some(end) = response.windows(4).position(|s| s == b"\r\n\r\n") else {
            continue;
        };
        let length = std::str::from_utf8(&response[..end])
            .expect("MCP response headers")
            .lines()
            .find_map(|line| line.strip_prefix("Content-Length: "))
            .expect("missing MCP Content-Length")
            .parse::<usize>()
            .expect("invalid MCP Content-Length");
        let received = response.len() - end - 4;
        assert!(received <= length, "oversized MCP reply");
        if received == length {
            return Ok(response);
        }
    }
    Err(io::Error::new(
        ErrorKind::TimedOut,
        "MCP reply exceeded five seconds",
    ))
}

#[test]
fn fragmented_mcp_reply_stops_at_its_length_and_rejects_early_disconnects() {
    let refused = b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Bearer\r\nContent-Length: 0\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n";
    let mut first_read = Some(refused.as_slice());
    let reply = read_reply(|buffer| {
        first_read
            .take()
            .expect("read past the empty 401 reply")
            .read(buffer)
    })
    .unwrap();
    assert_eq!(reply, refused);

    let head = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r";
    let mut parts = [
        Ok(head.as_slice()),
        Err(ErrorKind::Interrupted),
        Err(ErrorKind::WouldBlock),
        Ok(b"\n{"),
        Err(ErrorKind::TimedOut),
        Ok(b"}"),
    ]
    .into_iter();
    let reply = read_reply(|buffer| {
        let mut part = parts.next().expect("read past the complete reply")?;
        part.read(buffer)
    })
    .unwrap();
    assert_eq!(reply, [head.as_slice(), b"\n{}"].concat());

    let truncated = [head.as_slice(), b"\n{"].concat();
    for kind in [ErrorKind::UnexpectedEof, ErrorKind::ConnectionReset] {
        let mut short = truncated.as_slice();
        let result = read_reply(|buffer| {
            if short.is_empty() && kind == ErrorKind::ConnectionReset {
                return Err(kind.into());
            }
            short.read(buffer)
        });
        assert_eq!(result.unwrap_err().kind(), kind);
    }
}

fn call(tool: &str, cx: &mut TestAppContext) -> Value {
    let key = key(cx);
    let stream = post("tools/call", json!({"name": tool}), &key, cx);
    let (status, mut answer) = receive(stream, cx);
    assert_eq!(status, 200, "{answer}");
    answer["result"]["structuredContent"].take()
}

fn inspect(owner: &Workbench, query: Query, cx: &gpui_kit::App) -> Value {
    owner
        .control_inspect(&query, cx)
        .unwrap_or_else(|_| panic!("refused {query:?}"))
}

#[gpui::test]
fn servers_are_off_until_enabled_then_start_with_the_application(cx: &mut TestAppContext) {
    let (_dir, path, keys) = prepare(cx);
    cx.update(start_saved);
    cx.run_until_parked();
    assert_eq!(port(Service::Osc, cx), None);
    assert_eq!(port(Service::Mcp, cx), None);
    assert_eq!(
        keys.reads.get(),
        0,
        "the store is not read while MCP is off"
    );

    let osc = enable(Service::Osc, cx);
    let mcp = enable(Service::Mcp, cx);
    assert_eq!(port(Service::Osc, cx), Some(osc));
    assert_eq!(port(Service::Mcp, cx), Some(mcp));
    let first = key(cx);
    assert_eq!(keys.value.borrow().as_deref(), Some(first.as_bytes()));
    let saved = std::fs::read_to_string(&path).unwrap();
    assert!(saved.contains(&mcp.to_string()));
    assert!(!saved.contains(&first), "the key is in the settings file");

    relaunch(&path, cx);
    assert_eq!(port(Service::Osc, cx), Some(osc));
    assert_eq!(port(Service::Mcp, cx), Some(mcp));
    assert_eq!(key(cx), first);
    cx.update(|cx| {
        assert!(copy_key(cx));
        assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), first);
        assert!(copy_config(mcp::Client::Cursor, cx));
        let text = cx.read_from_clipboard().unwrap().text().unwrap();
        assert!(text.contains(&first) && text.contains(&mcp.to_string()));
    });

    cx.update(|cx| {
        set_enabled(Service::Osc, false, None, cx);
        set_enabled(Service::Mcp, false, None, cx);
    });
    assert!(UdpSocket::bind((Ipv4Addr::UNSPECIFIED, osc)).is_ok());
    assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, mcp)).is_err());
    cx.update(|cx| assert!(!copy_key(cx)));
    relaunch(&path, cx);
    assert_eq!(port(Service::Osc, cx), None);
    assert_eq!(port(Service::Mcp, cx), None);
}

#[gpui::test]
fn a_port_that_cannot_be_opened_is_reported_and_does_not_stop_the_start(cx: &mut TestAppContext) {
    let (_dir, path, _keys) = prepare(cx);
    // No port follows the last one, so there is nothing to fall back to.
    let _udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, u16::MAX));
    let _tcp = TcpListener::bind((Ipv4Addr::LOCALHOST, u16::MAX));
    cx.update(|cx| {
        set_enabled(Service::Osc, true, Some(u16::MAX), cx);
        set_enabled(Service::Mcp, true, Some(u16::MAX), cx);
    });
    cx.run_until_parked();
    relaunch(&path, cx);
    cx.read(|cx| {
        for service in [Service::Osc, Service::Mcp] {
            assert_eq!(status(service, cx).port, None);
            assert!(status(service, cx).error.is_some());
        }
    });
}

#[gpui::test]
fn without_a_credential_store_the_key_lasts_for_the_session(cx: &mut TestAppContext) {
    let (_dir, path, keys) = prepare(cx);
    keys.locked.set(true);
    enable(Service::Mcp, cx);
    let first = key(cx);
    cx.read(|cx| {
        assert_eq!(status(Service::Mcp, cx).key_saved, Some(false));
        assert_eq!(settings::current(cx).mcp.key, SavedKey::None);
    });
    assert!(!std::fs::read_to_string(&path).unwrap().contains(&first));
    // Turning MCP off and on keeps the key of this session.
    cx.update(|cx| set_enabled(Service::Mcp, false, None, cx));
    enable(Service::Mcp, cx);
    assert_eq!(key(cx), first);
    relaunch(&path, cx);
    assert_ne!(key(cx), first);
}

#[gpui::test]
fn a_saved_key_that_cannot_be_read_is_never_replaced(cx: &mut TestAppContext) {
    let (_dir, path, keys) = prepare(cx);
    enable(Service::Mcp, cx);
    let first = key(cx);

    keys.locked.set(true);
    relaunch(&path, cx);
    cx.read(|cx| {
        let status = status(Service::Mcp, cx);
        assert!(status.locked && status.port.is_none() && status.error.is_some());
    });
    assert_eq!(keys.value.borrow().as_deref(), Some(first.as_bytes()));
    // Another port does not make a key, and the reason stays in view.
    cx.update(|cx| super::set_port(Service::Mcp, free_port(), cx));
    cx.run_until_parked();
    assert!(cx.read(|cx| status(Service::Mcp, cx).error.is_some()));
    keys.locked.set(false);
    cx.update(super::retry);
    cx.run_until_parked();
    assert_eq!(key(cx), first);

    *keys.value.borrow_mut() = Some(b"not a key".to_vec());
    relaunch(&path, cx);
    assert!(cx.read(|cx| status(Service::Mcp, cx).locked));
    assert_eq!(keys.value.borrow().as_deref(), Some(&b"not a key"[..]));
}

#[gpui::test]
fn rotating_refuses_the_old_key_now_and_after_a_restart(cx: &mut TestAppContext) {
    let (_dir, path, keys) = prepare(cx);
    enable(Service::Mcp, cx);
    let first = key(cx);

    cx.update(|cx| {
        rotate(cx);
        // Before the store has answered.
        assert_eq!(status(Service::Mcp, cx).port, None);
    });
    cx.run_until_parked();
    let second = key(cx);
    assert_ne!(second, first);
    let stream = post("ping", json!({}), &first, cx);
    assert_eq!(receive(stream, cx).0, 401);
    relaunch(&path, cx);
    assert_eq!(key(cx), second);

    // The store refuses both the removal and the replacement.
    keys.read_only.set(true);
    cx.update(rotate);
    cx.run_until_parked();
    let third = key(cx);
    assert_ne!(third, second);
    cx.read(|cx| {
        let status = status(Service::Mcp, cx);
        assert_eq!(status.key_saved, Some(false));
        assert!(status.error.unwrap().contains("old key stays refused"));
        assert_eq!(settings::current(cx).mcp.key, SavedKey::Revoked);
    });
    assert_eq!(keys.value.borrow().as_deref(), Some(second.as_bytes()));
    relaunch(&path, cx);
    assert_ne!(key(cx), second);
    keys.read_only.set(false);
    relaunch(&path, cx);
    assert_ne!(key(cx), second);
    assert_eq!(keys.value.borrow().as_deref(), Some(key(cx).as_bytes()));
}

/// Make every later save fail, as for a file that changed on disk.
fn break_settings(path: &std::path::Path) {
    let mut text = std::fs::read_to_string(path).unwrap();
    text.push(' ');
    std::fs::write(path, text).unwrap();
}

#[gpui::test]
fn a_change_that_could_not_be_saved_is_saved_again(cx: &mut TestAppContext) {
    let (_dir, path, keys) = prepare(cx);
    enable(Service::Osc, cx);
    enable(Service::Mcp, cx);
    break_settings(&path);

    let port = free_port();
    for attempt in 0..2 {
        cx.update(|cx| super::set_port(Service::Osc, port, cx));
        cx.read(|cx| assert!(status(Service::Osc, cx).error.is_some(), "{attempt}"));
    }

    keys.read_only.set(true);
    for attempt in 0..2 {
        cx.update(rotate);
        cx.run_until_parked();
        let error = cx.read(|cx| status(Service::Mcp, cx).error.unwrap());
        assert!(
            error.contains("may be accepted again"),
            "{attempt}: {error}"
        );
    }
    let warned = |cx: &mut TestAppContext| {
        cx.run_until_parked();
        cx.read(|cx| status(Service::Mcp, cx).error)
            .is_some_and(|error| error.contains("may be accepted again"))
    };
    // The warning stays until a new key is saved.
    cx.update(super::retry);
    assert!(warned(cx));
    let active = cx.read(|cx| status(Service::Mcp, cx).port.unwrap());
    cx.update(|cx| super::restart(Service::Mcp, active, cx));
    assert!(warned(cx));
    keys.read_only.set(false);
    cx.update(rotate);
    assert!(!warned(cx));
}

#[gpui::test]
fn applying_a_busy_port_again_does_not_move_to_another(cx: &mut TestAppContext) {
    let (_dir, _path, _keys) = prepare(cx);
    let preferred = free_port();
    let tcp = TcpListener::bind((Ipv4Addr::LOCALHOST, preferred)).unwrap();
    let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, preferred)).unwrap();
    cx.update(|cx| {
        set_enabled(Service::Osc, true, Some(preferred), cx);
        set_enabled(Service::Mcp, true, Some(preferred), cx);
    });
    cx.run_until_parked();
    let fallbacks = [Service::Osc, Service::Mcp].map(|service| port(service, cx).unwrap());
    for (service, fallback) in [Service::Osc, Service::Mcp].into_iter().zip(fallbacks) {
        assert_ne!(fallback, preferred);
        cx.update(|cx| super::set_port(service, preferred, cx));
        assert_eq!(port(service, cx), Some(fallback));
        assert!(cx.read(|cx| status(service, cx).error.is_some()));
    }
    drop((tcp, udp));
    for service in [Service::Osc, Service::Mcp] {
        cx.update(|cx| super::set_port(service, preferred, cx));
        assert_eq!(port(service, cx), Some(preferred));
        assert!(cx.read(|cx| status(service, cx).error.is_none()));
    }
}

#[gpui::test]
fn retry_reads_the_store_again_and_keeps_the_session_key(cx: &mut TestAppContext) {
    let (_dir, _path, keys) = prepare(cx);
    keys.locked.set(true);
    enable(Service::Mcp, cx);
    let session = key(cx);
    let retry = |cx: &mut TestAppContext| {
        cx.update(super::retry);
        cx.run_until_parked();
    };
    retry(cx);
    assert_eq!(key(cx), session);
    keys.locked.set(false);
    retry(cx);
    assert_eq!(key(cx), session);
    assert_eq!(keys.value.borrow().as_deref(), Some(session.as_bytes()));
    assert_eq!(cx.read(|cx| status(Service::Mcp, cx).key_saved), Some(true));
}

#[gpui::test]
fn retry_after_lost_settings_finds_the_saved_key(cx: &mut TestAppContext) {
    let (_dir, _path, keys) = prepare(cx);
    let saved = mcp::new_credential().unwrap();
    *keys.value.borrow_mut() = Some(saved.clone().into_bytes());
    keys.locked.set(true);
    enable(Service::Mcp, cx);
    assert_ne!(key(cx), saved);
    keys.locked.set(false);
    cx.update(super::retry);
    cx.run_until_parked();
    assert_eq!(key(cx), saved);
}

#[gpui::test]
fn turning_mcp_off_while_the_store_is_read_leaves_nothing_locked(cx: &mut TestAppContext) {
    let (_dir, path, keys) = prepare(cx);
    enable(Service::Mcp, cx);
    let first = key(cx);
    cx.update(|cx| set_enabled(Service::Mcp, false, None, cx));
    relaunch(&path, cx);

    keys.locked.set(true);
    cx.update(|cx| {
        set_enabled(Service::Mcp, true, None, cx);
        set_enabled(Service::Mcp, false, None, cx);
    });
    cx.run_until_parked();
    cx.read(|cx| {
        let status = status(Service::Mcp, cx);
        assert!(!status.locked && status.error.is_none() && status.port.is_none());
    });
    keys.locked.set(false);
    enable(Service::Mcp, cx);
    assert_eq!(key(cx), first);
}

#[gpui::test]
fn a_rotation_that_makes_no_key_promises_none(cx: &mut TestAppContext) {
    let (_dir, _path, keys) = prepare(cx);
    enable(Service::Mcp, cx);
    keys.no_keys.set(true);
    cx.update(rotate);
    cx.run_until_parked();
    cx.read(|cx| {
        let status = status(Service::Mcp, cx);
        assert_eq!(status.port, None);
        assert_eq!(status.error.as_deref(), Some("No random source."));
    });
}

#[gpui::test]
fn requests_read_the_project_that_is_active_when_they_arrive(cx: &mut TestAppContext) {
    let (_dir, _path, _keys) = prepare(cx);
    enable(Service::Mcp, cx);
    assert_eq!(call("get_project_summary", cx)["code"], "NO_ACTIVE_PROJECT");
    assert_eq!(call("generate_csd", cx)["code"], "NO_ACTIVE_PROJECT");

    let (_dir, first, mut view) = open_score(cx, SINE, true);
    let (_dir, second, mut other) = open_score(cx, TARGETS, true);
    let activate = |owner: &gpui_kit::Entity<Workbench>, view: &mut gpui_kit::VisualTestContext| {
        view.update(|window, cx| {
            owner.update(cx, |owner, cx| {
                owner.select_for_control(window.window_handle(), cx)
            });
        });
    };
    let title = |owner: &gpui_kit::Entity<Workbench>, cx: &mut TestAppContext| {
        cx.read(|cx| inspect(owner.read(cx), Query::ProjectSummary, cx)["title"].clone())
    };
    let (first_title, second_title) = (title(&first, cx), title(&second, cx));
    assert_ne!(first_title, second_title);
    activate(&first, &mut view);
    assert_eq!(call("get_project_summary", cx)["title"], first_title);
    assert!(
        call("generate_csd", cx)["csd"]
            .as_str()
            .unwrap()
            .contains("<CsoundSynthesizer>")
    );
    activate(&second, &mut other);
    assert_eq!(call("get_project_summary", cx)["title"], second_title);
    cx.update(|cx| retire(first.entity_id(), cx));
    assert_eq!(call("get_project_summary", cx)["title"], second_title);

    // The project changes while its CSD is being compiled.
    let key = key(cx);
    let stream = post("tools/call", json!({"name": "generate_csd"}), &key, cx);
    let token = cx.read(|cx| cx.global::<Services>().monitor.clone().unwrap());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while !cx.read(|cx| cx.global::<Services>().compiling) {
        assert!(std::time::Instant::now() < deadline, "No request arrived");
        cx.update(|cx| assert!(poll(&token, cx)));
    }
    activate(&first, &mut view);
    let (_, answer) = receive(stream, cx);
    assert_eq!(answer["result"]["structuredContent"]["code"], "CONFLICT");

    cx.update(|cx| retire(first.entity_id(), cx));
    assert_eq!(call("get_project_summary", cx)["code"], "NO_ACTIVE_PROJECT");
}

#[gpui::test]
fn osc_drops_messages_while_no_project_is_open(cx: &mut TestAppContext) {
    let (_dir, _path, _keys) = prepare(cx);
    let port = enable(Service::Osc, cx);
    let token = cx.read(|cx| cx.global::<Services>().monitor.clone().unwrap());
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    sender
        .send_to(b"/score/play\0,\0\0\0", (Ipv4Addr::LOCALHOST, port))
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while cx.read(|cx| cx.global::<Services>().osc_received) == 0 {
        assert!(std::time::Instant::now() < deadline, "No message arrived");
        cx.update(|cx| assert!(poll(&token, cx)));
    }
    cx.update(|cx| {
        deselect(cx);
        stop(Service::Osc, cx);
        assert!(!poll(&token, cx));
    });
}

#[gpui::test]
fn queued_local_bundle_preserves_order_and_respects_the_project_modal(cx: &mut TestAppContext) {
    use gpui_kit::component::WindowExt;
    let xml = TARGETS.replacen(
        "<score>",
        r#"<markersList><marker name="Pickup" time="0.5"/></markersList><renderStartTime>1</renderStartTime><score>"#,
        1,
    );
    let (_dir, owner, mut view) = open_score(cx, &xml, true);
    let (port, token) = view.update(|window, cx| {
        owner.update(cx, |wb, cx| {
            wb.select_for_control(window.window_handle(), cx)
        });
        start(Service::Osc, 0, cx);
        window.open_dialog(cx, |dialog, _, _| dialog.title("Working"));
        (
            status(Service::Osc, cx).port.unwrap(),
            cx.global::<Services>().monitor.clone().unwrap(),
        )
    });
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let revision = |cx: &gpui_kit::App| {
        inspect(owner.read(cx), Query::ProjectSummary, cx)["receipt"]["revision"]
            .as_u64()
            .unwrap()
    };
    let initial = cx.read(revision);
    let mut bundle = b"#bundle\0\0\0\0\0\0\0\0\x01".to_vec();
    for packet in [
        &b"/score/rewind\0\0\0,\0\0\0"[..],
        &b"/score/markerNext\0\0\0,\0\0\0"[..],
    ] {
        bundle.extend((packet.len() as u32).to_be_bytes());
        bundle.extend(packet);
    }
    for (count, expected) in [(2, initial), (4, initial + 2)] {
        sender
            .send_to(&bundle, (Ipv4Addr::LOCALHOST, port))
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while cx.read(|cx| cx.global::<Services>().osc_received) < count {
            cx.update(|cx| assert!(poll(&token, cx)));
            assert!(
                std::time::Instant::now() < deadline,
                "No local bundle received: {:?}",
                cx.read(|cx| status(Service::Osc, cx).error)
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert_eq!(cx.read(revision), expected);
        if expected == initial {
            view.update(|window, cx| window.close_dialog(cx));
        }
    }
    cx.update(|cx| stop(Service::Osc, cx));
}

#[gpui::test]
fn score_object_pages_use_committed_layer_indices_and_half_open_ranges(cx: &mut TestAppContext) {
    let item = |name: &str, start, duration| {
        format!(
            r#"<soundObject type="blue.soundObject.GenericScore"><name>{name}</name>
            <startTime>{start}</startTime><subjectiveDuration>{duration}</subjectiveDuration>
            <score>; PRIVATE SCORE BODY</score></soundObject>"#
        )
    };
    let xml = TARGETS.replace(
        r#"<soundLayer name="Inner">"#,
        &format!(
            r#"<soundLayer name="Inner">{}{}{}{}"#,
            item("At end", 4, 1),
            item("Touching start", 1, 1),
            item("Point at start", 2, 0),
            item("Same start", 2, 1),
        ),
    );
    let (_dir, owner, _view) = open_score(cx, &xml, true);
    cx.read(|cx| {
        let owner = owner.read(cx);
        let summary = inspect(owner, Query::ProjectSummary, cx);
        let mut query = ScoreObjectsQuery {
            layer: ScoreLayerLocator {
                layer_group_path: vec![0, 0, 1],
                layer_index: 0,
            },
            start: Some(2.),
            end: Some(4.),
            offset: 0,
            limit: 1,
        };
        let page = inspect(owner, Query::ScoreObjects(query.clone()), cx);
        assert_eq!(page["receipt"], summary["receipt"]);
        assert_eq!(page["nextOffset"], 1);
        assert_eq!(
            page["objects"],
            json!([{
                "locator": { "layerGroupPath": [0, 0, 1], "layerIndex": 0, "objectIndex": 2 },
                "type": "GenericScore", "name": "Point at start", "start": 2.0, "duration": 0.0,
                "text": "; PRIVATE SCORE BODY"
            }])
        );
        query.offset = 1;
        let second = inspect(owner, Query::ScoreObjects(query.clone()), cx);
        assert_eq!(second["objects"][0]["name"], "Same start");
        assert_eq!(second["objects"][0]["locator"]["objectIndex"], 3);
        assert!(second["nextOffset"].is_null());
        query.offset = 100;
        let empty = inspect(owner, Query::ScoreObjects(query.clone()), cx);
        assert_eq!(empty["objects"], json!([]));
        assert!(empty["nextOffset"].is_null());
        query.layer.layer_index = 99;
        assert!(
            owner
                .control_inspect(&Query::ScoreObjects(query), cx)
                .is_err()
        );
        assert_eq!(inspect(owner, Query::ProjectSummary, cx), summary);
    });
}

#[gpui::test]
fn osc_restart_preserves_the_listener_on_bind_failure_and_drops_old_input(cx: &mut TestAppContext) {
    let (_dir, owner, mut view) = open_score(cx, TARGETS, true);
    view.update(|window, cx| {
        owner.update(cx, |wb, cx| {
            wb.select_for_control(window.window_handle(), cx)
        });
        start(Service::Osc, 0, cx);
        let port = status(Service::Osc, cx).port.unwrap();
        let token = cx.global::<Services>().monitor.clone().unwrap();
        restart_osc_with(1, cx, |_| Err("Could not bind OSC".into()));
        assert_eq!(status(Service::Osc, cx).port, Some(port));
        assert!(status(Service::Osc, cx).error.is_some());

        let send = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        // A successful UDP send does not mean the listener has received it.
        // Consume the first command so the second is provably pending at restart.
        let mut bundle = b"#bundle\0\0\0\0\0\0\0\0\x01".to_vec();
        let rewind = b"/score/rewind\0\0\0,\0\0\0";
        for _ in 0..2 {
            bundle.extend((rewind.len() as u32).to_be_bytes());
            bundle.extend(rewind);
        }
        send.send_to(&bundle, (Ipv4Addr::LOCALHOST, port)).unwrap();
        let listener = cx.global::<Services>().osc.as_ref().unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            if let Some(command) = listener.next_command() {
                assert_eq!(command, blue_host::osc::Command::ScoreRewind);
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "No OSC bundle received"
            );
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        restart(Service::Osc, port, cx);
        assert!(status(Service::Osc, cx).error.is_none());
        assert!(poll(&token, cx));
        assert_eq!(cx.global::<Services>().osc_received, 0);

        restart(Service::Osc, 0, cx);
        assert_ne!(status(Service::Osc, cx).port, Some(port));
        assert!(UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).is_ok());
        assert!(poll(&token, cx));
        assert_eq!(cx.global::<Services>().osc_received, 0);
        stop(Service::Osc, cx);
        assert!(!poll(&token, cx));
    });
}
