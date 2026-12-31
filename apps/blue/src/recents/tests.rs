use super::{
    storage::{MAX_FILE_BYTES, load, lock, merge, replace, stage},
    *,
};
use gpui_kit::{self as gpui, TestAppContext};
#[cfg(unix)]
use std::os::unix::ffi::OsStringExt;
#[cfg(windows)]
use std::os::windows::ffi::OsStringExt;
use std::{cell::Cell, ffi::OsString, fs, io, rc::Rc, sync::mpsc, time::Duration};

fn forget_ok(path: &Path, cx: &mut App) {
    forget(path, cx, |_| panic!("Removal should succeed"));
}

#[gpui::test]
fn most_recent_distinct_projects_survive_restart_and_removal(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("settings").join("recent-projects");
    let projects: Vec<_> = (0..12)
        .map(|number| dir.path().join(format!("{number}.BLUE")))
        .collect();
    fs::write(&projects[4], b"unchanged").unwrap();

    cx.update(|cx| {
        record(&projects[4], cx);
        forget_ok(&projects[4], cx);
        assert!(paths(cx).is_empty());

        cx.set_global(RecentProjects::default());
        record(&projects[4], cx);
        assert_eq!(paths(cx), std::slice::from_ref(&projects[4]));
        forget_ok(&projects[4], cx);
        assert!(paths(cx).is_empty());

        install_at(storage.clone(), cx);
        assert!(!storage.exists());
        for path in &projects {
            record(path, cx);
        }
        let mut expected: Vec<_> = projects[2..].iter().rev().cloned().collect();
        assert_eq!(paths(cx), expected);
        record(&projects[4], cx);
        expected.retain(|path| path != &projects[4]);
        expected.insert(0, projects[4].clone());
        for path in [
            PathBuf::from("relative.blue"),
            dir.path().join("ignored.csd"),
        ] {
            record(&path, cx);
        }
        finish_writes(cx);
        assert_eq!(load(&storage).unwrap(), expected);
        install_at(storage.clone(), cx);
        assert_eq!(paths(cx), expected);
        forget_ok(&projects[4], cx);
        assert_eq!(paths(cx), &expected[1..]);
        finish_writes(cx);
        assert_eq!(load(&storage).unwrap(), &expected[1..]);
    });
    assert_eq!(fs::read(&projects[4]).unwrap(), b"unchanged");
}

#[gpui::test]
fn malformed_settings_are_ignored_and_left_alone(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("recent-projects");
    let project = dir.path().join("project.blue");
    let duplicate = [project.clone(), project.clone()];
    replace(&storage, &duplicate).unwrap();
    let repeated = fs::read(&storage).unwrap();
    replace(&storage, std::slice::from_ref(&project)).unwrap();
    let valid = fs::read(&storage).unwrap();
    let mut oversized = valid.clone();
    oversized.resize(MAX_FILE_BYTES + 2, 0);

    for corrupt in [
        b"old format".as_slice(),
        &valid[..valid.len() - 1],
        &repeated,
        &oversized,
    ] {
        fs::write(&storage, corrupt).unwrap();
        cx.update(|cx| {
            install_at(storage.clone(), cx);
            forget_ok(&project, cx);
            assert!(paths(cx).is_empty());
        });
        flush(cx);
        assert_eq!(fs::read(&storage).unwrap(), corrupt);
    }
    cx.update(|cx| record(&project, cx));
    flush(cx);
    assert_eq!(load(&storage).unwrap(), [project]);
}

#[gpui::test]
fn inaccessible_settings_keep_memory_and_recover_on_the_next_record(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("recent-projects");
    fs::create_dir(&storage).unwrap();
    let sentinel = storage.join("keep");
    fs::write(&sentinel, b"untouched").unwrap();
    let project = dir.path().join("kept.blue");

    cx.update(|cx| {
        install_at(storage.clone(), cx);
        record(&project, cx);
        assert_eq!(paths(cx), std::slice::from_ref(&project));
    });
    flush(cx);
    cx.read(|cx| assert_eq!(paths(cx), std::slice::from_ref(&project)));
    assert_eq!(fs::read(&sentinel).unwrap(), b"untouched");
    assert!(storage.with_added_extension("lock").is_file());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    fs::remove_dir_all(&storage).unwrap();
    cx.update(|cx| record(&project, cx));
    flush(cx);
    assert_eq!(load(&storage).unwrap(), [project]);
}

