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
fn queued_local_rewind_respects_the_project_modal(cx: &mut TestAppContext) {
    use gpui_kit::component::WindowExt;
    use std::net::{Ipv4Addr, UdpSocket};
    let xml = TARGETS.replace(
        "</blueData>",
        "<renderStartTime>1</renderStartTime></blueData>",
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
    for (index, expected) in [initial, initial + 1].into_iter().enumerate() {
        sender
            .send_to(b"/score/rewind\0\0\0,\0\0\0", (Ipv4Addr::LOCALHOST, port))
            .unwrap();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            cx.update(|cx| assert!(poll(&token, cx)));
            if cx.read(|cx| cx.global::<Services>().osc_received) > index {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "No local packet received: {:?}",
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
