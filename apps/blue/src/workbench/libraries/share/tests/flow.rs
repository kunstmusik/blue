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
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

const FIXTURE_XML: &str = r#"<instrument type="blue.orchestra.GenericInstrument"><name>Local Tone</name><instrumentText>aSig poscil 0.1, 440&#10;outs aSig, aSig</instrumentText></instrument>"#;

#[derive(Default)]
struct Traffic {
    requests: AtomicUsize,
    deletes: AtomicUsize,
    mine: AtomicUsize,
}

struct Server {
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let joined = handle.join();
            if !thread::panicking() {
                joined.unwrap();
            }
        }
    }
}

struct HoldDelete {
    entered: mpsc::Sender<()>,
    release: mpsc::Receiver<()>,
}

fn start_loopback_server(traffic: Arc<Traffic>, mut hold: Option<HoldDelete>) -> (String, Server) {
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
            // Read a complete request, including the small synthetic sign-in body.
            let mut buf = Vec::new();
            let mut block = [0u8; 4096];
            while buf.len() < 16384 {
                let Ok(count) = stream.read(&mut block) else {
                    break;
                };
                if count == 0 {
                    break;
                }
                buf.extend_from_slice(&block[..count]);
                if let Some(end) = buf.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
                    let size = String::from_utf8_lossy(&buf[..end])
                        .lines()
                        .filter_map(|line| line.split_once(':'))
                        .find(|(key, _)| key.eq_ignore_ascii_case("content-length"))
                        .map_or(0, |(_, size)| size.trim().parse::<usize>().unwrap());
                    if buf.len() >= end + 4 + size {
                        break;
                    }
                }
            }
            traffic.requests.fetch_add(1, Ordering::Relaxed);
            let req = String::from_utf8_lossy(&buf);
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
            let mut status = "200 OK";
            let body = match (method, path) {
                ("POST", "/api/blueshare/v1/session") => json!({"user":author}),
                ("GET", "/api/blueshare/v1/instrument/mine") => {
                    traffic.mine.fetch_add(1, Ordering::Relaxed);
                    if traffic.deletes.load(Ordering::Relaxed) > 0 {
                        json!({"items":[],"nextBeforeId":null})
                    } else {
                        json!({"items":[summary],"nextBeforeId":null})
                    }
                }
                ("DELETE", "/api/blueshare/v1/instrument/resources/1") => {
                    traffic.deletes.fetch_add(1, Ordering::Relaxed);
                    if let Some(hold) = hold.take() {
                        hold.entered.send(()).unwrap();
                        hold.release.recv_timeout(Duration::from_secs(10)).unwrap();
                    }
                    status = "504 Gateway Timeout";
                    json!({"error":{"code":"gateway_timeout"}})
                }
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
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{payload}",
                payload.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        }
    });

    (
        origin,
        Server {
            stop,
            handle: Some(handle),
        },
    )
}

#[gpui::test]
fn share_catalog_into_sqlite_leaves_project_untouched(cx: &mut TestAppContext) {
    let (origin, server) = start_loopback_server(Arc::default(), None);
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

    drop(server);
}

#[gpui::test]
fn interrupted_remove_reconciles_on_the_shared_worker_without_retry(cx: &mut TestAppContext) {
    interrupted_remove(cx, false);
}

#[gpui::test]
fn a_blocked_delete_outlives_its_window_and_drains_without_retry(cx: &mut TestAppContext) {
    interrupted_remove(cx, true);
}

