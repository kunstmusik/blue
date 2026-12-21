use super::*;
use serde_json::json;
use std::io::{Read, Write};
use std::net::Shutdown;

const PING: &str = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
const SUMMARY: &str =
    r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"get_project_summary"}}"#;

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
    let server = Server::start(0).unwrap();
    let init = parse(rpc(
        &server,
        r#"{"jsonrpc":"2.0","id":"setup","method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#,
    ));
    assert_eq!(init["id"], "setup");
    assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(init["result"]["capabilities"], json!({"tools": {}}));
    let notification = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    assert_eq!(rpc(&server, notification), (202, String::new()));
    assert_eq!(parse(rpc(&server, PING))["result"], json!({}));

    let list = r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#;
    let result = parse(rpc(&server, list));
    let tools = result["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 2);
    assert_eq!(tools[1]["name"], "list_score_objects");
    assert_eq!(tools[1]["annotations"]["readOnlyHint"], true);
    assert_eq!(tools[0]["name"], "get_project_summary");
    assert_eq!(tools[0]["annotations"]["readOnlyHint"], true);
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
    let server = Server::start(0).unwrap();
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
    let server = Server::start(0).unwrap();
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
    let server = Server::start(0).unwrap();
    for (body, code) in [
        ("{", -32700),
        ("[]", -32600),
        (r#"{"jsonrpc":"1.0","id":4,"method":"ping"}"#, -32600),
        (r#"{"jsonrpc":"2.0","id":null,"method":"ping"}"#, -32600),
        (r#"{"jsonrpc":"2.0","id":9,"id":8,"method":"ping"}"#, -32600),
        (
            r#"{"jsonrpc":"2.0","id":4,"method":"resources/read"}"#,
            -32601,
        ),
        (
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"render_to_disk"}}"#,
            -32602,
        ),
        (
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"get_project_summary","arguments":{"path":"anything"}}}"#,
            -32602,
        ),
    ] {
        let response = parse(rpc(&server, body));
        assert_eq!(response["error"]["code"], code);
        assert!(server.next_request().is_none());
    }
    let notification = r#"{"jsonrpc":"2.0","method":"notifications/cancelled"}"#;
    assert_eq!(rpc(&server, notification).0, 400);
}

#[test]
fn a_full_summary_queue_rejects_only_the_competing_request() {
    let (send, pending) = mpsc::sync_channel(1);
    let (reply, first) = mpsc::sync_channel(1);
    let stop = AtomicBool::new(false);
    let expires = Instant::now() + PROJECT_LIMIT;
    send.try_send(Request {
        query: Query::ProjectSummary,
        expires,
        reply,
    })
    .unwrap();
    assert_eq!(
        request_project(&send, Query::ProjectSummary, expires, &stop).unwrap_err(),
        "The project summary is busy. Try again."
    );
    pending
        .recv()
        .unwrap()
        .respond(Ok(json!({"title":"first"})));
    assert_eq!(first.recv().unwrap().unwrap()["title"], "first");
    thread::scope(|scope| {
        let retry = scope.spawn(|| request_project(&send, Query::ProjectSummary, expires, &stop));
        pending
            .recv_timeout(PROJECT_LIMIT)
            .unwrap()
            .respond(Ok(json!({"title":"retry"})));
        assert_eq!(retry.join().unwrap().unwrap()["title"], "retry");
    });
}

#[test]
fn reports_unavailable_oversized_and_expired_summaries() {
    let server = Server::start(0).unwrap();
    for (value, message) in [
        (Err("No active project.".into()), "No active project."),
        (
            Ok(json!({"title": "a".repeat(70 * 1024)})),
            "The project summary exceeds the response limit.",
        ),
    ] {
        let socket = send(&server, &headers(&server, "POST", "/mcp", SUMMARY), SUMMARY);
        next_request(&server).respond(value);
        let result = &parse(receive(socket))["result"];
        assert_eq!(result["isError"], true);
        assert_eq!(result["content"][0]["text"], message);
    }
    let socket = send(&server, &headers(&server, "POST", "/mcp", SUMMARY), SUMMARY);
    let result = &parse(receive(socket))["result"];
    assert_eq!(result["isError"], true);
    assert_eq!(
        result["content"][0]["text"],
        "The project summary request expired."
    );
    assert!(server.next_request().is_none());
}

#[test]
fn stop_releases_the_port_and_revokes_inflight_requests_and_credentials() {
    let server = Server::start(0).unwrap();
    let port = server.port();
    assert!(Server::start(port).is_err());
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

    let restarted = Server::start(port).unwrap();
    assert_ne!(restarted.credential(), credential);
    let stale =
        headers(&restarted, "POST", "/mcp", PING).replace(restarted.credential(), &credential);
    assert_eq!(receive(send(&restarted, &stale, PING)).0, 401);
    assert_eq!(rpc(&restarted, PING).0, 200);
}

#[test]
fn a_partial_body_does_not_keep_the_worker_alive_on_stop() {
    let server = Server::start(0).unwrap();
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
    let server = Server::start(0).unwrap();
    let header = headers(&server, "POST", "/mcp", PING);
    let mut stalled = send(&server, &header, &PING[..1]);

    assert_eq!(parse(rpc(&server, PING))["result"], json!({}));
    stalled.write_all(&PING.as_bytes()[1..]).unwrap();
    assert_eq!(parse(receive(stalled))["result"], json!({}));
}

#[test]
fn a_released_worker_admits_the_next_client_and_stop_cancels_the_rest() {
    let server = Server::start(0).unwrap();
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
        let server = Server::start(0).unwrap();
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
    let server = Server::start(0).unwrap();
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
        assert_eq!(parse(rpc(&server, &call(bad)))["error"]["code"], -32602);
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
