use super::*;
use serde_json::json;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener};

const PING: &str = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
const SUMMARY: &str =
    r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"get_project_summary"}}"#;

fn start() -> Server {
    Server::start(0, &new_credential().unwrap()).unwrap()
}

fn connect(server: &Server) -> TcpStream {
    let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, server.port())).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
}

fn headers(server: &Server, method: &str, target: &str, body: &str) -> String {
    format!(
        "{method} {target} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\nAccept: application/json, text/event-stream\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
        server.port(),
        server.credential(),
        body.len(),
    )
}

fn send(server: &Server, headers: &str, body: &str) -> TcpStream {
    let mut stream = connect(server);
    stream
        .write_all(format!("{headers}\r\n{body}").as_bytes())
        .unwrap();
    stream
}

fn receive(mut socket: TcpStream) -> (u16, String) {
    let mut response = String::new();
    socket.read_to_string(&mut response).unwrap();
    let (head, body) = response.split_once("\r\n\r\n").unwrap();
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    assert!(
        head.lines()
            .any(|line| line == format!("Content-Length: {}", body.len()))
    );
    (status, body.to_owned())
}

fn rpc(server: &Server, body: &str) -> (u16, String) {
    receive(send(server, &headers(server, "POST", "/mcp", body), body))
}

fn parse(response: (u16, String)) -> Value {
    assert_eq!(response.0, 200);
    serde_json::from_str(&response.1).unwrap()
}

fn next_request(server: &Server) -> Request {
    let deadline = Instant::now() + PROJECT_LIMIT;
    loop {
        if let Some(request) = server.next_request() {
            return request;
        }
        assert!(
            Instant::now() < deadline,
            "no summary request reached the host"
        );
        thread::park_timeout(POLL_INTERVAL);
    }
}

#[test]
fn negotiates_lists_and_returns_a_read_only_summary() {
    let server = start();
    let init = parse(rpc(
        &server,
        r#"{"jsonrpc":"2.0","id":"setup","method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#,
    ));
    assert_eq!(init["id"], "setup");
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(init["result"]["serverInfo"]["name"], "Blue");
    assert_eq!(
        init["result"]["capabilities"],
        json!({"resources": {}, "tools": {}})
    );
    let notification = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    assert_eq!(rpc(&server, notification), (202, String::new()));
    assert_eq!(parse(rpc(&server, PING))["result"], json!({}));

    let list = r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#;
    let result = parse(rpc(&server, list));
    let tools = result["result"]["tools"].as_array().unwrap();
    let read_only = tools
        .iter()
        .map(|tool| tool["annotations"]["readOnlyHint"] == true)
        .collect::<Vec<_>>();
    assert_eq!(read_only, [[true; 4].as_slice(), &[false; 7]].concat());
    let overwrites = [
        edit::UPDATE_CODE,
        edit::UPSERT,
        edit::UPDATE_OBJECT,
        edit::SET_PROPERTIES,
    ];
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert_eq!(
            tool["annotations"]["destructiveHint"],
            overwrites.contains(&name),
            "{name}"
        );
    }
    assert!(server.next_request().is_none());

    let socket = send(&server, &headers(&server, "POST", "/mcp", SUMMARY), SUMMARY);
    let data = json!({"title": "Loopback test", "instrumentCount": 3});
    let request = next_request(&server);
    assert_eq!(request.query(), &Query::ProjectSummary);
    request.respond(Ok(data.clone()));
    let response = parse(receive(socket));
    assert_eq!(response["id"], 7);
    let result = &response["result"];
    assert_eq!(result["structuredContent"], data);
    assert_eq!(result["content"][0]["text"], data.to_string());
}

