use super::Welcome;
use crate::{recents, workbench::Workbench, zoom};
use gpui_kit::{
    self as gpui, AnyWindowHandle, AppContext as _, Entity, KeyUpEvent, Keystroke, Modifiers,
    OwnedMenuItem, TestAppContext, VisualTestContext, component::Root, px, size,
};
use std::{fs, path::Path};

use crate::test_support::UNTITLED as START;

fn init(cx: &mut TestAppContext, storage: &Path) {
    cx.update(|cx| {
        crate::configure(cx);
        zoom::install(cx, None);
        recents::install_at(storage.to_owned(), cx);
    });
}

fn open(cx: &mut TestAppContext) -> (AnyWindowHandle, VisualTestContext, Entity<Welcome>) {
    let mut welcome = None;
    let handle = cx.open_window(size(px(1200.), px(800.)), |window, cx| {
        let view = cx.new(|cx| Welcome::new(window, cx));
        welcome = Some(view.clone());
        Root::new(crate::document_content(view, cx), window, cx)
    });
    let mut view = VisualTestContext::from_window(handle.into(), cx);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    (handle.into(), view, welcome.unwrap())
}

fn key(view: &mut VisualTestContext, key: &str) {
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    view.simulate_keystrokes(&format!("{modifier}-{key}"));
    view.run_until_parked();
}

fn enter(view: &mut VisualTestContext) {
    view.simulate_keystrokes("enter");
    // GPUI's Div emits keyboard clicks on release.
    view.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
    view.run_until_parked();
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let bounds = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("Missing {selector}"));
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
}

fn assert_welcome(view: &mut VisualTestContext, welcome: &Entity<Welcome>) {
    view.update(|window, cx| {
        let root = window.root::<Root>().flatten().unwrap();
        assert_eq!(
            crate::window_content(root.read(cx), cx).entity_id(),
            welcome.entity_id()
        );
    });
    assert_eq!(view.document_path(), None);
    assert!(view.debug_bounds("welcome-new").is_some());
}

fn assert_project(
    cx: &TestAppContext,
    handle: AnyWindowHandle,
    view: &mut VisualTestContext,
    path: Option<&Path>,
) {
    assert_eq!(cx.read(|cx| cx.windows()), [handle]);
    view.update(|window, cx| {
        let root = window.root::<Root>().flatten().unwrap();
        assert!(
            crate::window_content(root.read(cx), cx)
                .downcast::<Workbench>()
                .is_ok()
        );
    });
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    assert_eq!(view.document_path().as_deref(), path);
    assert!(view.debug_bounds("welcome-new").is_none());
    assert!(!view.window_title().unwrap().contains("Read only"));
}

#[gpui::test]
fn empty_welcome_has_inactive_transport_and_new_opens_in_place(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("recents");
    init(cx, &storage);
    let (handle, mut view, welcome) = open(cx);
    assert!(crate::startup_input(std::iter::empty()).unwrap().is_none());
    assert_welcome(&mut view, &welcome);
    assert!(view.debug_bounds("welcome-list").is_none());

    let toolbar = view.debug_bounds("blue-toolbar").unwrap();
    let title = view.debug_bounds("welcome-title").unwrap();
    let new = view.debug_bounds("welcome-new").unwrap();
    let open = view.debug_bounds("welcome-open").unwrap();
    assert!(title.top() > toolbar.bottom() && title.bottom() < new.top());
    assert!(new.right() < open.left());
    assert_eq!(new.top(), open.top());
    assert!((f32::from(title.center().x - (new.left() + open.right()) / 2.)).abs() < 2.);

    click(&mut view, "blue-play");
    key(&mut view, "r");
    key(&mut view, "s");
    key(&mut view, "shift-s");
    assert!(!cx.did_prompt_for_new_path());
    assert_welcome(&mut view, &welcome);

    click(&mut view, "welcome-new");
    assert_project(cx, handle, &mut view, None);
    assert_eq!(
        view.window_title().unwrap(),
        "Blue - New Project - [UNSAVED PROJECT]"
    );
    assert!(cx.read(|cx| recents::paths(cx).is_empty()));
    assert!(!storage.exists());
}

