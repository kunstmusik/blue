use super::{Service, Services, copy_credential, poll, retire, start, status, stop};
use crate::test_support::{SINE, TARGETS, open_score};
use gpui_kit::{self as gpui, TestAppContext};

#[gpui::test]
fn listeners_require_selection_and_never_follow_another_document(cx: &mut TestAppContext) {
    cx.update(|cx| {
        start(Service::Mcp, 0, cx);
        assert!(status(Service::Mcp, cx).error.is_some());
        assert!(!copy_credential(cx));
    });
    let (_dir, first, mut view) = open_score(cx, SINE, true);
    let old = view.update(|window, cx| {
        first.update(cx, |owner, cx| {
            owner.select_for_control(window.window_handle(), cx)
        });
        for service in [Service::Osc, Service::Mcp] {
            start(service, 0, cx);
            assert!(status(service, cx).port.is_some());
        }
        let token = cx.global::<Services>().monitor.clone().unwrap();
        let summary = first.read(cx).control_summary(cx).unwrap();
        assert_eq!(summary["title"], "Blue Projects Skill Example");
        assert_eq!(summary["instruments"][0]["name"], "Sine");
        assert_eq!(summary["instruments"][0]["type"], "GenericInstrument");
        assert_eq!(
            summary["soundLayers"][0]["layerGroupPath"],
            serde_json::json!([0])
        );
        assert_eq!(summary["saveState"], "saved");
        assert!(!summary.to_string().contains("poscil"));
        assert_eq!(summary, first.read(cx).control_summary(cx).unwrap());
        let credential = cx
            .global::<Services>()
            .mcp
            .as_ref()
            .unwrap()
            .credential()
            .to_string();
        stop(Service::Mcp, cx);
        assert!(status(Service::Osc, cx).port.is_some());
        start(Service::Mcp, 0, cx);
        assert!(cx.global::<Services>().mcp.as_ref().unwrap().credential() != credential);
        token
    });
    let (_dir, second, mut other) = open_score(cx, TARGETS, true);
    other.update(|window, cx| {
        second.update(cx, |owner, cx| {
            owner.select_for_control(window.window_handle(), cx)
        });
        assert!(!poll(&old, cx));
        assert!(status(Service::Osc, cx).port.is_none());
        assert!(status(Service::Mcp, cx).port.is_none());
        start(Service::Osc, 0, cx);
        retire(first.entity_id(), cx);
        assert!(status(Service::Osc, cx).port.is_some());
        retire(second.entity_id(), cx);
        assert!(status(Service::Osc, cx).port.is_none());
    });
}
#[gpui::test]
fn queued_local_bundle_preserves_order_and_respects_the_project_modal(cx: &mut TestAppContext) {
    use gpui_kit::component::WindowExt;
    use std::net::{Ipv4Addr, UdpSocket};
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
        owner.read(cx).control_summary(cx).unwrap()["receipt"]["revision"]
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
    use blue_host::mcp::{ScoreLayerLocator, ScoreObjectsQuery};
    use serde_json::json;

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
        let summary = owner.control_summary(cx).unwrap();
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
        let page = owner.control_score_objects(&query, cx).unwrap();
        assert_eq!(page["receipt"], summary["receipt"]);
        assert_eq!(page["nextOffset"], 1);
        assert_eq!(
            page["objects"],
            json!([{
                "locator": { "layerGroupPath": [0, 0, 1], "layerIndex": 0, "objectIndex": 2 },
                "type": "GenericScore", "name": "Point at start", "start": 2.0, "duration": 0.0
            }])
        );
        query.offset = 1;
        let second = owner.control_score_objects(&query, cx).unwrap();
        assert_eq!(second["objects"][0]["name"], "Same start");
        assert_eq!(second["objects"][0]["locator"]["objectIndex"], 3);
        assert!(second["nextOffset"].is_null());
        query.offset = 100;
        let empty = owner.control_score_objects(&query, cx).unwrap();
        assert_eq!(empty["objects"], json!([]));
        assert!(empty["nextOffset"].is_null());
        query.layer.layer_index = 99;
        assert!(owner.control_score_objects(&query, cx).is_err());
        assert_eq!(owner.control_summary(cx).unwrap(), summary);
    });
}

#[gpui::test]
fn osc_restart_preserves_the_listener_on_bind_failure_and_drops_old_input(cx: &mut TestAppContext) {
    use super::{restart_osc, restart_osc_with};
    use std::net::{Ipv4Addr, UdpSocket};

    let (_dir, owner, mut view) = open_score(cx, TARGETS, true);
    view.update(|window, cx| {
        owner.update(cx, |wb, cx| {
            wb.select_for_control(window.window_handle(), cx)
        });
        start(Service::Osc, 0, cx);
        let port = status(Service::Osc, cx).port.unwrap();
        let token = cx.global::<Services>().monitor.clone().unwrap();
        assert!(!restart_osc_with(1, cx, |_| Err(
            "Could not bind OSC".into()
        )));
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
        assert!(restart_osc(port, cx));
        assert!(status(Service::Osc, cx).error.is_none());
        assert!(poll(&token, cx));
        assert_eq!(cx.global::<Services>().osc_received, 0);

        assert!(restart_osc(0, cx));
        assert_ne!(status(Service::Osc, cx).port, Some(port));
        assert!(UdpSocket::bind((Ipv4Addr::LOCALHOST, port)).is_ok());
        assert!(poll(&token, cx));
        assert_eq!(cx.global::<Services>().osc_received, 0);
        stop(Service::Osc, cx);
        assert!(!poll(&token, cx));
    });
}