#[test]
fn validates_address_origin_and_bearer_before_dispatch() {
    let server = start();
    let valid = headers(&server, "POST", "/mcp", SUMMARY);
    for (header, status) in [
        (valid.replace("127.0.0.1", "untrusted.invalid"), 403),
        (valid.replace("127.0.0.1:", "127.0.0.1:1"), 403),
        (format!("{valid}Origin: null\r\n"), 403),
        (format!("{valid}Origin: https://untrusted.invalid\r\n"), 403),
        (format!("{valid}Origin: http://127.0.0.1\r\n"), 403),
        (format!("{valid}Host: 127.0.0.1:{}\r\n", server.port()), 400),
        (format!("{valid}Authorization: Bearer invalid\r\n"), 400),
        (valid.replace(server.credential(), "invalid"), 401),
        (
            valid
                .lines()
                .filter(|line| !line.starts_with("Authorization:"))
                .collect::<Vec<_>>()
                .join("\r\n")
                + "\r\n",
            401,
        ),
    ] {
        assert_eq!(receive(send(&server, &header, SUMMARY)).0, status);
        assert!(server.next_request().is_none());
    }

    let valid = headers(&server, "POST", "/mcp", PING).replace("127.0.0.1", "localhost");
    let local = format!("{valid}Origin: http://localhost:{}\r\n", server.port());
    assert_eq!(receive(send(&server, &local, PING)).0, 200);
}

#[test]
fn rejects_unsafe_framing_and_unavailable_endpoints() {
    let server = start();
    let valid = headers(&server, "POST", "/mcp", PING);
    for (header, status) in [
        (valid.replace("POST", "GET"), 405),
        (valid.replace("/mcp", "/mcp?x=1"), 404),
        (valid.replace("application/json\r\n", "text/plain\r\n"), 415),
        (
            valid.replace(&format!("Content-Length: {}\r\n", PING.len()), ""),
            411,
        ),
        (
            valid.replace(
                &format!("Content-Length: {}", PING.len()),
                "Content-Length: 99999999999",
            ),
            413,
        ),
        (
            valid.replace(
                &format!("Content-Length: {}", PING.len()),
                "Content-Length: +1",
            ),
            400,
        ),
        (format!("{valid}Content-Length: 1\r\n"), 400),
        (format!("{valid}Transfer-Encoding: chunked\r\n"), 400),
        (format!("{valid}Content-Encoding: gzip\r\n"), 400),
        (format!("{valid}MCP-Protocol-Version: invalid\r\n"), 400),
    ] {
        assert_eq!(receive(send(&server, &header, PING)).0, status);
    }
    // Use exactly the header budget and leave the header unfinished.
    // A peer that keeps sending after rejection can see a TCP reset.
    let mut oversized = connect(&server);
    let mut unfinished = format!("{valid}X-Extra: ").into_bytes();
    unfinished.resize(8 * 1024, b'a');
    oversized.write_all(&unfinished).unwrap();
    assert_eq!(receive(oversized).0, 431);
    let versioned = format!("{valid}MCP-Protocol-Version: 2025-11-25\r\n");
    assert_eq!(receive(send(&server, &versioned, PING)).0, 200);

    let mut partial = send(&server, &valid, &PING[..17]);
    partial.write_all(&PING.as_bytes()[17..]).unwrap();
    assert_eq!(receive(partial).0, 200);
}