#[gpui::test]
fn welcome_picker_cancels_and_retries_after_rejected_choices(cx: &mut TestAppContext) {
    let dir = crate::test_support::project_dir();
    init(cx, &dir.path().join("recents"));
    let (handle, mut view, welcome) = open(cx);

    click(&mut view, "welcome-open");
    key(&mut view, "o");
    key(&mut view, "n");
    assert_welcome(&mut view, &welcome);
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories && options.multiple);
        None
    });
    view.run_until_parked();
    assert!(
        !cx.did_prompt_for_paths(),
        "duplicate Open queued a second picker"
    );
    assert!(!cx.has_pending_prompt());
    assert_welcome(&mut view, &welcome);

    let invalid = dir.path().join("invalid.blue");
    fs::write(&invalid, "<not-a-blue-project>").unwrap();
    let directory = dir.path().join("directory.blue");
    fs::create_dir(&directory).unwrap();
    for (path, detail) in [
        (dir.path().join("wrong.csd"), ".blue extension"),
        (dir.path().join("missing.blue"), "Cannot read project"),
        (directory, "Expected a regular project file"),
        (invalid, "XML"),
    ] {
        key(&mut view, "o");
        cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
        view.run_until_parked();
        let (_, message) = cx
            .pending_prompt()
            .expect("project selection should show an alert");
        assert!(message.contains(detail), "{message}");
        cx.simulate_prompt_answer("OK");
        view.run_until_parked();
        assert_welcome(&mut view, &welcome);
        assert!(cx.read(|cx| recents::paths(cx).is_empty()));
    }

    let valid = dir.path().join("valid.BLUE");
    fs::write(&valid, START).unwrap();
    key(&mut view, "o");
    cx.simulate_path_prompt_response(|_| Some(vec![valid.clone()]));
    view.run_until_parked();
    assert_project(cx, handle, &mut view, Some(&valid));
    cx.read(|cx| assert_eq!(recents::paths(cx), [valid]));
}

#[gpui::test]
fn late_picker_ignores_a_closed_window(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("recents");
    init(cx, &storage);
    let path = dir.path().join("late.blue");
    fs::write(&path, START).unwrap();
    // Keep the old entity alive so the guard must reject a late result even
    // when the picker still has an upgradeable weak reference.
    let (_, mut view, _welcome) = open(cx);
    key(&mut view, "o");
    assert!(cx.did_prompt_for_paths());
    key(&mut view, "w");
    assert!(cx.read(|cx| cx.windows().is_empty()));
    cx.simulate_path_prompt_response(|_| Some(vec![path]));
    cx.background_executor.run_until_parked();
    cx.read(|cx| {
        assert!(cx.windows().is_empty());
        assert!(recents::paths(cx).is_empty());
    });
    assert!(!cx.has_pending_prompt());
    assert!(!storage.exists());
}

#[gpui::test]
fn late_picker_cannot_replace_a_new_welcome_view(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    init(cx, &dir.path().join("recents"));
    let path = dir.path().join("late.blue");
    fs::write(&path, START).unwrap();
    let (_, mut view, old) = open(cx);
    key(&mut view, "o");
    let replacement = view.update(|window, cx| {
        let replacement = cx.new(|cx| Welcome::new(window, cx));
        window.replace_root(cx, |window, cx| Root::new(replacement.clone(), window, cx));
        replacement
    });
    cx.simulate_path_prompt_response(|_| Some(vec![path]));
    view.run_until_parked();
    assert_ne!(old, replacement);
    assert_welcome(&mut view, &replacement);
    assert!(cx.read(|cx| recents::paths(cx).is_empty()));
}