#[gpui::test]
fn stale_local_state_merges_against_disk_and_never_resurrects_forget(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("recent-projects");
    let a = dir.path().join("a.blue");
    let b = dir.path().join("b.blue");
    let external = dir.path().join("external.blue");
    replace(&storage, std::slice::from_ref(&a)).unwrap();
    cx.update(|cx| install_at(storage.clone(), cx));

    // An independent writer changes disk after the in-memory startup read.
    merge(
        &storage,
        &[
            Operation::Forget(a.clone()),
            Operation::Record(external.clone()),
        ],
    )
    .unwrap();
    cx.update(|cx| {
        record(&b, cx);
        assert_eq!(paths(cx), [b.clone(), a.clone()]);
        forget_ok(&a, cx);
        assert_eq!(paths(cx), std::slice::from_ref(&b));
    });
    flush(cx);
    cx.read(|cx| assert_eq!(paths(cx), [b.clone(), external.clone()]));
    assert_eq!(load(&storage).unwrap(), [b, external]);
}

#[gpui::test]
fn a_contended_forget_reverts_only_the_failed_removal_and_can_retry(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("recent-projects");
    let a = dir.path().join("a.blue");
    let b = dir.path().join("b.blue");
    replace(&storage, std::slice::from_ref(&a)).unwrap();
    cx.update(|cx| install_at(storage.clone(), cx));

    let guard = lock(&storage).unwrap();
    let failed = Rc::new(Cell::new(false));
    cx.update(|cx| {
        let report = failed.clone();
        forget(&a, cx, move |_| report.set(true));
        record(&b, cx);
        assert_eq!(paths(cx), std::slice::from_ref(&b));
        assert!(!failed.get());
    });
    flush(cx);
    assert!(failed.get());
    cx.read(|cx| assert_eq!(paths(cx), [b.clone(), a.clone()]));
    assert_eq!(load(&storage).unwrap(), std::slice::from_ref(&a));
    drop(guard);

    cx.update(|cx| {
        record(&b, cx);
        forget_ok(&a, cx);
        assert_eq!(paths(cx), std::slice::from_ref(&b));
    });
    flush(cx);
    assert_eq!(load(&storage).unwrap(), [b]);
}

#[gpui::test]
fn failed_publication_keeps_successful_reread_and_rolls_back_removal(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("recent-projects");
    let a = dir.path().join("a.blue");
    let b = dir.path().join("b.blue");
    let c = dir.path().join("c.blue");
    replace(&storage, std::slice::from_ref(&a)).unwrap();
    cx.update(|cx| {
        install_at(storage.clone(), cx);
        let writer = Writer::start_with(storage.clone(), |path, operations| {
            storage::merge_with(path, operations, |_, _| {
                Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "staging failed",
                ))
            })
        })
        .unwrap();
        cx.global_mut::<RecentProjects>().persistence = Persistence::Disk(writer);
    });
    merge(
        &storage,
        &[Operation::Forget(a.clone()), Operation::Record(b.clone())],
    )
    .unwrap();

    cx.update(|cx| {
        record(&c, cx);
        assert_eq!(paths(cx), [c.clone(), a]);
    });
    flush(cx);
    cx.read(|cx| assert_eq!(paths(cx), [c, b.clone()]));
    assert_eq!(load(&storage).unwrap(), std::slice::from_ref(&b));

    // Inject an external addition along with the failed local removal.
    let d = dir.path().join("d.blue");
    merge(&storage, &[Operation::Record(d.clone())]).unwrap();
    let failed = Rc::new(Cell::new(false));
    cx.update(|cx| {
        let report = failed.clone();
        forget(&b, cx, move |_| report.set(true));
        assert!(!paths(cx).contains(&b));
    });
    flush(cx);
    assert!(failed.get());
    cx.read(|cx| assert_eq!(paths(cx), [d.clone(), b.clone()]));
    assert_eq!(load(&storage).unwrap(), [d, b]);
}