#[test]
fn malformed_messages_and_write_tools_never_reach_the_host() {
    let server = start();
    for (body, code) in [
        ("{", -32700),
        ("[]", -32600),
        (r#"{"jsonrpc":"1.0","id":4,"method":"ping"}"#, -32600),
        (r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#, -32600),
        (r#"{"jsonrpc":"2.0","id":9,"id":8,"method":"ping"}"#, -32600),
        (
            r#"{"jsonrpc":"2.0","id":4,"method":"resources/write"}"#,
            -32601,
        ),
        (
            r#"{"jsonrpc":"2.0","id":4,"method":"resources/read"}"#,
            -32602,
        ),
        (
            r#"{"jsonrpc":"2.0","id":4,"method":"resources/read","params":{"uri":"file:///etc/passwd"}}"#,
            -32602,
        ),
        (
            r#"{"jsonrpc":"2.0","id":4,"method":"resources/read","params":{"uri":"blue://project/summary","path":"other.blue"}}"#,
            -32602,
        ),
        (
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"delete_project"}}"#,
            -32602,
        ),
    ] {
        let response = parse(rpc(&server, body));
        assert_eq!(response["error"]["code"], code);
        assert!(server.next_request().is_none());
    }
    for arguments in [
        r#""get_project_summary","arguments":{"path":"anything"}"#,
        r#""generate_csd","arguments":{"path":"anything"}"#,
        r#""get_instrument","arguments":{}"#,
        r#""get_instrument","arguments":{"instrumentId":" "}"#,
        r#""get_instrument","arguments":{"instrumentId":"1","path":"a"}"#,
    ] {
        let body = format!(
            r#"{{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{{"name":{arguments}}}}}"#
        );
        assert_eq!(parse(rpc(&server, &body))["result"]["isError"], true);
        assert!(server.next_request().is_none());
    }
    let notification = r#"{"jsonrpc":"2.0","method":"notifications/cancelled"}"#;
    assert_eq!(rpc(&server, notification).0, 400);
}

#[test]
fn a_read_cannot_enter_the_permission_queue() {
    let (reply, _result) = mpsc::sync_channel(1);
    let read = Request {
        query: Query::ProjectSummary,
        client: None,
        gone: Arc::default(),
        expires: Instant::now() + PROJECT_LIMIT,
        reply,
    };
    assert!(read.into_change().is_none());
}

#[test]
fn a_full_summary_queue_rejects_only_the_competing_request() {
    let (send, pending) = mpsc::sync_channel(1);
    let (reply, first) = mpsc::sync_channel(1);
    let stop = AtomicBool::new(false);
    let expires = Instant::now() + PROJECT_LIMIT;
    send.try_send(Request {
        query: Query::ProjectSummary,
        client: None,
        gone: Arc::default(),
        expires,
        reply,
    })
    .unwrap();
    let ask = || request_project(&send, Query::ProjectSummary, None, expires, &stop, None);
    assert_eq!(
        ask().unwrap_err(),
        Failure::new("BUSY", "The project summary is busy. Try again.")
    );
    pending
        .recv()
        .unwrap()
        .respond(Ok(json!({"title":"first"})));
    assert_eq!(first.recv().unwrap().unwrap()["title"], "first");
    thread::scope(|scope| {
        let retry = scope.spawn(ask);
        pending
            .recv_timeout(PROJECT_LIMIT)
            .unwrap()
            .respond(Ok(json!({"title":"retry"})));
        assert_eq!(retry.join().unwrap().unwrap()["title"], "retry");
    });
}

#[test]
fn reports_unavailable_and_expired_summaries() {
    let server = start();
    let socket = send(&server, &headers(&server, "POST", "/mcp", SUMMARY), SUMMARY);
    next_request(&server).respond(Err(inspect::no_project()));
    let result = &parse(receive(socket))["result"];
    assert_eq!(result["isError"], true);
    assert_eq!(result["structuredContent"]["code"], "NO_ACTIVE_PROJECT");
    assert_eq!(
        result["content"][0]["text"],
        result["structuredContent"].to_string()
    );
    let socket = send(&server, &headers(&server, "POST", "/mcp", SUMMARY), SUMMARY);
    let result = &parse(receive(socket))["result"];
    assert_eq!(result["isError"], true);
    assert_eq!(
        result["structuredContent"],
        json!({"code": "CANCELLED", "message": "The project summary request expired."})
    );
    assert!(server.next_request().is_none());
}

#[test]
fn a_taken_port_falls_back_on_loopback() {
    let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = taken.local_addr().unwrap().port();
    let server = Server::start(port, &new_credential().unwrap()).unwrap();
    assert!(server.port() > port && server.port() < port.saturating_add(PORT_ATTEMPTS));
    assert_eq!(rpc(&server, PING).0, 200);
    let address = bind(0).unwrap().local_addr().unwrap();
    assert!(address.ip().is_loopback());
}

#[test]
fn only_a_complete_access_key_starts_a_server() {
    for key in ["", "abc", &"A".repeat(64), &"g".repeat(64), &"a".repeat(65)] {
        assert!(Server::start(0, key).is_err(), "{key}");
    }
}

#[test]
fn a_project_that_needs_a_runtime_fails_without_running_it() {
    let marker = std::env::temp_dir().join(format!("blue-mcp-ran-{}", std::process::id()));
    let _ = std::fs::remove_file(&marker);
    let sine = include_str!("../../../../fixtures/sine.blue");
    let object = |kind: &str, content: &str| {
        sine.replace("blue.soundObject.GenericScore", kind)
            .replace("<score>i1 0 2 440 0.2</score>", content)
    };
    let command = format!("touch {}", marker.display());
    let script = format!("open('{}', 'w')", marker.display());
    for xml in [
        object(
            "blue.soundObject.External",
            &format!("<text>i1 0 1</text><commandLine>{command}</commandLine>"),
        ),
        object(
            "blue.soundObject.PythonObject",
            &format!("<pythonCode>{script}</pythonCode>"),
        ),
        object(
            "blue.soundObject.JavaScriptObject",
            "<javaScriptCode>score = ''</javaScriptCode>",
        ),
    ] {
        let mut document = blue_data::project::ProjectDocument::default();
        let report = document.load_xml(&xml, "script.blue", "script");
        assert!(report.ok, "{:?}", report.diagnostics);
        let failure = inspect::csd(&document).unwrap_err();
        assert_eq!(failure.code, "EXECUTION_REQUIRED", "{}", failure.message);
        assert!(!marker.exists());
    }
}

#[test]
fn a_project_with_audio_says_that_the_files_are_not_read() {
    let file = include_str!("../../../../fixtures/sine.blue")
        .replace(
            "blue.soundObject.GenericScore",
            "blue.soundObject.AudioFile",
        )
        .replace(
            "<score>i1 0 2 440 0.2</score>",
            "<soundFileName>private-take.wav</soundFileName>",
        );
    let clip = include_str!("../../../../fixtures/scheduled-track-media.blue");
    for xml in [file.as_str(), clip] {
        let mut document = blue_data::project::ProjectDocument::default();
        let report = document.load_xml(xml, "audio.blue", "audio");
        assert!(report.ok, "{:?}", report.diagnostics);
        let failure = inspect::csd(&document).unwrap_err();
        assert_eq!(failure.code, "UNSUPPORTED_CONTENT");
        assert_eq!(
            failure.message,
            "The CSD needs audio files, and this tool does not read them."
        );
    }
}

#[test]
fn stop_releases_the_port_and_revokes_inflight_requests_and_credentials() {
    let server = start();
    let port = server.port();
    let credential = server.credential().to_owned();
    assert_eq!(credential.len(), 64);
    assert!(credential.bytes().all(|byte| byte.is_ascii_hexdigit()));

    let mut socket = send(&server, &headers(&server, "POST", "/mcp", SUMMARY), SUMMARY);
    let request = next_request(&server);
    drop(server);
    request.respond(Ok(json!({"title": "Old project"})));
    let mut contents = Vec::new();
    socket.read_to_end(&mut contents).unwrap();
    assert!(contents.is_empty());

    // The same port and key work again. A new key refuses the old one.
    let restarted = Server::start(port, &credential).unwrap();
    assert_eq!(restarted.port(), port);
    assert_eq!(rpc(&restarted, PING).0, 200);
    drop(restarted);
    let restarted = start();
    assert_ne!(restarted.credential(), credential);
    let stale =
        headers(&restarted, "POST", "/mcp", PING).replace(restarted.credential(), &credential);
    assert_eq!(receive(send(&restarted, &stale, PING)).0, 401);
    assert_eq!(rpc(&restarted, PING).0, 200);
}

#[test]
fn a_partial_body_does_not_keep_the_worker_alive_on_stop() {
    let server = start();
    let mut socket = connect(&server);
    let header = headers(&server, "POST", "/mcp", PING);
    socket
        .write_all(format!("{header}\r\n{}", &PING[..1]).as_bytes())
        .unwrap();
    let started = Instant::now();
    drop(server);
    assert!(started.elapsed() < Duration::from_secs(1));
    let _ = socket.shutdown(Shutdown::Both);
}

#[test]
fn a_second_client_finishes_while_the_first_request_is_incomplete() {
    let server = start();
    let header = headers(&server, "POST", "/mcp", PING);
    let mut stalled = send(&server, &header, &PING[..1]);

    assert_eq!(parse(rpc(&server, PING))["result"], json!({}));
    stalled.write_all(&PING.as_bytes()[1..]).unwrap();
    assert_eq!(parse(receive(stalled))["result"], json!({}));
}

#[test]
fn a_released_worker_admits_the_next_client_and_stop_cancels_the_rest() {
    let server = start();
    let header = headers(&server, "POST", "/mcp", SUMMARY);
    let mut active = Vec::new();
    for _ in 0..CONNECTION_WORKERS {
        let socket = send(&server, &header, SUMMARY);
        active.push((socket, next_request(&server)));
    }

    let queued = send(&server, &header, SUMMARY);
    let (released, request) = active.pop().unwrap();
    let summary = json!({"title": "Released worker"});
    request.respond(Ok(summary.clone()));
    assert_eq!(
        parse(receive(released))["result"]["structuredContent"],
        summary
    );
    active.push((queued, next_request(&server)));

    drop(server);
    for (mut socket, request) in active {
        request.respond(Ok(json!({"title": "Expired listener"})));
        let mut contents = Vec::new();
        socket.read_to_end(&mut contents).unwrap();
        assert!(contents.is_empty());
    }
}

#[test]
#[ignore = "loopback timing measurement"]
fn measure_partial_body_and_stop_latency() {
    for _ in 0..5 {
        let server = start();
        let header = headers(&server, "POST", "/mcp", PING);

        let started = Instant::now();
        assert_eq!(rpc(&server, PING).0, 200);
        let idle = started.elapsed();

        let stalled = send(&server, &header, &PING[..1]);
        thread::sleep(POLL_INTERVAL * 5);
        let started = Instant::now();
        assert_eq!(rpc(&server, PING).0, 200);
        let behind_stalled = started.elapsed();
        drop(stalled);

        let stalled = send(&server, &header, &PING[..1]);
        thread::sleep(POLL_INTERVAL * 5);
        let started = Instant::now();
        drop(server);
        let shutdown = started.elapsed();
        drop(stalled);

        eprintln!("idle={idle:?} behind_stalled={behind_stalled:?} shutdown={shutdown:?}");
    }
}

#[test]
fn score_objects_dispatches_a_bounded_metadata_request() {
    let server = start();
    let layer = json!({"layerGroupPath": [0, 1, 2], "layerIndex": 3});
    let call = |arguments| {
        json!({
            "jsonrpc": "2.0",
            "id": 19,
            "method": "tools/call",
            "params": { "name": "list_score_objects", "arguments": arguments }
        })
        .to_string()
    };
    for bad in [
        json!({"layer": {"layerGroupPath": [], "layerIndex": 0}}),
        json!({"layer": {"layerGroupPath": [0, 1], "layerIndex": 0}}),
        json!({"layer": {"layerGroupPath": [10001], "layerIndex": 0}}),
        json!({"layer": {"layerGroupPath": [0], "layerIndex": -1}}),
        json!({"layer": layer, "start": 1}),
        json!({"layer": layer, "start": null, "end": 4}),
        json!({"layer": layer, "start": -1, "end": 2}),
        json!({"layer": layer, "start": 4, "end": 4}),
        json!([layer]),
        json!({"layer": [[0], 0]}),
        json!({"layer": layer, "limit": 501}),
        json!({"layer": layer, "offset": 9_007_199_254_740_992u64}),
        json!({"layer": layer, "includeText": true}),
        json!({"layer": layer, "projectPath": "other.blue"}),
    ] {
        assert_eq!(parse(rpc(&server, &call(bad)))["result"]["isError"], true);
        assert!(server.next_request().is_none());
    }

    let body = call(json!({"layer": layer, "start": 0, "end": 4, "offset": 2}));
    let socket = send(&server, &headers(&server, "POST", "/mcp", &body), &body);
    let request = next_request(&server);
    assert_eq!(
        request.query(),
        &Query::ScoreObjects(ScoreObjectsQuery {
            layer: ScoreLayerLocator {
                layer_group_path: vec![0, 1, 2],
                layer_index: 3
            },
            start: Some(0.),
            end: Some(4.),
            offset: 2,
            limit: 100,
        })
    );
    let page = json!({"receipt": {"revision": 7}, "objects": [], "nextOffset": null});
    request.respond(Ok(page.clone()));
    assert_eq!(parse(receive(socket))["result"]["structuredContent"], page);
}

const PLAY: &str = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"transport_play","arguments":{"expected":{"documentId":"d","revision":0,"stateId":"d:0"}}}}"#;