fn interrupted_remove(cx: &mut TestAppContext, block_socket: bool) {
    use super::super::{Source, Tab, Uncertain, open};
    use gpui_kit::{AppContext, VisualTestContext, component::Root, px, size};
    test_support::init(cx);
    let frame = |cx: &mut TestAppContext| {
        let window = cx.open_window(size(px(960.), px(640.)), |window, cx| {
            let body = cx.new(|_| super::Empty);
            Root::new(body, window, cx)
        });
        VisualTestContext::from_window(window.into(), cx)
    };
    let mut first = frame(cx);
    let mut second = frame(cx);
    let data = tempfile::tempdir().unwrap();
    let legacy = tempfile::tempdir().unwrap();
    let traffic = Arc::new(Traffic::default());
    let (entered, pending) = mpsc::channel();
    let (release, resume) = mpsc::channel();
    let hold = block_socket.then_some(HoldDelete {
        entered,
        release: resume,
    });
    let (origin, server) = start_loopback_server(traffic.clone(), hold);
    let profile = Profile::at(data.path(), legacy.path()).unwrap();
    let source = Source::Disposable {
        profile: profile.clone(),
        share_origin: Some(origin),
    };
    first.update(|window, cx| open(source.clone(), None, window, cx));
    first.run_until_parked();
    let (old, worker) = cx.read(|cx| {
        let session = cx.global::<Session>();
        (session.dialog.clone(), session.worker.clone())
    });
    first.update(|window, cx| {
        old.update(cx, |d, cx| {
            assert!(d.ready);
            d.select_tab(Tab::Manage, cx);
            d.email.update(cx, |input, cx| {
                input.set_value("fixture@example.test", window, cx)
            });
            d.password
                .update(cx, |input, cx| input.set_value("fixture-only", window, cx));
            d.sign_in(window, cx);
        })
        .unwrap()
    });
    first.run_until_parked();
    let gate = super::super::super::ReplyGate::default();
    let (slot, key) = first.update(|window, cx| {
        let slot = worker.update(cx, |w, _| {
            assert_eq!(w.outstanding(), 0);
            if block_socket {
                w.socket_gate = Some(gate.clone());
            } else {
                w.gate = Some(gate.clone());
            }
            w.lease_slot()
        });
        let key = old
            .update(cx, |d, cx| {
                assert!(d.signed_in() && d.mine_complete);
                let key = d.mine.items[0].key();
                d.owned = Some(key);
                d.review_remove(window, cx);
                d.confirm(window, cx);
                d.dismiss(window, cx);
                assert!(!d.can_dismiss() && d.id.is_some());
                key
            })
            .unwrap();
        (slot, key)
    });
    first.run_until_parked();
    if block_socket {
        pending.recv_timeout(Duration::from_secs(10)).unwrap();
    }
    assert_eq!(traffic.deletes.load(Ordering::Relaxed), 1);
    gate.verify_ui_progress(cx);
    super::super::super::check_recovery_lease(&profile, true);
    if !block_socket {
        assert!(slot.upgrade().unwrap().lock().unwrap().is_some());
    }
    first.update(|window, _| window.remove_window());
    second.run_until_parked();
    assert!(old.upgrade().is_none());
    second.update(|window, cx| open(source, None, window, cx));
    second.run_until_parked();
    let next = cx.read(|cx| {
        let session = cx.global::<Session>();
        assert_eq!(session.worker.entity_id(), worker.entity_id());
        // One in-flight request or held reply, then Close and Open in that order.
        assert_eq!(worker.read(cx).outstanding(), 3);
        let next = session.dialog.clone();
        assert!(!next.upgrade().unwrap().read(cx).ready);
        next
    });
    if block_socket {
        // The request still owns the client, and no reconciliation has
        // overtaken the write while the server holds the response.
        assert!(matches!(
            slot.upgrade().unwrap().try_lock(),
            Err(std::sync::TryLockError::WouldBlock)
        ));
        assert_eq!(traffic.mine.load(Ordering::Relaxed), 1);
        assert_eq!(traffic.deletes.load(Ordering::Relaxed), 1);
        release.send(()).unwrap();
    }
    gate.release();
    second.run_until_parked();
    assert_eq!(std::rc::Rc::strong_count(&gate.0), 1);
    second.update(|window, cx| {
        next.update(cx, |d, cx| {
            assert!(d.ready && !d.mutation_available());
            assert!(matches!(d.uncertain,Some(Uncertain::Remove(k)) if k==key));
            let original = d.account.clone().unwrap();
            d.set_account(super::signed_in_account("other", 99), window, cx);
            assert!(d.uncertain.is_none() && d.mine.items.is_empty());
            d.set_account(original, window, cx);
            assert!(!d.mutation_available());
            d.select_tab(Tab::Manage, cx);
        })
        .unwrap()
    });
    second.run_until_parked();
    second.update(|window, cx| {
        next.update(cx, |d, cx| {
            assert!(d.mine_complete && d.mine.items.is_empty());
            assert!(d.mutation_available() && d.uncertain.is_none());
            d.dismiss(window, cx);
        })
        .unwrap();
        window.remove_window();
    });
    second.run_until_parked();
    assert!(next.upgrade().is_none());
    assert!(slot.upgrade().unwrap().lock().unwrap().is_some());
    assert_eq!(traffic.mine.load(Ordering::Relaxed), 2);
    let retained = worker.downgrade();
    drop(worker);
    cx.update(|cx| {
        let session = cx.remove_global::<Session>();
        let w = session.worker.read(cx);
        assert_eq!(w.outstanding(), 0);
        assert!(w.uncertain.is_empty());
    });
    cx.run_until_parked();
    assert!(retained.upgrade().is_none());
    assert_eq!(slot.strong_count(), 0);
    super::super::super::check_recovery_lease(&profile, false);
    drop(server);
    assert_eq!(traffic.deletes.load(Ordering::Relaxed), 1);
    assert_eq!(traffic.requests.load(Ordering::Relaxed), 8);
}
