//! End-to-end GPUI Blue Share test against an in-process Rust loopback HTTP server.
use super::super::Session;
use crate::{test_support, workbench::Playback};
use blue_host::libraries::{Client, LibraryType, Profile};
use gpui_kit::{self as gpui, TestAppContext};
use serde_json::json;
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

const FIXTURE_XML: &str = r#"<instrument type="blue.orchestra.GenericInstrument"><name>Local Tone</name><instrumentText>aSig poscil 0.1, 440&#10;outs aSig, aSig</instrumentText></instrument>"#;

fn start_loopback_server() -> (String, Arc<AtomicBool>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = Arc::clone(&stop);

    let handle = thread::spawn(move || {
        while !stop_flag.load(Ordering::Acquire) {
            let Ok((mut stream, _)) = listener.accept() else {
                thread::sleep(Duration::from_millis(5));
                continue;
            };
            stream.set_nonblocking(false).unwrap();
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut buf = [0u8; 4096];
            let Ok(read) = stream.read(&mut buf) else {
                continue;
            };
            if read == 0 {
                continue;
            }
            let req = String::from_utf8_lossy(&buf[..read]);
            let first_line = req.lines().next().unwrap_or("");
            let mut parts = first_line.split_whitespace();
            let method = parts.next().unwrap_or("");
            let target = parts.next().unwrap_or("");
            let path = target.split('?').next().unwrap_or(target);

            let category = json!({
                "id": 1,
                "kind": "instrument",
                "parentId": null,
                "name": "Fixtures",
                "description": null,
            });
            let author = json!({
                "id": "17",
                "name": "Fixture Author",
                "username": "fixture-author",
            });
            let summary = json!({
                "kind": "instrument",
                "id": 1,
                "name": "Local Tone",
                "description": "Test instrument",
                "blueType": "blue.orchestra.GenericInstrument",
                "createdAt": "2026-01-01T00:00:00.000Z",
                "category": { "id": 1, "name": "Fixtures" },
                "author": author,
            });
            let body = match (method, path) {
                ("GET", "/api/blueshare/v1/instrument/categories") => {
                    json!({ "items": [category] })
                }
                ("GET", "/api/blueshare/v1/instrument/resources") => {
                    json!({ "items": [summary], "nextBeforeId": null })
                }
                ("GET", "/api/blueshare/v1/instrument/latest") => {
                    json!({ "items": [summary] })
                }
                ("GET", "/api/blueshare/v1/instrument/resources/1") => {
                    let mut detail = summary.clone();
                    detail
                        .as_object_mut()
                        .unwrap()
                        .insert("xml".into(), json!(FIXTURE_XML));
                    detail
                }
                _ => {
                    let resp = "HTTP/1.1 404 Not Found\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: 43\r\n\r\n{\"error\":{\"code\":\"RESOURCE_NOT_FOUND\"}}    ";
                    let _ = stream.write_all(resp.as_bytes());
                    continue;
                }
            };
            let payload = body.to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{payload}",
                payload.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });

    (origin, stop, handle)
}

#[gpui::test]
fn share_catalog_into_sqlite_leaves_project_untouched(cx: &mut TestAppContext) {
    let (origin, stop, server) = start_loopback_server();
    let (dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let project = view.update(|_, cx| {
        let owner = shell.read(cx);
        let Playback::Project(project) = &owner.playback else {
            panic!()
        };
        let project = project.clone();
        let library = owner.library_panels().unwrap().user.clone();
        library.update(cx, |lib, _| {
            lib.use_disposable_with_share_origin(profile.clone(), origin.clone())
        });
        project
    });
    let state = |cx: &gpui::App| {
        let h = project.read(cx).history().unwrap();
        (
            h.document().revision(),
            h.state(),
            h.undo_label(),
            h.redo_label(),
            h.dirty(),
        )
    };
    let before = cx.read(state);
    view.update(|window, _| window.refresh());
    view.run_until_parked();
    view.dispatch_action(crate::OpenBlueShare);
    view.run_until_parked();
    let dialog = cx.read(|cx| cx.global::<Session>().dialog.upgrade().unwrap());
    let key = cx.read(|cx| {
        let d = dialog.read(cx);
        assert_eq!(
            d.public.items.len(),
            1,
            "{:?} {:?}",
            d.open_error,
            d.public.problem
        );
        d.public.items[0].key()
    });
    view.update(|_, cx| dialog.update(cx, |d, cx| d.load_detail(key, cx)));
    view.run_until_parked();
    view.update(|_, cx| {
        dialog.update(cx, |d, cx| {
            assert_eq!(d.detail.as_ref().unwrap().author.name, "Fixture Author");
            d.import(cx);
            d.import(cx);
        })
    });
    view.run_until_parked();
    cx.read(|cx| {
        assert!(
            matches!(dialog.read(cx).import_feedback, Some((true, _))),
            "{:?}",
            dialog.read(cx).import_feedback
        )
    });
    assert_eq!(before, cx.read(state));
    let (mut peer, _) = Client::open(&profile, Arc::default()).unwrap();
    let root = peer.get_root(LibraryType::Instrument).unwrap();
    let folders = peer.list_children(&root.id).unwrap();
    let imported = folders
        .iter()
        .find(|n| n.display_name == "Imported Instruments")
        .unwrap();
    let items = peer.list_children(&imported.id).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].display_name, "Local Tone");
    peer.close().unwrap();

    stop.store(true, Ordering::Release);
    server.join().unwrap();
}