fn play(server: &Server) -> TcpStream {
    send(server, &headers(server, "POST", "/mcp", PLAY), PLAY)
}

fn next_change(server: &Server) -> Request {
    let deadline = Instant::now() + PROJECT_LIMIT;
    loop {
        if let Some(request) = server.next_change() {
            return request;
        }
        assert!(Instant::now() < deadline, "no change reached the host");
        thread::park_timeout(POLL_INTERVAL);
    }
}

fn answer_text(socket: TcpStream) -> Value {
    parse(receive(socket))["result"]["structuredContent"].take()
}

#[test]
fn a_waiting_change_leaves_the_connections_free_and_the_count_bounded() {
    let server = start();
    let waiting: Vec<_> = (0..WAITING_CHANGES)
        .map(|_| {
            let socket = play(&server);
            (socket, next_change(&server))
        })
        .collect();
    // More waiting changes than there are connection workers.
    const { assert!(WAITING_CHANGES > CONNECTION_WORKERS) }
    assert_eq!(parse(rpc(&server, PING))["result"], json!({}));
    assert_eq!(answer_text(play(&server))["code"], "BUSY");
    assert!(server.next_change().is_none() && server.next_request().is_none());
    for (socket, request) in waiting {
        assert!(!request.cancelled());
        request.respond(Ok(json!({"status": "started"})));
        assert_eq!(answer_text(socket)["status"], "started");
    }
    let socket = play(&server);
    next_change(&server).respond(Err(Failure::new("ACCESS_DENIED", "No")));
    assert_eq!(answer_text(socket)["code"], "ACCESS_DENIED");
}