#[gpui::test]
fn quit_drains_queued_recent_updates(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("recent-projects");
    let a = dir.path().join("a.blue");
    let b = dir.path().join("b.blue");
    cx.update(|cx| {
        install_at(storage.clone(), cx);
        drain_on_quit(cx);
        record(&a, cx);
        record(&b, cx);
        forget_ok(&a, cx);
    });
    cx.update(App::shutdown);
    assert_eq!(load(&storage).unwrap(), [b]);
}

#[gpui::test]
fn gated_recent_writer_does_not_hold_up_other_quit_observers(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("recent-projects");
    let project = dir.path().join("project.blue");
    let (entered, started) = mpsc::channel();
    let (release, gate) = mpsc::channel();
    let (completed, completion) = mpsc::channel();
    cx.update(|cx| {
        install_at(storage.clone(), cx);
        let writer = Writer::start_with(storage.clone(), move |path, operations| {
            entered.send(()).unwrap();
            // A bounded fallback makes a blocking quit observer fail instead of
            // hanging the test before the next observer can release the gate.
            gate.recv_timeout(Duration::from_secs(3))
                .map_err(io::Error::other)?;
            let outcome = merge(path, operations);
            completed.send(()).unwrap();
            outcome
        })
        .unwrap();
        cx.global_mut::<RecentProjects>().persistence = Persistence::Disk(writer);
        drain_on_quit(cx);
        cx.on_app_quit(move |cx| {
            assert!(matches!(
                cx.global::<RecentProjects>().persistence,
                Persistence::Unavailable
            ));
            release.send(()).unwrap();
            async {}
        })
        .detach();
        record(&project, cx);
    });
    started.recv_timeout(Duration::from_secs(3)).unwrap();
    cx.update(App::shutdown);
    completion
        .try_recv()
        .expect("quit should wait for the released worker");
    assert_eq!(load(&storage).unwrap(), [project]);
}

#[cfg(unix)]
#[test]
fn rejects_nonregular_and_symlink_lock_files() {
    use std::{os::unix::fs::symlink, process::Command};

    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("recent-projects");
    let lock_path = storage.with_added_extension("lock");
    let target = dir.path().join("target");
    fs::write(&target, "unchanged").unwrap();
    symlink(&target, &lock_path).unwrap();
    assert_eq!(
        lock(&storage).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    assert_eq!(fs::read_to_string(target).unwrap(), "unchanged");
    fs::remove_file(&lock_path).unwrap();

    assert!(
        Command::new("mkfifo")
            .arg(lock_path)
            .status()
            .unwrap()
            .success()
    );
    let (finished, result) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = finished.send(lock(&storage));
    });
    assert_eq!(
        result
            .recv_timeout(Duration::from_secs(3))
            .expect("opening the lock FIFO must not wait for a reader")
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidInput,
    );
}

#[test]
fn acknowledging_an_older_batch_does_not_overwrite_newer_pending_operations() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.blue");
    let b = dir.path().join("b.blue");
    let c = dir.path().join("c.blue");
    let mut recent = RecentProjects::default();
    for operation in [
        Operation::Record(a.clone()),
        Operation::Forget(a.clone()),
        Operation::Record(b.clone()),
    ] {
        recent.pending.push_back(Pending {
            operation,
            on_error: None,
        });
    }
    recent.complete(Some(Batch {
        count: 1,
        result: Ok(vec![a, c.clone()]),
    }));
    assert_eq!(recent.paths, [b, c]);
}