#[gpui::test]
fn recent_open_and_forget_keep_project_files_intact(cx: &mut TestAppContext) {
    let dir = crate::test_support::project_dir();
    let storage = dir.path().join("recents");
    let kept = dir.path().join("keep.blue");
    let forgotten = dir.path().join("forget.blue");
    let missing = dir.path().join("stale.blue");
    fs::write(&kept, START).unwrap();
    fs::write(&forgotten, START).unwrap();

    init(cx, &storage);
    cx.update(|cx| {
        for path in [&kept, &forgotten, &missing] {
            recents::record(path, cx);
        }
    });
    let (handle, mut view, welcome) = open(cx);
    click(&mut view, "welcome-recent-0");
    let (_, message) = cx.pending_prompt().unwrap();
    assert!(
        message.contains(missing.to_string_lossy().as_ref()),
        "{message}"
    );
    assert!(message.contains("Cannot read project"), "{message}");
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert_welcome(&mut view, &welcome);
    click(&mut view, "welcome-forget-1");
    assert_welcome(&mut view, &welcome);
    assert_eq!(fs::read_to_string(&forgotten).unwrap(), START);

    // Reinstall the store before opening the remembered project to check disk state.
    cx.update(|cx| recents::install_at(storage.clone(), cx));
    cx.read(|cx| assert_eq!(recents::paths(cx), [missing.clone(), kept.clone()]));
    click(&mut view, "welcome-recent-1");
    assert_project(cx, handle, &mut view, Some(&kept));
    assert!(!cx.did_prompt_for_paths());
    cx.read(|cx| assert_eq!(recents::paths(cx), [kept.clone(), missing]));
    assert_eq!(fs::read_to_string(&kept).unwrap(), START);
}

#[gpui::test]
fn welcome_file_menu_and_quit_work_without_a_document(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    init(cx, &dir.path().join("recents"));
    let (_, mut view, welcome) = open(cx);
    if cfg!(target_os = "macos") {
        assert!(view.debug_bounds("blue-file").is_none());
        let menus = cx.read(|cx| cx.get_menus().unwrap());
        let file = menus.iter().find(|menu| menu.name == "File").unwrap();
        let open = file
            .items
            .iter()
            .find_map(|entry| match entry {
                OwnedMenuItem::Action { action, .. }
                    if action.as_any().is::<crate::OpenProject>() =>
                {
                    Some(action)
                }
                _ => None,
            })
            .unwrap();
        view.update(|window, cx| window.dispatch_action(open.boxed_clone(), cx));
        view.run_until_parked();
    } else {
        click(&mut view, "blue-file");
        view.simulate_keystrokes("down down enter");
        view.run_until_parked();
    }
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    assert_welcome(&mut view, &welcome);
    key(&mut view, "q");
    assert!(cx.read(|cx| cx.windows().is_empty()));
    assert!(!cx.has_pending_prompt());
}