#[test]
fn a_change_is_cancelled_when_its_client_leaves_or_the_server_stops() {
    let server = start();
    let socket = play(&server);
    let request = next_change(&server);
    assert!(!request.cancelled());
    drop(socket);
    let deadline = Instant::now() + PROJECT_LIMIT;
    while !request.cancelled() {
        assert!(Instant::now() < deadline, "the client's leaving was missed");
        thread::park_timeout(POLL_INTERVAL);
    }
    let mut socket = play(&server);
    let request = next_change(&server);
    drop(server);
    let deadline = Instant::now() + PROJECT_LIMIT;
    while !request.cancelled() {
        assert!(Instant::now() < deadline, "the stop was missed");
        thread::park_timeout(POLL_INTERVAL);
    }
    assert_eq!(socket.read(&mut [0; 16]).unwrap(), 0);
}

#[test]
fn a_change_needs_the_key_and_carries_the_clients_own_name() {
    let server = start();
    let valid = headers(&server, "POST", "/mcp", PLAY);
    for wrong in [
        valid.replace(server.credential(), &new_credential().unwrap()),
        valid.replace("Authorization", "X-Authorization"),
    ] {
        assert_eq!(receive(send(&server, &wrong, PLAY)).0, 401);
    }
    assert!(server.next_change().is_none());

    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"Codex \n\u202e","version":"1"}}}"#;
    let mut socket = send(&server, &headers(&server, "POST", "/mcp", init), init);
    let mut response = String::new();
    socket.read_to_string(&mut response).unwrap();
    let session = response
        .lines()
        .find(|line| line.starts_with("Mcp-Session-Id: "))
        .unwrap();
    let named = format!("{valid}{session}\r\n");
    let _socket = send(&server, &named, PLAY);
    assert_eq!(
        next_change(&server).into_change().unwrap().client(),
        Some("Codex \n\u{202e}")
    );
    let _socket = send(&server, &format!("{valid}Mcp-Session-Id: zz\r\n"), PLAY);
    assert_eq!(next_change(&server).client(), None);
}