#[test]
fn abandoning_a_staged_replacement_keeps_the_committed_history() {
    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("recent-projects");
    let original = [dir.path().join("original.blue")];
    replace(&storage, &original).unwrap();
    let staged = stage(&storage, &[dir.path().join("unpublished.blue")]).unwrap();
    assert_eq!(load(&storage).unwrap(), original);
    drop(staged);
    assert_eq!(load(&storage).unwrap(), original);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn storage_round_trips_native_paths_without_normalizing_spelling() {
    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("recent-projects");
    let folder = dir.path().join("音 études");
    #[cfg(unix)]
    let special = OsString::from_vec(b"line\nbreak\\quote\"\xff.BLUE".to_vec());
    #[cfg(windows)]
    let special = OsString::from_wide(&[0xd800, 0x002e, 0x0042, 0x004c, 0x0055, 0x0045]);

    let original = [
        folder.join(&special),
        folder.join(".").join(&special),
        dir.path().join("unused").join("..").join("Piano.blue"),
    ];
    replace(&storage, &original).unwrap();
    let persisted: Vec<_> = load(&storage)
        .unwrap()
        .into_iter()
        .map(PathBuf::into_os_string)
        .collect();
    assert_eq!(persisted, original.map(PathBuf::into_os_string));
}

#[gpui::test]
fn clear_persists_noops_when_empty_and_rolls_back_on_lock_failure(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("recent-projects");
    let a = dir.path().join("a.blue");
    let b = dir.path().join("b.blue");
    let external = dir.path().join("external.blue");

    cx.update(|cx| {
        install_at(storage.clone(), cx);
        clear(cx, |_| panic!("Empty clear should be a no-op"));
    });
    flush(cx);
    assert!(!storage.exists());

    cx.update(|cx| {
        record(&a, cx);
        record(&b, cx);
    });
    flush(cx);
    assert_eq!(load(&storage).unwrap(), [b.clone(), a.clone()]);

    // Lock contention rolls back clear and invokes the error callback.
    let guard = lock(&storage).unwrap();
    let failed = Rc::new(Cell::new(false));
    cx.update(|cx| {
        let report = failed.clone();
        clear(cx, move |_| report.set(true));
        assert!(paths(cx).is_empty());
    });
    flush(cx);
    assert!(failed.get());
    cx.read(|cx| assert_eq!(paths(cx), [b.clone(), a.clone()]));
    assert_eq!(load(&storage).unwrap(), [b.clone(), a.clone()]);
    drop(guard);

    // Failed publication after an external update preserves the external disk list.
    cx.update(|cx| {
        let writer = Writer::start_with(storage.clone(), |path, operations| {
            storage::merge_with(path, operations, |_, _| {
                Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "staging failed",
                ))
            })
        })
        .unwrap();
        cx.global_mut::<RecentProjects>().persistence = Persistence::Disk(writer);
    });
    merge(&storage, &[Operation::Record(external.clone())]).unwrap();
    let failed = Rc::new(Cell::new(false));
    cx.update(|cx| {
        let report = failed.clone();
        clear(cx, move |_| report.set(true));
        assert!(paths(cx).is_empty());
    });
    flush(cx);
    assert!(failed.get());
    let expected_external = [external.clone(), b.clone(), a.clone()];
    cx.read(|cx| assert_eq!(paths(cx), expected_external));
    assert_eq!(load(&storage).unwrap(), expected_external);

    // Reinstall normal writer, clear cleanly, and confirm persistence across reload.
    cx.update(|cx| {
        install_at(storage.clone(), cx);
        clear(cx, |_| panic!("Clear should succeed"));
        assert!(paths(cx).is_empty());
    });
    flush(cx);
    assert_eq!(load(&storage).unwrap(), Vec::<PathBuf>::new());
    cx.update(|cx| install_at(storage.clone(), cx));
    cx.read(|cx| assert!(paths(cx).is_empty()));
}