#[gpui::test]
fn zoomed_narrow_welcome_keeps_long_lists_keyboard_accessible(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    init(cx, &dir.path().join("recents"));
    cx.update(|cx| {
        for n in (0..10).rev() {
            recents::record(
                &dir.path()
                    .join(format!("Long name for a work in progress number {n}.blue")),
                cx,
            );
        }
    });
    let (handle, mut view, welcome) = open(cx);
    let width = px(480.);
    let height = px(620.);
    view.simulate_resize(size(width, height));
    for _ in 0..20 {
        view.dispatch_action(zoom::ZoomIn);
    }
    view.run_until_parked();
    view.update(|window, cx| {
        assert_eq!(zoom::percent(cx), 300);
        assert_eq!(window.rem_size(), px(48.));
    });
    let toolbar = view.debug_bounds("blue-toolbar").unwrap();
    let new = view.debug_bounds("welcome-new").unwrap();
    let open = view.debug_bounds("welcome-open").unwrap();
    assert!(new.top() >= toolbar.bottom() && new.bottom() <= open.top());
    for selector in [
        "welcome-new",
        "welcome-open",
        "welcome-recent-9",
        "welcome-forget-9",
    ] {
        let bounds = view.debug_bounds(selector).unwrap();
        assert!(bounds.left() >= px(0.) && bounds.right() <= width);
    }
    assert!(view.debug_bounds("welcome-forget-9").unwrap().bottom() > height);

    // Reverse Tab wraps to the final control, below the initial viewport.
    view.update(|window, cx| {
        let focus = welcome.read(cx).focus.clone();
        focus.focus(window, cx);
    });
    view.run_until_parked();
    view.simulate_keystrokes("shift-tab");
    view.run_until_parked();
    let last = view.debug_bounds("welcome-forget-9").unwrap();
    assert!(
        last.top() >= toolbar.bottom() && last.bottom() <= height,
        "last {last:?} toolbar {toolbar:?} height {height:?}"
    );
    enter(&mut view);
    assert_welcome(&mut view, &welcome);
    assert_eq!(cx.read(|cx| recents::paths(cx).len()), 9);
    assert!(cx.read(|cx| {
        recents::paths(cx)
            .iter()
            .all(|path| !path.ends_with("Long name for a work in progress number 9.blue"))
    }));

    view.update(|window, cx| assert!(welcome.read(cx).focus.is_focused(window)));
    // On non-macOS the compact menu is a tab stop ahead of the page.
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "tab"
    } else {
        "tab tab"
    });
    view.run_until_parked();
    let new = view.debug_bounds("welcome-new").unwrap();
    assert!(new.top() >= toolbar.bottom() && new.bottom() <= height);
    enter(&mut view);
    assert_project(cx, handle, &mut view, None);
}

#[gpui::test]
fn keyboard_can_forget_one_of_two_distinct_native_path_spellings(cx: &mut TestAppContext) {
    let dir = crate::test_support::project_dir();
    init(cx, &dir.path().join("recents"));
    let original = dir.path().join("same.blue");
    let dotted = dir.path().join(".").join("same.blue");
    assert_ne!(original.as_os_str(), dotted.as_os_str());
    fs::write(&original, START).unwrap();
    let (handle, mut view, welcome) = open(cx);
    assert!(view.debug_bounds("welcome-list").is_none());

    cx.update(|cx| {
        recents::record(&original, cx);
        recents::record(&dotted, cx);
    });
    view.run_until_parked();
    assert!(view.debug_bounds("welcome-recent-1").is_some());

    // Wrap to the last remove button, then move back to the first.
    view.simulate_keystrokes("shift-tab shift-tab shift-tab");
    view.run_until_parked();
    enter(&mut view);
    assert_welcome(&mut view, &welcome);
    cx.read(|cx| {
        let [remaining] = recents::paths(cx) else {
            panic!("Expected one recent project")
        };
        assert_eq!(remaining.as_os_str(), original.as_os_str());
    });
    assert_eq!(fs::read_to_string(&original).unwrap(), START);

    click(&mut view, "welcome-recent-0");
    assert_project(cx, handle, &mut view, Some(&original));
}

#[gpui::test]
fn failed_removal_keeps_the_action_available_for_retry(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("recents");
    let project = dir.path().join("first.blue");
    init(cx, &storage);
    cx.update(|cx| recents::record(&project, cx));
    recents::flush(cx);
    let (_, mut view, welcome) = open(cx);

    let guard = fs::File::options()
        .write(true)
        .open(storage.with_added_extension("lock"))
        .unwrap();
    guard.try_lock().unwrap();
    click(&mut view, "welcome-forget-0");
    recents::flush(cx);
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    assert_welcome(&mut view, &welcome);
    assert!(view.debug_bounds("welcome-forget-0").is_some());
    drop(guard);

    click(&mut view, "welcome-forget-0");
    recents::flush(cx);
    assert!(!cx.has_pending_prompt());
    assert_welcome(&mut view, &welcome);
    assert!(view.debug_bounds("welcome-list").is_none());
    cx.update(|cx| recents::install_at(storage, cx));
    assert!(cx.read(|cx| recents::paths(cx).is_empty()));
}