#[test]
fn write_arguments_follow_electrons_bounds() {
    let server = start();
    let receipt = r#""expected":{"documentId":"d","revision":0,"stateId":"d:0"}"#;
    for (name, arguments) in [
        ("transport_play", String::new()),
        ("transport_play", format!(r#"{receipt},"loop":true"#)),
        (
            "transport_stop",
            r#""expected":{"documentId":" ","revision":0,"stateId":"d"}"#.into(),
        ),
        (
            "set_project_properties",
            format!(r#"{receipt},"changes":{{}}"#),
        ),
        (
            "set_project_properties",
            format!(r#"{receipt},"changes":{{"title":null}}"#),
        ),
        (
            "set_project_properties",
            format!(r#"{receipt},"changes":{{"nchnls":257}}"#),
        ),
        (
            "upsert_instrument",
            format!(r#"{receipt},"instrumentId":"01","changes":{{"name":"a"}}"#),
        ),
        (
            "render_to_disk",
            format!(r#"{receipt},"filename":"../a.wav""#),
        ),
        (
            "render_to_disk",
            format!(r#"{receipt},"filename":"a.wav","destination":"/tmp""#),
        ),
    ] {
        let body = format!(
            r#"{{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{{"name":"{name}","arguments":{{{arguments}}}}}}}"#
        );
        let result = parse(rpc(&server, &body))["result"].take();
        assert_eq!(result["isError"], true, "{name} {arguments}");
        assert!(server.next_change().is_none());
    }
}

#[test]
fn a_render_takes_only_a_plain_new_wav_name() {
    for good in ["a.wav", "My Mix 2.WAV", "con1.wav", "console.wav"] {
        assert_eq!(edit::wav_filename(good), Ok(()), "{good}");
    }
    for bad in [
        "",
        ".",
        "..",
        ".wav",
        " a.wav",
        "a.wav ",
        "a.wav.",
        "a.aif",
        "dir/a.wav",
        r"dir\a.wav",
        "C:a.wav",
        "a\u{0}.wav",
        "a\n.wav",
        "a?.wav",
        "CON.wav",
        "nul.mix.wav",
        "Com1.wav",
        "lpt9.wav",
        "aux .wav",
    ] {
        assert!(edit::wav_filename(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn a_created_instrument_takes_its_id_without_a_leftover_channels_settings() {
    // Instrument 1 would be the temporary ID of the next instrument, and 9 is
    // the requested one. A leftover channel links to each.
    let leftover = |id: &str| {
        format!(r#"<channel association="{id}"><name>Old {id}</name><level>-12</level></channel>"#)
    };
    let xml = format!(
        r#"<blueData version="2.10.1"><arrangement/><mixer><enabled>true</enabled>
        <channelList list="channels">{}{}</channelList></mixer><score/></blueData>"#,
        leftover("1"),
        leftover("9"),
    );
    let mut document = blue_data::project::ProjectDocument::default();
    assert!(document.load_xml(&xml, "mcp.blue", "mcp").ok);
    for id in ["9", "1"] {
        let edit = edit::Edit::Instrument {
            instrument_id: id.into(),
            changes: serde_json::from_value(serde_json::json!({ "name": "New" })).unwrap(),
        };
        let applied =
            edit::apply(&document, &edit).unwrap_or_else(|_| panic!("instrument {id} was refused"));
        let mixer = applied.document.mixer_snapshot();
        let created = mixer
            .channels
            .iter()
            .find(|channel| channel.association == id)
            .unwrap();
        assert_eq!((created.name.as_str(), created.level), ("New", 0.));
        for channel in &mixer.channels {
            if channel.name.starts_with("Old") {
                assert_eq!(channel.level, -12.);
                assert_eq!(
                    channel.association.is_empty(),
                    channel.name == format!("Old {id}")
                );
            }
        }
    }
}
