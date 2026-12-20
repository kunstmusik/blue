use blue_host::libraries::{
    Client, Error, ExportScope, ImportStatus, LibraryType, NodeKind, Profile, RecoveryAction,
    Runtime, SupportStatus,
};
use std::{
    env, fs,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const INSTRUMENT: &str = r#"<instrument type="blue.orchestra.GenericInstrument"><name>Pad 𝄞</name><instrumentText>out 0</instrumentText></instrument>"#;

static NEXT_PROFILE: AtomicUsize = AtomicUsize::new(0);

struct TempProfile(PathBuf);

impl TempProfile {
    fn new() -> Self {
        let created = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = env::temp_dir().join(format!(
            "blue library test {} {created} {}",
            std::process::id(),
            NEXT_PROFILE.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&directory).unwrap();
        Self(directory)
    }

    fn paths(&self) -> Profile {
        Profile {
            database: self.0.join("blue_libraries.sqlite"),
            legacy: self.0.join(".blue"),
            state: self.0.join("blue-libraries-state.json"),
        }
    }
}

impl Drop for TempProfile {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn invalid_profile_path_is_rejected_before_launch() {
    let temp = TempProfile::new();
    let runtime = Runtime {
        node: temp.0.join("missing-node"),
        helper: temp.0.join("missing.cjs"),
    };
    let mut profile = temp.paths();
    profile.database = PathBuf::from("relative.sqlite");
    let error = Client::open(&runtime, &profile, Duration::from_secs(1), Arc::default())
        .err()
        .unwrap();
    assert!(matches!(error, Error::Configuration(_)));
    assert!(!profile.state.exists());
}

#[test]
#[ignore = "requires explicit BLUE_LIBRARY_NODE and BLUE_LIBRARY_HELPER paths"]
fn real_helper_round_trips_disposable_sqlite_profile() {
    let temp = TempProfile::new();
    let profile = temp.paths();
    fs::create_dir(&profile.legacy).unwrap();
    let runtime = Runtime {
        node: env::var_os("BLUE_LIBRARY_NODE")
            .expect("Set BLUE_LIBRARY_NODE to the Node executable")
            .into(),
        helper: env::var_os("BLUE_LIBRARY_HELPER")
            .expect("Set BLUE_LIBRARY_HELPER to the standalone helper")
            .into(),
    };
    let open =
        || Client::open(&runtime, &profile, Duration::from_secs(30), Arc::default()).unwrap();
    let (mut client, initial) = open();
    assert_eq!(client.get_snapshot().unwrap(), initial);
    assert!(initial.migration_warning.is_none());
    let root = client.get_root(LibraryType::Instrument).unwrap();
    assert_eq!(root.node_kind, NodeKind::Root);
    assert!(client.list_children(&root.id).unwrap().is_empty());
    let folder = client
        .create_folder(LibraryType::Instrument, &root.id, "Pads")
        .unwrap();
    let item = client
        .create_item(LibraryType::Instrument, &folder.id, "Báss 𝄞", INSTRUMENT)
        .unwrap();
    let renamed = client
        .rename_node(&item.id, item.revision, "Báss 𝄞 revised")
        .unwrap();
    assert_eq!(item.id, renamed.id);
    assert!(renamed.revision > item.revision);
    let stale = client.rename_node(&item.id, item.revision, "Stale");
    assert!(matches!(stale, Err(Error::Rejected(_))));
    let committed = client.get_snapshot().unwrap();
    assert!(committed.content_revision > initial.content_revision);
    assert_eq!(committed.item_counts.instrument, 1);
    assert_eq!(
        client.list_children(&folder.id).unwrap(),
        std::slice::from_ref(&renamed)
    );
    assert_eq!(client.get_node(&item.id).unwrap(), renamed);
    let page = client.list_children_page(&folder.id, 0, 1).unwrap();
    assert_eq!(page.nodes, std::slice::from_ref(&renamed));
    assert!(!page.has_more);
    let payload = client.get_item_payload(&item.id).unwrap();
    assert_eq!(payload.node_id, item.id);
    assert_eq!(payload.payload_xml, INSTRUMENT);
    assert_eq!(payload.support_status, SupportStatus::Supported);
    assert!(!payload.raw_hash.is_empty());
    let found = client.search_items("revised", None, 0, 10).unwrap();
    assert_eq!(found.total, 1);
    assert_eq!(found.items[0].node, renamed);
    assert!(
        client
            .search_items("revised", Some(LibraryType::Udo), 0, 10)
            .unwrap()
            .items
            .is_empty()
    );
    client.close().unwrap();

    let (mut reopened, snapshot) = open();
    assert_eq!(snapshot, committed);
    assert_eq!(reopened.get_root(LibraryType::Instrument).unwrap(), root);
    assert_eq!(
        reopened.list_children(&root.id).unwrap(),
        std::slice::from_ref(&folder)
    );
    assert_eq!(reopened.list_children(&folder.id).unwrap(), [renamed]);
    assert_eq!(reopened.get_item_payload(&item.id).unwrap(), payload);
    reopened.close().unwrap();
}

#[test]
#[ignore = "requires explicit BLUE_LIBRARY_NODE and BLUE_LIBRARY_HELPER paths"]
fn real_helper_guards_library_edits_and_subtrees() {
    let temp = TempProfile::new();
    let profile = temp.paths();
    fs::create_dir(&profile.legacy).unwrap();
    let runtime = Runtime {
        node: env::var_os("BLUE_LIBRARY_NODE").unwrap().into(),
        helper: env::var_os("BLUE_LIBRARY_HELPER").unwrap().into(),
    };
    let open =
        || Client::open(&runtime, &profile, Duration::from_secs(30), Arc::default()).unwrap();
    let (mut client, initial) = open();
    let root = client.get_root(LibraryType::Instrument).unwrap();
    let source = client
        .create_folder_at_revision(
            LibraryType::Instrument,
            &root.id,
            "Source",
            initial.content_revision,
        )
        .unwrap();
    let (mut other, content) = open();
    let item = client
        .create_item_at_revision(
            LibraryType::Instrument,
            &source.id,
            "Source Name",
            INSTRUMENT,
            content.content_revision,
        )
        .unwrap();

    let draft = INSTRUMENT.replace("Pad 𝄞", "Embedded 𝄞");
    let saved = client
        .update_item(&item.id, item.revision, "Tree Name", &draft)
        .unwrap();
    assert_eq!(saved.display_name, "Tree Name");
    assert_eq!(other.get_item_payload(&item.id).unwrap().payload_xml, draft);
    assert!(matches!(
        other.update_item(&item.id, item.revision, "Stale", INSTRUMENT),
        Err(Error::Rejected(ref message)) if message.contains("Stale revision")
    ));
    assert!(matches!(
        client.duplicate_node(&item.id, saved.revision, None, None, None, Some(content.content_revision)),
        Err(Error::Rejected(ref message)) if message.contains("Stale library content revision")
    ));
    let revision = client.get_snapshot().unwrap().content_revision;
    let copy = client
        .duplicate_node(
            &item.id,
            saved.revision,
            None,
            Some(0),
            None,
            Some(revision),
        )
        .unwrap();
    assert_ne!(copy.id, item.id);
    assert_eq!(copy.sort_index, 0);
    assert_eq!(other.get_item_payload(&copy.id).unwrap().payload_xml, draft);
    let revision = client.get_snapshot().unwrap().content_revision;
    let moved = client
        .move_node(
            &copy.id,
            copy.revision,
            &root.id,
            u32::MAX,
            Some(root.revision),
            Some(revision),
        )
        .unwrap();
    let revision = client.get_snapshot().unwrap().content_revision;
    client
        .reorder_node(&moved.id, moved.revision, 0, Some(revision))
        .unwrap();
    let confirmed_ids = client.list_descendant_node_ids(&source.id).unwrap();
    let revision = client.get_snapshot().unwrap().content_revision;
    assert!(matches!(
        client.delete_node(&source.id, source.revision, std::slice::from_ref(&source.id), revision),
        Err(Error::Rejected(ref message)) if message.contains("Stale folder contents")
    ));
    assert_eq!(
        client
            .delete_node(&source.id, source.revision, &confirmed_ids, revision)
            .unwrap(),
        confirmed_ids
    );
    assert!(matches!(other.get_node(&item.id), Err(Error::Rejected(_))));
    assert_eq!(other.get_item_payload(&copy.id).unwrap().payload_xml, draft);
    client.close().unwrap();
    other.close().unwrap();
}

#[test]
#[ignore = "requires explicit BLUE_LIBRARY_NODE and BLUE_LIBRARY_HELPER paths"]
fn real_helper_exchanges_and_recovers_disposable_profiles() {
    let temp = TempProfile::new();
    let profile = temp.paths();
    fs::create_dir(&profile.legacy).unwrap();
    let runtime = Runtime {
        node: env::var_os("BLUE_LIBRARY_NODE").unwrap().into(),
        helper: env::var_os("BLUE_LIBRARY_HELPER").unwrap().into(),
    };
    let timeout = Duration::from_secs(30);
    let (mut client, initial) = Client::open(&runtime, &profile, timeout, Arc::default()).unwrap();
    let source = temp.0.join("original instruments.xml");
    fs::write(
        &source,
        format!(r#"<instrumentLibrary><instrumentCategory categoryName="Instruments" isRoot="true">{INSTRUMENT}</instrumentCategory></instrumentLibrary>"#),
    ).unwrap();
    let preview = client.preview_import(&[source]).unwrap();
    assert_eq!(preview.content_revision, initial.content_revision);
    assert_eq!(preview.sources[0].item_count, 1);
    assert_eq!(
        preview.sources[0].library_type,
        Some(LibraryType::Instrument)
    );
    assert_eq!(client.get_snapshot().unwrap(), initial);
    let result = client
        .apply_import(&preview.preview_token, &Default::default())
        .unwrap();
    assert_eq!(result.status, ImportStatus::Completed);
    assert_eq!(result.created_node_count, 1);
    let destination = temp.0.join("exported instruments.xml");
    let export = client
        .preview_export(ExportScope::Current(LibraryType::Instrument), &destination)
        .unwrap();
    assert_eq!(export.outputs[0].target_path, destination);
    assert!(!export.outputs[0].overwrites_existing);
    assert!(!destination.exists());
    client.apply_export(&export.preview_token).unwrap();
    assert!(
        fs::read_to_string(destination)
            .unwrap()
            .contains(INSTRUMENT)
    );

    let failed = TempProfile::new();
    let failed_profile = failed.paths();
    fs::create_dir(&failed_profile.legacy).unwrap();
    let bad = b"Damaged SQLite library";
    fs::write(&failed_profile.database, bad).unwrap();
    assert!(matches!(
        Client::recover(
            &runtime,
            &failed_profile,
            timeout,
            Arc::default(),
            RecoveryAction::Retry
        ),
        Err(Error::Rejected(_))
    ));
    let (restored, snapshot) = Client::recover(
        &runtime,
        &failed_profile,
        timeout,
        Arc::default(),
        RecoveryAction::Restore(&profile.database),
    )
    .unwrap();
    assert_eq!(snapshot.item_counts.instrument, 1);
    assert!(fs::read_dir(&failed.0).unwrap().flatten().any(|entry| {
        entry.file_name().to_string_lossy().contains(".failed-")
            && fs::read(entry.path()).is_ok_and(|bytes| bytes == bad)
    }));
    restored.close().unwrap();
    client.close().unwrap();
}

#[cfg(unix)]
mod process {
    use super::*;
    use blue_host::libraries::{ShareKey, ShareKind, ShareRequest};
    use std::{
        process::{Command, Stdio},
        thread,
        time::Instant,
    };

    const SNAPSHOT: &str = r#"{"version":1,"id":1,"ok":true,"value":{"contentRevision":0,"itemCounts":{"instrument":0,"udo":0,"soundObject":0,"effect":0}}}"#;

    fn fake(temp: &TempProfile, script: &str) -> Runtime {
        let path = temp.0.join("mock helper.sh");
        fs::write(&path, script).unwrap();
        Runtime {
            node: PathBuf::from("/bin/sh"),
            helper: path,
        }
    }

    fn start(temp: &TempProfile, after_snapshot: &str) -> Runtime {
        fake(
            temp,
            &format!(
                "printf '%s\\n' \"$$\" > \"$6\"\nIFS= read -r request\nprintf '%s\\n' '{SNAPSHOT}'\n{after_snapshot}\n"
            ),
        )
    }

    fn assert_reaped(profile: &Profile) {
        let pid = fs::read_to_string(&profile.state).unwrap();
        let status = Command::new("/bin/kill")
            .args(["-0", pid.trim()])
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(!status.success(), "helper PID {pid} is still live");
    }

    #[test]
    fn cancelled_open_does_not_start_a_process() {
        let temp = TempProfile::new();
        let runtime = start(&temp, "exec /bin/sleep 30");
        let profile = temp.paths();
        let error = Client::open(
            &runtime,
            &profile,
            Duration::from_secs(5),
            Arc::new(AtomicBool::new(true)),
        )
        .err()
        .unwrap();
        assert!(matches!(error, Error::Cancelled));
        assert!(!profile.state.exists());
    }

    #[test]
    fn wrong_reply_sequence_invalidates_the_connection() {
        let temp = TempProfile::new();
        let runtime = start(
            &temp,
            &format!("IFS= read -r request\nprintf '%s\\n' '{SNAPSHOT}'\nexec /bin/sleep 30"),
        );
        let profile = temp.paths();
        let (mut client, _) =
            Client::open(&runtime, &profile, Duration::from_secs(5), Arc::default()).unwrap();
        assert!(matches!(client.get_snapshot(), Err(Error::Protocol(_))));
        assert!(matches!(client.get_snapshot(), Err(Error::Closed)));
        assert_reaped(&profile);
    }

    #[test]
    fn blocked_pipe_write_times_out_and_marks_mutation_unconfirmed() {
        let temp = TempProfile::new();
        let runtime = start(&temp, "exec /bin/sleep 30");
        let profile = temp.paths();
        let (mut client, _) =
            Client::open(&runtime, &profile, Duration::from_secs(2), Arc::default()).unwrap();
        // Larger than an ordinary pipe but within the protocol frame limit.
        let xml = "x".repeat(2 * 1024 * 1024);
        let error = client
            .create_item(LibraryType::Instrument, "root", "item", &xml)
            .unwrap_err();
        assert!(
            matches!(error, Error::UnconfirmedMutation { operation: "createItem", source } if matches!(*source, Error::Timeout))
        );
        assert!(matches!(client.get_snapshot(), Err(Error::Closed)));
        assert_reaped(&profile);
    }

    #[test]
    fn malformed_item_save_reply_retires_the_client_with_an_unconfirmed_outcome() {
        let temp = TempProfile::new();
        let runtime = start(
            &temp,
            r#"IFS= read -r request
printf '%s\n' '{"version":1,"id":2,"ok":true,"value":null}'"#,
        );
        let profile = temp.paths();
        let (mut client, _) =
            Client::open(&runtime, &profile, Duration::from_secs(5), Arc::default()).unwrap();
        assert!(matches!(
            client.update_item("id", 1, "Item", INSTRUMENT),
            Err(Error::UnconfirmedMutation { operation: "updateItem", source })
                if matches!(*source, Error::Protocol(_))
        ));
        assert!(matches!(client.get_snapshot(), Err(Error::Closed)));
        assert_reaped(&profile);
    }

    #[test]
    fn item_save_receipt_must_match_node_and_next_revision() {
        for (node_id, revision) in [("other", 2), ("id", 1), ("id", 3)] {
            let temp = TempProfile::new();
            let reply = serde_json::json!({
                "version": 1,
                "id": 2,
                "ok": true,
                "value": {
                    "id": node_id,
                    "libraryType": "instrument",
                    "nodeKind": "item",
                    "parentId": "root",
                    "displayName": "Item",
                    "searchName": "item",
                    "sortIndex": 0,
                    "revision": revision,
                    "createdAt": "",
                    "updatedAt": "",
                    "createdByImportBatchId": null,
                }
            });
            let runtime = start(
                &temp,
                &format!("IFS= read -r request\nprintf '%s\\n' '{reply}'"),
            );
            let profile = temp.paths();
            let (mut client, _) =
                Client::open(&runtime, &profile, Duration::from_secs(5), Arc::default()).unwrap();
            assert!(matches!(
                client.update_item("id", 1, "Item", INSTRUMENT),
                Err(Error::UnconfirmedMutation { operation: "updateItem", source })
                    if matches!(*source, Error::Protocol(_))
            ));
            assert!(matches!(client.get_snapshot(), Err(Error::Closed)));
            assert_reaped(&profile);
        }
    }

    #[test]
    fn deletion_receipt_must_match_the_confirmed_ids() {
        let expected = ["child".into(), "id".into()];
        for removed in [vec!["different", "id"], vec!["id", "id"], vec!["id"]] {
            let temp = TempProfile::new();
            let reply = serde_json::json!({ "version": 1, "id": 2, "ok": true, "value": removed });
            let runtime = start(
                &temp,
                &format!("IFS= read -r request\nprintf '%s\\n' '{reply}'"),
            );
            let profile = temp.paths();
            let (mut client, _) =
                Client::open(&runtime, &profile, Duration::from_secs(5), Arc::default()).unwrap();
            assert!(matches!(
                client.delete_node("id", 1, &expected, 4),
                Err(Error::UnconfirmedMutation { operation: "deleteNode", source })
                    if matches!(*source, Error::Protocol(_))
            ));
            assert!(matches!(client.get_snapshot(), Err(Error::Closed)));
            assert_reaped(&profile);
        }
    }

    #[test]
    fn in_flight_cancellation_retires_the_child() {
        let temp = TempProfile::new();
        let runtime = start(
            &temp,
            "IFS= read -r request\nprintf 'started' > \"$6.started\"\nexec /bin/sleep 30",
        );
        let profile = temp.paths();
        let marker = profile.state.with_extension("json.started");
        let cancelled = Arc::new(AtomicBool::new(false));
        let (mut client, _) = Client::open(
            &runtime,
            &profile,
            Duration::from_secs(5),
            cancelled.clone(),
        )
        .unwrap();
        thread::scope(|scope| {
            let cancellation = scope.spawn(|| {
                let start = Instant::now();
                while !marker.exists() && start.elapsed() < Duration::from_secs(3) {
                    thread::sleep(Duration::from_millis(5));
                }
                assert!(marker.exists());
                cancelled.store(true, Ordering::Release);
            });
            let error = client.get_snapshot().unwrap_err();
            cancellation.join().unwrap();
            assert!(matches!(error, Error::Cancelled));
        });
        assert!(matches!(client.get_snapshot(), Err(Error::Closed)));
        assert_reaped(&profile);
    }

    #[test]
    fn migration_warning_keeps_readable_snapshot() {
        let temp = TempProfile::new();
        let warning = SNAPSHOT.replace(
            "contentRevision",
            r#"migrationWarning":"Legacy source is unreadable","contentRevision"#,
        );
        let runtime = fake(
            &temp,
            &format!("IFS= read -r request\nprintf '%s\\n' '{warning}'\nexec /bin/sleep 30"),
        );
        let (client, snapshot) = Client::open(
            &runtime,
            &temp.paths(),
            Duration::from_secs(5),
            Arc::default(),
        )
        .unwrap();
        assert_eq!(
            snapshot.migration_warning.as_deref(),
            Some("Legacy source is unreadable")
        );
        assert_eq!(snapshot.item_counts.instrument, 0);
        drop(client);
    }

    #[test]
    fn startup_crash_reports_a_known_reason_and_withholds_other_stderr() {
        let temp = TempProfile::new();
        let runtime = fake(
            &temp,
            r#"
            printf '%s\n' "$$" > "$6"
            printf '%s\n' 'Library profile paths must not overlap their companion files.' >&2
            printf '\033[31magent-private@example.invalid <privateXml/>\n' >&2
            exit 23
        "#,
        );
        let profile = temp.paths();
        let error = Client::open(&runtime, &profile, Duration::from_secs(5), Arc::default())
            .err()
            .unwrap();
        assert!(matches!(error, Error::Protocol(_)));
        let message = error.to_string();
        assert!(message.contains("exit status: 23"), "{message}");
        assert!(
            message.contains("Library profile paths overlap"),
            "{message}"
        );
        assert!(
            message.contains("Other stderr output withheld"),
            "{message}"
        );
        assert!(!message.contains("agent-private") && !message.contains("privateXml"));
        assert!(!message.contains('\u{1b}'));
        assert_reaped(&profile);
    }

    #[test]
    fn stderr_flood_is_drained_before_a_reply_and_failed_share_write_is_unconfirmed() {
        let temp = TempProfile::new();
        let next = SNAPSHOT.replace(r#""id":1"#, r#""id":2"#);
        let runtime = start(
            &temp,
            &format!(
                r#"
                IFS= read -r request
                /bin/dd if=/dev/zero bs=65536 count=32 3>&2 2>/dev/null >&3 3>&-
                printf '%s\n' '{next}'
                IFS= read -r request
                printf 'attempt\n' >> "$6.attempts"
                printf '\n%s\n' "$request" >&2
                printf '%s\n' 'A library write completed but its reply exceeds the 16 MiB limit.' >&2
                exit 27
            "#,
            ),
        );
        let profile = temp.paths();
        let (mut client, _) =
            Client::open(&runtime, &profile, Duration::from_secs(5), Arc::default()).unwrap();
        client.get_snapshot().unwrap();
        let remove = || ShareRequest::Remove {
            key: ShareKey {
                kind: ShareKind::Effect,
                id: 9677,
            },
        };
        let error = client.share(remove()).unwrap_err();
        assert!(matches!(
            &error,
            Error::UnconfirmedMutation { operation: "share", source }
                if matches!(**source, Error::Protocol(_))
        ));
        let message = error.to_string();
        assert!(message.contains("exit status: 27"), "{message}");
        assert!(message.contains("oversized reply"), "{message}");
        assert!(
            message.contains("Other stderr output withheld"),
            "{message}"
        );
        assert!(!message.contains("9677") && !message.contains(r#""args""#));
        assert!(message.len() < 256);
        assert!(matches!(client.share(remove()), Err(Error::Closed)));
        assert_eq!(
            fs::read_to_string(profile.state.with_extension("json.attempts")).unwrap(),
            "attempt\n"
        );
        assert_reaped(&profile);
    }

    #[test]
    fn a_hung_share_sign_in_does_not_prevent_peer_work_and_reopens_explicitly() {
        let temp = TempProfile::new();
        let profile = temp.paths();
        let marker = profile.state.with_extension("json.started");
        let runtime = start(
            &temp,
            r#"
            IFS= read -r request
            printf '%s\n' "$request" >&2
            printf 'started' > "$6.started"
            exec /bin/sleep 30
        "#,
        );
        let cancelled = Arc::default();
        let mut client = Client::open(
            &runtime,
            &profile,
            Duration::from_secs(8),
            Arc::clone(&cancelled),
        )
        .unwrap()
        .0;
        thread::scope(|scope| {
            let held = scope.spawn(move || {
                let result = client.share(ShareRequest::SignIn {
                    email: "agent-private@example.invalid".into(),
                    password: "secret-credential".into(),
                });
                assert!(matches!(client.get_snapshot(), Err(Error::Closed)));
                result
            });
            let waiting_since = Instant::now();
            while !marker.exists() && waiting_since.elapsed() < Duration::from_secs(5) {
                thread::sleep(Duration::from_millis(5));
            }
            assert!(marker.exists());
            assert!(!held.is_finished());
            let peer = TempProfile::new();
            let healthy = start(
                &peer,
                &format!(
                    "IFS= read -r request\nprintf '%s\\n' '{}'",
                    SNAPSHOT.replace(r#""id":1"#, r#""id":2"#)
                ),
            );
            let (mut second, expected) = Client::open(
                &healthy,
                &peer.paths(),
                Duration::from_secs(5),
                Arc::default(),
            )
            .unwrap();
            assert_eq!(second.get_snapshot().unwrap(), expected);
            assert!(!held.is_finished());
            cancelled.store(true, Ordering::Release);
            assert!(matches!(held.join().unwrap(), Err(Error::Cancelled)));
            assert_reaped(&profile);
            // A different lifetime can explicitly reuse the same profile.
            let (replacement, snapshot) =
                Client::open(&healthy, &profile, Duration::from_secs(5), Arc::default()).unwrap();
            assert_eq!(snapshot, expected);
            drop(replacement);
            assert_reaped(&profile);
        });
    }

    #[test]
    fn failed_close_reports_abnormal_exit_after_receiving_its_reply() {
        let temp = TempProfile::new();
        let runtime = start(
            &temp,
            r#"
            IFS= read -r request
            printf '%s\n' '{"version":1,"id":2,"ok":true,"value":null}'
            printf 'private log output\n' >&2
            exit 31
        "#,
        );
        let profile = temp.paths();
        let (client, _) =
            Client::open(&runtime, &profile, Duration::from_secs(5), Arc::default()).unwrap();
        let message = client.close().unwrap_err().to_string();
        assert!(message.contains("exit status: 31"), "{message}");
        assert!(
            message.contains("Other stderr output withheld"),
            "{message}"
        );
        assert!(!message.contains("private log output"));
        assert_reaped(&profile);
    }

    #[test]
    fn explicit_close_waits_for_the_helper_to_exit() {
        let temp = TempProfile::new();
        let runtime = start(
            &temp,
            r#"
            IFS= read -r request
            case "$request" in
              *'"operation":"close"'*) printf '%s\n' '{"version":1,"id":2,"ok":true,"value":null}' ;;
              *) exit 1 ;;
            esac
        "#,
        );
        let profile = temp.paths();
        let (client, _) =
            Client::open(&runtime, &profile, Duration::from_secs(5), Arc::default()).unwrap();
        client.close().unwrap();
        assert_reaped(&profile);
    }
}