#[gpui::test]
fn file_menu_recent_projects_syncs_opens_clears_and_handles_failures(cx: &mut TestAppContext) {
    let dir = crate::test_support::project_dir();
    let storage = dir.path().join("recents");
    let first = dir.path().join("first.blue");
    let second = dir.path().join("second.blue");
    let stale = dir.path().join("stale.blue");
    fs::write(&first, START).unwrap();
    fs::write(&second, START).unwrap();
    init(cx, &storage);

    let recent_submenu = |cx: &TestAppContext| {
        cx.read(|cx| {
            let menus = cx.get_menus().unwrap();
            let file = menus.iter().find(|menu| menu.name == "File").unwrap();
            file.items
                .iter()
                .find_map(|item| match item {
                    OwnedMenuItem::Submenu(sub) if sub.name == "Recent Projects" => {
                        Some(sub.items.clone())
                    }
                    _ => None,
                })
                .unwrap()
        })
    };

    // Initially empty -> disabled No Recent Projects.
    let items = recent_submenu(cx);
    assert_eq!(items.len(), 1);
    assert!(matches!(
        &items[0],
        OwnedMenuItem::Action { name, disabled, .. } if name == "No Recent Projects" && *disabled
    ));

    // Recording updates both Welcome and the application menu live.
    let (handle, mut view, welcome) = open(cx);
    cx.update(|cx| {
        recents::record(&first, cx);
        recents::record(&second, cx);
        recents::record(&stale, cx);
    });
    view.run_until_parked();
    let items = recent_submenu(cx);
    assert_eq!(items.len(), 5);
    let action_at = |idx: usize| match &items[idx] {
        OwnedMenuItem::Action { action, .. } => action.boxed_clone(),
        _ => panic!("expected action at {idx}"),
    };

    // Stale entry shows an alert without changing recents or replacing Welcome.
    view.update(|window, cx| window.dispatch_action(action_at(0), cx));
    view.run_until_parked();
    let (_, message) = cx.pending_prompt().unwrap();
    assert!(message.contains("Cannot read project"), "{message}");
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert_welcome(&mut view, &welcome);
    cx.read(|cx| {
        assert_eq!(
            recents::paths(cx),
            [stale.clone(), second.clone(), first.clone()]
        )
    });

    // Opening a valid recent entry from Welcome replaces Welcome in place and promotes it.
    view.update(|window, cx| window.dispatch_action(action_at(2), cx));
    view.run_until_parked();
    assert_project(cx, handle, &mut view, Some(&first));
    cx.read(|cx| {
        assert_eq!(
            recents::paths(cx),
            [first.clone(), stale.clone(), second.clone()]
        )
    });

    // From a project, cancelling leaves both the owner and the recent order intact.
    let items = recent_submenu(cx);
    let second_action = match &items[2] {
        OwnedMenuItem::Action { action, .. } => action.boxed_clone(),
        _ => panic!("expected action for second.blue"),
    };
    view.update(|window, cx| window.dispatch_action(second_action.boxed_clone(), cx));
    view.run_until_parked();
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert_project(cx, handle, &mut view, Some(&first));
    cx.read(|cx| {
        assert_eq!(cx.windows().len(), 1);
        assert_eq!(
            recents::paths(cx),
            [first.clone(), stale.clone(), second.clone()]
        );
    });
    view.update(|window, cx| window.dispatch_action(second_action, cx));
    view.run_until_parked();
    cx.simulate_prompt_answer("Open in New Window");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    cx.read(|cx| {
        assert_eq!(
            recents::paths(cx),
            [second.clone(), first.clone(), stale.clone()]
        )
    });

    // Locked Clear Recent fails with alert and preserves menu items.
    recents::flush(cx);
    let guard = fs::File::options()
        .write(true)
        .open(storage.with_added_extension("lock"))
        .unwrap();
    guard.try_lock().unwrap();
    view.dispatch_action(crate::ClearRecentProjects);
    recents::flush(cx);
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(
            recents::paths(cx),
            [second.clone(), first.clone(), stale.clone()]
        )
    });
    assert_eq!(recent_submenu(cx).len(), 5);
    drop(guard);

    // Clear Recent succeeds, updates menu back to No Recent Projects, and persists.
    view.dispatch_action(crate::ClearRecentProjects);
    recents::flush(cx);
    assert!(!cx.has_pending_prompt());
    cx.read(|cx| assert!(recents::paths(cx).is_empty()));
    let cleared = recent_submenu(cx);
    assert_eq!(cleared.len(), 1);
    assert!(matches!(
        &cleared[0],
        OwnedMenuItem::Action { name, disabled, .. } if name == "No Recent Projects" && *disabled
    ));
    cx.update(|cx| recents::install_at(storage, cx));
    cx.read(|cx| assert!(recents::paths(cx).is_empty()));
}

