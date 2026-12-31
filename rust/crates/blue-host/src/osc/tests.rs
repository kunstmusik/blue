use super::{Command::*, *};
use std::time::{Duration, Instant};

fn osc_string(bytes: &mut Vec<u8>, text: &str) {
    bytes.extend_from_slice(text.as_bytes());
    bytes.resize((bytes.len() + 1).next_multiple_of(4), 0);
}

fn message(address: &str, tags: &str, args: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    osc_string(&mut bytes, address);
    osc_string(&mut bytes, tags);
    bytes.extend_from_slice(args);
    bytes
}

fn bundle(elements: &[&[u8]]) -> Vec<u8> {
    let mut bytes = b"#bundle\0".to_vec();
    // A future timetag is handled in packet order.
    bytes.extend_from_slice(&u64::MAX.to_be_bytes());
    for element in elements {
        bytes.extend_from_slice(&u32::try_from(element.len()).unwrap().to_be_bytes());
        bytes.extend_from_slice(element);
    }
    bytes
}

fn play_with_blob(packet_size: usize) -> Vec<u8> {
    let mut bytes = message("/score/play", ",b", &[]);
    let blob_length = u32::try_from(packet_size - bytes.len() - 4).unwrap();
    bytes.extend_from_slice(&blob_length.to_be_bytes());
    bytes.resize(packet_size, 0xa5);
    bytes
}

#[test]
fn registry_uses_case_sensitive_prefixes_and_ignores_valid_arguments() {
    for (address, command) in [
        ("/score/play", ScorePlay),
        ("/score/stop/extra", ScoreStop),
        ("/score/rewindMore", ScoreRewind),
        ("/score/markerNext", ScoreMarkerNext),
        ("/score/markerPrevious", ScoreMarkerPrevious),
        ("/blueLive/onOff", BlueLiveOnOff),
        ("/blueLive/allNotesOff", BlueLiveAllNotesOff),
    ] {
        let mut args = vec![0; 12]; // int32, float32, MIDI
        osc_string(&mut args, "ignored");
        args.extend_from_slice(&[0, 0, 0, 3, 7, 8, 9, 0]);
        assert_eq!(
            packet::decode(&message(address, ",ifmsbTFN", &args)).unwrap(),
            [command]
        );
    }
    for address in ["/score/Play", "/blueLive/midi", "/unknown"] {
        assert!(
            packet::decode(&message(address, ",", &[]))
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn validates_whole_datagram_and_bounds_recursive_work() {
    let first = message("/score/rewind", ",", &[]);
    let second = message("/score/play", ",", &[]);
    let good = bundle(&[&first, &bundle(&[&second])]);
    assert_eq!(packet::decode(&good).unwrap(), [ScoreRewind, ScorePlay]);
    assert_eq!(
        packet::decode(&play_with_blob(packet::MAX_PACKET_SIZE)).unwrap(),
        [ScorePlay]
    );

    let mut invalid_string = message("/score/play", ",", &[]);
    invalid_string[12] = 1;
    for bad in [
        invalid_string,
        message("/score/play", ",x", &[]),
        message("/score/play", ",i", &[]),
        message("/score/play", ",", &[0; 4]),
        message("/score/play", ",b", &[255; 4]),
        message("/score/play", ",b", &[0, 0, 0, 1, 1, 1, 0, 0]),
        good[..good.len() - 4].to_vec(),
        bundle(&[&first, &[]]),
        vec![0; packet::MAX_PACKET_SIZE + 1],
    ] {
        assert!(packet::decode(&bad).is_err());
        assert!(packet::decode(&bundle(&[&first, &bad])).is_err());
    }

    let mut nested = first.clone();
    for _ in 0..packet::MAX_BUNDLE_DEPTH {
        nested = bundle(&[&nested]);
    }
    assert_eq!(packet::decode(&nested).unwrap(), [ScoreRewind]);
    assert!(packet::decode(&bundle(&[&nested])).is_err());
    let mut items = vec![first.as_slice(); packet::PACKET_BUDGET - 1];
    assert_eq!(packet::decode(&bundle(&items)).unwrap().len(), items.len());
    items.push(&second);
    assert!(packet::decode(&bundle(&items)).is_err());
}

fn wait_for(server: &Server, expected: Command) {
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        if let Some(command) = server.next_command() {
            assert_eq!(command, expected);
            return;
        }
        assert!(Instant::now() < deadline, "OSC command was not received");
        std::thread::yield_now();
    }
}

#[test]
fn successive_datagrams_only_use_bytes_from_the_current_receive() {
    let client = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let server = Server::start(0).unwrap();
    let address = (Ipv4Addr::LOCALHOST, server.port());
    // Stay within the default macOS UDP send limit. The decoder test covers
    // a full-size valid OSC packet independently of that kernel setting.
    let large = play_with_blob(8 * 1024);
    assert_eq!(client.send_to(&large, address).unwrap(), large.len());
    wait_for(&server, ScorePlay);

    assert_eq!(client.send_to(&large[..4], address).unwrap(), 4);
    let stop = message("/score/stop", ",", &[]);
    assert_eq!(client.send_to(&stop, address).unwrap(), stop.len());
    wait_for(&server, ScoreStop);
    assert_eq!(
        server.take_diagnostic().as_deref(),
        Some("Invalid OSC message or bundle.")
    );
    assert_eq!(server.next_command(), None);
}

#[test]
fn listener_skips_a_busy_port_rebinds_and_discards_old_commands() {
    let client = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let preferred = client.local_addr().unwrap().port();
    let server = Server::start(preferred).unwrap();
    assert_eq!(
        server.socket.local_addr().unwrap().ip(),
        Ipv4Addr::UNSPECIFIED
    );
    assert_ne!(server.port(), preferred);
    let address = (Ipv4Addr::LOCALHOST, server.port());
    let play = message("/score/play", ",", &[]);
    let stop = message("/score/stop", ",", &[]);
    let bad = bundle(&[&play, &[0, 0, 0, 0]]);

    client.send_to(&bad, address).unwrap();
    client.send_to(&bundle(&[&play, &stop]), address).unwrap();
    wait_for(&server, ScorePlay);
    assert_eq!(
        server.take_diagnostic().as_deref(),
        Some("Invalid OSC message or bundle.")
    );
    assert_eq!(server.take_diagnostic(), None);
    client.send_to(&play, address).unwrap();
    // Wait for the kernel to deliver the datagram without removing it.
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut buffer = [0; 32];
    loop {
        match server.socket.peek_from(&mut buffer) {
            Ok((size, _)) => {
                assert_eq!(&buffer[..size], &play);
                break;
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline, "OSC datagram was not queued");
                std::thread::yield_now();
            }
            Err(error) => panic!("Could not inspect OSC queue: {error}"),
        }
    }
    server.discard_pending();
    assert_eq!(server.next_command(), None);

    client.send_to(&stop, address).unwrap();
    wait_for(&server, ScoreStop);
    let port = server.port();
    drop(server);
    let replacement = Server::start(port).unwrap();
    assert_eq!(replacement.port(), port);
    assert_eq!(replacement.next_command(), None);
}

#[test]
fn accepts_a_sender_on_another_interface() {
    // Choosing a route sends nothing. A computer without a network has none.
    let route = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
    let Ok(local) = route
        .connect((Ipv4Addr::new(192, 0, 2, 1), 9))
        .and_then(|()| route.local_addr())
    else {
        eprintln!("skipped: no network interface");
        return;
    };
    if local.ip().is_loopback() || local.ip().is_unspecified() {
        eprintln!("skipped: no network interface");
        return;
    }
    let server = Server::start(0).unwrap();
    let client = UdpSocket::bind((local.ip(), 0)).unwrap();
    client
        .send_to(
            &message("/score/play", ",", &[]),
            (local.ip(), server.port()),
        )
        .unwrap();
    wait_for(&server, ScorePlay);
}

/// Wait for a datagram to reach the socket, without reading it.
fn arrive(server: &Server) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while server.socket.peek_from(&mut [0; 16 * 1024]).is_err() {
        assert!(Instant::now() < deadline, "OSC datagram was not received");
        std::thread::yield_now();
    }
}