#[test]
fn menu_labels_disambiguate_colliding_names_and_parents() {
    let unique = PathBuf::from("/alpha/one.blue");
    let dup_a = PathBuf::from("/alpha/same.blue");
    let dup_b = PathBuf::from("/beta/same.blue");
    let dup_b_dot = PathBuf::from("/beta/./same.blue");
    let labels = menu_labels(&[
        unique.clone(),
        dup_a.clone(),
        dup_b.clone(),
        dup_b_dot.clone(),
    ]);
    assert_eq!(&*labels[0], "one.blue");
    assert_eq!(&*labels[1], "same.blue — /alpha");
    assert_eq!(&*labels[2], "same.blue — /beta/same.blue");
    assert_eq!(&*labels[3], "same.blue — /beta/./same.blue");

    // Control characters and non-UTF-8 bytes stay single-line and distinct.
    #[cfg(unix)]
    {
        let ctrl_a = PathBuf::from("/dir/line\nbreak.blue");
        let ctrl_b = PathBuf::from("/dir/line\rbreak.blue");
        let raw_a = PathBuf::from(OsString::from_vec(b"/dir/song\xff.blue".to_vec()));
        let raw_b = PathBuf::from(OsString::from_vec(b"/dir/song\xfe.blue".to_vec()));
        let special = menu_labels(&[ctrl_a, ctrl_b, raw_a, raw_b]);
        for label in &special {
            assert!(!label.chars().any(char::is_control), "{label:?}");
        }
        assert_ne!(special[0], special[1]);
        assert_ne!(special[2], special[3]);
    }
}

#[gpui::test]
fn clear_with_disconnected_writer_keeps_confirmed_and_reports_error(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("recent-projects");
    let a = dir.path().join("a.blue");
    let failed = Rc::new(Cell::new(false));
    cx.update(|cx| {
        install_at(storage.clone(), cx);
        record(&a, cx);
    });
    flush(cx);
    cx.update(|cx| {
        // Simulate a disconnected writer without changing confirmed disk state.
        cx.global_mut::<RecentProjects>().persistence = Persistence::Unavailable;
        let report = failed.clone();
        clear(cx, move |_| report.set(true));
    });
    cx.run_until_parked();
    assert!(failed.get());
    cx.read(|cx| assert_eq!(paths(cx), std::slice::from_ref(&a)));
    assert_eq!(load(&storage).unwrap(), std::slice::from_ref(&a));
}

#[test]
fn failed_clear_preserves_concurrent_pending_record_and_forget() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.blue");
    let b = dir.path().join("b.blue");
    let c = dir.path().join("c.blue");
    let failed = Rc::new(Cell::new(false));
    let report = failed.clone();
    let mut recent = RecentProjects {
        confirmed: vec![a.clone(), b.clone()],
        paths: vec![c.clone()],
        ..RecentProjects::default()
    };
    recent.pending.push_back(Pending {
        operation: Operation::Clear,
        on_error: Some(Box::new(move |_| report.set(true))),
    });
    recent.pending.push_back(Pending {
        operation: Operation::Record(c.clone()),
        on_error: None,
    });
    recent.pending.push_back(Pending {
        operation: Operation::Forget(b.clone()),
        on_error: None,
    });
    let errors = recent.complete(Some(Batch {
        count: 1,
        result: Err(storage::MergeError {
            error: io::Error::new(io::ErrorKind::PermissionDenied, "denied"),
            before: Some(vec![a.clone(), b.clone()]),
        }),
    }));
    assert_eq!(errors.len(), 1);
    assert_eq!(recent.paths, [c, a]);
}

#[gpui::test]
fn failed_record_warns_without_paths_and_retry_merges_another_writer(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    cx.add_empty_window();
    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("recent-projects");
    let local = dir.path().join("private.blue");
    let other = dir.path().join("other.blue");
    cx.update(|cx| {
        crate::preference_warnings::install(cx);
        install_at(storage.clone(), cx);
    });
    fs::create_dir(&storage).unwrap();
    cx.update(|cx| record(&local, cx));
    flush(cx);
    cx.read(|cx| assert_eq!(paths(cx), std::slice::from_ref(&local)));
    let (_, message) = cx.pending_prompt().unwrap();
    assert!(message.contains("recent projects"));
    assert!(!message.contains("private.blue"));
    cx.simulate_prompt_answer("OK");

    fs::remove_dir(&storage).unwrap();
    merge(&storage, &[Operation::Record(other.clone())]).unwrap();
    cx.update(|cx| record(&local, cx));
    flush(cx);
    assert_eq!(load(&storage).unwrap(), [local.clone(), other.clone()]);
    cx.read(|cx| {
        assert_eq!(paths(cx), [local, other]);
        assert!(!Reporter::get(cx).failed(Preference::RecentProjects));
    });
    assert!(!cx.has_pending_prompt());
}
