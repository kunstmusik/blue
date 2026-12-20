use blue_host::libraries::{Client, Error, LibraryType, NodeKind, Profile, Runtime, SupportStatus};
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

#[cfg(unix)]
mod process {
    use super::*;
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