// Both floods fit a default receive buffer, which is 212,992 bytes on Linux.
#[test]
fn a_flood_stays_within_the_read_budget() {
    let client = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let server = Server::start(0).unwrap();
    let address = (Ipv4Addr::LOCALHOST, server.port());
    for _ in 0..4 * READ_BUDGET {
        client.send_to(b"not OSC", address).unwrap();
    }
    client
        .send_to(&message("/score/stop", ",", &[]), address)
        .unwrap();
    arrive(&server);
    // One poll reads at most its budget, so it cannot reach the command.
    assert_eq!(server.next_command(), None);
    assert!(server.take_diagnostic().is_some());
    wait_for(&server, ScoreStop);
    // Large datagrams, but few of them.
    for _ in 0..4 {
        client.send_to(&[0; 9000], address).unwrap();
    }
    client
        .send_to(&message("/score/play", ",", &[]), address)
        .unwrap();
    wait_for(&server, ScorePlay);
}

#[test]
fn input_queued_at_a_switch_does_not_swallow_the_next_command() {
    let client = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let server = Server::start(0).unwrap();
    let address = (Ipv4Addr::LOCALHOST, server.port());
    // Decoded commands of one datagram, then an unread datagram.
    let stop = message("/score/stop", ",", &[]);
    client
        .send_to(&bundle(&[&stop, &stop, &stop]), address)
        .unwrap();
    wait_for(&server, ScoreStop);
    client.send_to(&stop, address).unwrap();
    arrive(&server);
    server.discard_pending();
    client
        .send_to(&message("/score/play", ",", &[]), address)
        .unwrap();
    wait_for(&server, ScorePlay);
}

#[test]
fn repeated_bad_input_is_reported_at_most_once_a_second() {
    let client = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let server = Server::start(0).unwrap();
    let address = (Ipv4Addr::LOCALHOST, server.port());
    for expected in [true, false] {
        client.send_to(b"not OSC", address).unwrap();
        arrive(&server);
        assert_eq!(server.next_command(), None);
        assert_eq!(server.take_diagnostic().is_some(), expected);
    }
}