#[gpui::test]
fn clear_on_welcome_and_global_fallback_modal_guards(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let storage = dir.path().join("recents");
    let first = dir.path().join("first.blue");
    let second = dir.path().join("second.blue");
    fs::write(&first, START).unwrap();
    fs::write(&second, START).unwrap();
    init(cx, &storage);
    cx.update(|cx| recents::record(&first, cx));
    recents::flush(cx);
    let (_, mut view, welcome) = open(cx);
    assert!(view.debug_bounds("welcome-list").is_some());

    // Open a dialog over Welcome and verify global fallback handlers ignore
    // OpenRecentProject and ClearRecentProjects without altering recents or windows.
    view.update(|window, cx| {
        use gpui_kit::{ParentElement, component::WindowExt};
        window.open_dialog(cx, |dialog, _, _| dialog.child("modal"));
    });
    view.run_until_parked();
    cx.update(|cx| {
        let windows = cx.windows();
        let active = windows[0];
        let _ = active.update(cx, |_, window, cx| {
            window.dispatch_action(
                Box::new(crate::OpenRecentProject {
                    path: second.clone(),
                }),
                cx,
            );
            window.dispatch_action(Box::new(crate::ClearRecentProjects), cx);
        });
    });
    view.run_until_parked();
    recents::flush(cx);
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    cx.read(|cx| assert_eq!(recents::paths(cx), std::slice::from_ref(&first)));

    // Dismiss the dialog and verify ClearRecentProjects works directly on Welcome
    // (including rollback on lock contention).
    view.update(|window, cx| {
        use gpui_kit::component::WindowExt;
        window.close_all_dialogs(cx);
    });
    view.run_until_parked();
    let guard = fs::File::options()
        .write(true)
        .open(storage.with_added_extension("lock"))
        .unwrap();
    guard.try_lock().unwrap();
    view.dispatch_action(crate::ClearRecentProjects);
    recents::flush(cx);
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert_welcome(&mut view, &welcome);
    assert!(view.debug_bounds("welcome-list").is_some());
    drop(guard);

    view.dispatch_action(crate::ClearRecentProjects);
    recents::flush(cx);
    assert!(!cx.has_pending_prompt());
    assert!(view.debug_bounds("welcome-list").is_none());
    cx.read(|cx| assert!(recents::paths(cx).is_empty()));

    // Concurrent windows stay synced when another window records a project.
    let (_, mut welcome_two, _) = open(cx);
    assert!(welcome_two.debug_bounds("welcome-list").is_none());
    cx.update(|cx| recents::record(&second, cx));
    welcome_two.run_until_parked();
    assert!(welcome_two.debug_bounds("welcome-list").is_some());
    let menu_has_second = cx.read(|cx| {
        let menus = cx.get_menus().unwrap();
        let file = menus.iter().find(|menu| menu.name == "File").unwrap();
        file.items.iter().any(|item| match item {
            OwnedMenuItem::Submenu(sub) if sub.name == "Recent Projects" => {
                sub.items.iter().any(|entry| match entry {
                    OwnedMenuItem::Action { action, .. } => action
                        .as_any()
                        .downcast_ref::<crate::OpenRecentProject>()
                        .is_some_and(|open| open.path == second),
                    _ => false,
                })
            }
            _ => false,
        })
    });
    assert!(menu_has_second);
}

