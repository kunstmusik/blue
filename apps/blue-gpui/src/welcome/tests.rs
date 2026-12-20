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
    assert!(view.window_title().unwrap().contains("Untitled"));
    assert!(cx.read(|cx| recents::paths(cx).is_empty()));
    assert!(!storage.exists());
}

#[gpui::test]
fn welcome_picker_cancels_and_retries_after_rejected_choices(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    init(cx, &dir.path().join("recents"));
    let (handle, mut view, welcome) = open(cx);

    click(&mut view, "welcome-open");
    key(&mut view, "o");
    key(&mut view, "n");
    assert_welcome(&mut view, &welcome);
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories && !options.multiple);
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
    let dir = tempfile::tempdir().unwrap();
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
    let dir = tempfile::tempdir().unwrap();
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