#[gpui::test]
fn welcome_open_example_uses_managed_library_and_ignores_stale_reply(cx: &mut TestAppContext) {
    let dir = crate::test_support::project_dir();
    let library = dir.path().join("user/examples");
    let record = dir.path().join("user/examples-record.json");
    let bundled = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    init(cx, &dir.path().join("recents"));
    cx.update(|cx| {
        crate::workbench::files::set_example_library_override(
            crate::workbench::files::ExampleLibraryOverride {
                bundled: Some(bundled),
                library: library.clone(),
                record,
            },
            cx,
        );
    });

    // Normal open from Welcome replaces Welcome in place.
    let (handle, mut view, _) = open(cx);
    view.dispatch_action(crate::OpenExample);
    view.run_until_parked();
    assert!(cx.did_prompt_for_paths());
    let chosen = library.join("features/mixer.blue");
    cx.simulate_path_prompt_response(|_| Some(vec![chosen.clone()]));
    view.run_until_parked();
    assert_project(cx, handle, &mut view, Some(&chosen));

    // Stale reply after replacing the Welcome view is ignored.
    let (_, mut view2, old) = open(cx);
    view2.dispatch_action(crate::OpenExample);
    view2.run_until_parked();
    assert!(cx.did_prompt_for_paths());
    let replacement = view2.update(|window, cx| {
        let replacement = cx.new(|cx| Welcome::new(window, cx));
        window.replace_root(cx, |window, cx| Root::new(replacement.clone(), window, cx));
        replacement
    });
    cx.simulate_path_prompt_response(|_| Some(vec![chosen]));
    view2.run_until_parked();
    assert_ne!(old, replacement);
    assert_welcome(&mut view2, &replacement);
}

#[gpui::test]
fn recovery_open_older_backup_keeps_the_original_and_suggests_its_name(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    init(cx, &dir.path().join("recents"));
    let original = dir.path().join("song.BLUE");
    let backup = dir.path().join("song.BLUE~");
    fs::write(&backup, START).unwrap();
    fs::File::options()
        .write(true)
        .open(&backup)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000))
        .unwrap();
    fs::write(&original, "original").unwrap();
    let (handle, mut view, welcome) = open(cx);
    for answer in ["Cancel", "Recover"] {
        click(&mut view, "welcome-open");
        cx.simulate_path_prompt_response(|_| Some(vec![backup.clone()]));
        view.run_until_parked();
        let (_, detail) = view.pending_prompt().unwrap();
        assert!(detail.contains("Recovery copy") && detail.contains("song.BLUE~"));
        assert!(!detail.contains("newer"));
        view.simulate_prompt_answer(answer);
        view.run_until_parked();
        if answer == "Cancel" {
            assert_welcome(&mut view, &welcome);
            assert_eq!(cx.read(|cx| cx.windows().len()), 1);
        }
    }
    let recovered = cx.read(|cx| cx.windows().into_iter().find(|h| *h != handle).unwrap());
    let mut view = VisualTestContext::from_window(recovered, cx);
    let project = view.update(|window, cx| {
        window.activate_window();
        let root = window.root::<Root>().flatten().unwrap();
        let shell = crate::window_content(root.read(cx), cx)
            .downcast::<Workbench>()
            .ok()
            .unwrap();
        shell.read(cx).script_project().unwrap()
    });
    cx.read(|cx| {
        let editor = project.read(cx);
        assert!(editor.history().unwrap().dirty());
        assert!(editor.path().is_none() && editor.directory().is_none());
        assert!(editor.track_audio_root().is_none());
        assert!(!editor.java_enabled() && !editor.javascript_enabled());
        assert!(recents::paths(cx).is_empty());
    });
    let destination = dir.path().join("saved.blue");
    for choice in [None, Some(&backup), Some(&original), Some(&destination)] {
        key(&mut view, "s");
        assert!(cx.did_prompt_for_new_path());
        let dialogs = cx.update(crate::file_dialog::recorded_dialogs);
        let save = dialogs.last().unwrap();
        assert_eq!(save.suggested_name.as_deref(), Some("song.BLUE"));
        assert!(
            same_file::is_same_file(save.starting_folder.as_ref().unwrap(), dir.path()).unwrap()
        );
        cx.simulate_new_path_selection(|_| choice.cloned());
        view.run_until_parked();
        if cx.has_pending_prompt() {
            cx.simulate_prompt_answer("OK");
            view.run_until_parked();
        }
        assert_eq!(fs::read_to_string(&original).unwrap(), "original");
        assert_eq!(fs::read_to_string(&backup).unwrap(), START);
        if choice != Some(&destination) {
            assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));
            assert!(cx.read(|cx| recents::paths(cx).is_empty()));
        }
    }
    assert_eq!(view.document_path().as_ref(), Some(&destination));
    cx.read(|cx| assert_eq!(recents::paths(cx), [destination]));
}

#[gpui::test]
fn recovery_missing_recent_project_and_explicit_drop_check_the_reply(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    init(cx, &dir.path().join("recents"));
    let original = dir.path().join("lost.blue");
    let backup = dir.path().join("lost.blue~");
    fs::write(&backup, START).unwrap();
    cx.update(|cx| recents::record(&original, cx));
    let (_, mut view, welcome) = open(cx);
    view.dispatch_action(crate::OpenRecentProject {
        path: original.clone(),
    });
    view.run_until_parked();
    let (_, detail) = view.pending_prompt().unwrap();
    assert!(detail.contains("could not be found") && detail.contains("save it as a .blue file"));
    fs::write(&original, "appeared").unwrap();
    view.simulate_prompt_answer("Recover");
    view.run_until_parked();
    assert!(view.pending_prompt().unwrap().1.contains("changed"));
    view.simulate_prompt_answer("OK");
    view.run_until_parked();
    assert_welcome(&mut view, &welcome);
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    fs::remove_file(&original).unwrap();
    crate::test_support::drop_files(&mut view, "welcome-new", std::slice::from_ref(&backup));
    assert!(
        view.pending_prompt()
            .unwrap()
            .1
            .contains("could not be found")
    );
    view.simulate_prompt_answer("Recover");
    view.run_until_parked();
    assert_eq!(cx.read(|cx| cx.windows().len()), 2);
    assert!(!original.exists());
    assert_eq!(fs::read_to_string(&backup).unwrap(), START);
    cx.read(|cx| assert_eq!(recents::paths(cx), [original]));
}

#[gpui::test]
fn recovery_reply_cannot_open_from_a_replaced_welcome(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    init(cx, &dir.path().join("recents"));
    let path = dir.path().join("late.blue~");
    fs::write(&path, START).unwrap();
    let (_, mut view, old) = open(cx);
    key(&mut view, "o");
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    view.run_until_parked();
    view.dispatch_action(crate::CloseWindow);
    view.run_until_parked();
    assert_welcome(&mut view, &old);
    assert!(view.pending_prompt().is_some());
    let replacement = view.update(|window, cx| {
        let replacement = cx.new(|cx| Welcome::new(window, cx));
        window.replace_root(cx, |window, cx| Root::new(replacement.clone(), window, cx));
        replacement
    });
    view.simulate_prompt_answer("Recover");
    view.run_until_parked();
    view.update(|window, cx| old.update(cx, |_, cx| assert!(!Welcome::accepts_action(window, cx))));
    assert_welcome(&mut view, &replacement);
    assert_eq!(cx.read(|cx| cx.windows().len()), 1);
    assert!(cx.read(|cx| recents::paths(cx).is_empty()));
    assert_eq!(fs::read_to_string(&path).unwrap(), START);
    fs::File::options()
        .read(true)
        .write(true)
        .open(path)
        .unwrap()
        .try_lock()
        .unwrap();
}
