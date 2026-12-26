//! Every kind of window when the desktop leaves its frame to Blue.
use super::{Playback, Workbench, registry::PanelKey};
use crate::{
    test_support::{init, open_score},
    window_frame,
};
use gpui_kit::{
    self as gpui, AnyWindowHandle, AppContext as _, Decorations, Entity, TestAppContext, Tiling,
    VisualContext as _, VisualTestContext,
    component::{Root, window_paddings},
    px, size,
};

const STUDY: &str = include_str!("../../../../rust/fixtures/mixer-insert-study.blue");

fn decorate(cx: &TestAppContext, handle: AnyWindowHandle) -> VisualTestContext {
    cx.simulate_window_decorations_change(
        handle,
        Decorations::Client {
            tiling: Tiling::default(),
        },
    );
    let mut view = VisualTestContext::from_window(handle, cx);
    view.update(|window, _| window.refresh());
    view.run_until_parked();
    view
}

/// One title bar, with the content below it and inside the window.
fn assert_framed(view: &mut VisualTestContext, title: &str) {
    let bar = view.debug_bounds("window-title").expect("a title bar");
    let content = view.debug_bounds("window-content").unwrap();
    assert!(bar.bottom() <= content.top(), "{title}");
    view.update(|window, cx| {
        assert_eq!(window_frame::title(window, cx).as_ref(), title);
        assert_eq!(content.size, window_frame::content_size(window), "{title}");
        assert!(content.bottom() <= window.viewport_size().height, "{title}");
    });
}

fn requested_size(window: &gpui::Window) -> gpui::Size<gpui::Pixels> {
    window.window_bounds().get_bounds().size
}

/// What Blue's frame adds around the content of a window that is not tiled.
fn frame(window: &gpui::Window) -> gpui::Size<gpui::Pixels> {
    let pad = window_paddings(window);
    let bar = gpui::rems(34. / 16.).to_pixels(window.rem_size());
    size(
        pad.left + pad.right + px(2.),
        pad.top + pad.bottom + px(2.) + bar,
    )
}

fn zoom(view: &mut VisualTestContext, action: impl gpui::Action) {
    view.dispatch_action(action);
    view.run_until_parked();
}

#[gpui::test]
fn an_effect_window_is_resized_only_for_its_own_size_or_frame(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_score(cx, STUDY, true);
    let target = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected project");
        };
        let mixer = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .mixer_snapshot();
        mixer.channels.last().unwrap().pre[0].id.clone()
    });
    main.update(|w, cx| shell.update(cx, |s, cx| s.open_effect(&target, w, cx)));
    main.run_until_parked();
    let handle = cx.read(|cx| shell.read(cx).effect_handle(&target).unwrap());
    let mut effect = decorate(cx, handle);
    let redraw = |view: &mut VisualTestContext| {
        view.update(|window, _| window.refresh());
        view.run_until_parked();
    };
    let tile = |view: &mut VisualTestContext, tiling| {
        view.simulate_window_decorations_change(handle, Decorations::Client { tiling });
        redraw(view);
    };

    // A size set by hand stays, at any height and zoom.
    // The frame's height is fractional at 90% zoom, so the sizes cross several
    // powers of two, where a subtraction from the window would round apart.
    zoom(&mut effect, crate::zoom::ZoomOut);
    for height in [150., 270., 520., 1030., 301., 333.] {
        let by_hand = size(px(400.), px(height));
        effect.simulate_resize(by_hand);
        redraw(&mut effect);
        effect.update(|window, _| assert_eq!(requested_size(window), by_hand, "{height}"));
    }

    // Tiled and maximized windows are left alone, also when the effect's size
    // changes. The new size is applied once the window is restored.
    let by_hand = size(px(400.), px(333.));
    for tiling in [
        Tiling {
            left: true,
            ..Tiling::default()
        },
        Tiling::tiled(),
    ] {
        tile(&mut effect, tiling);
        effect.update(|window, _| assert_eq!(requested_size(window), by_hand));
        tile(&mut effect, Tiling::default());
        effect.update(|window, _| assert_eq!(requested_size(window), by_hand));
    }
    tile(&mut effect, Tiling::tiled());
    zoom(&mut effect, crate::zoom::ActualSize);
    redraw(&mut effect);
    effect.update(|window, _| assert_eq!(requested_size(window), by_hand));
    tile(&mut effect, Tiling::default());
    effect.update(|window, _| assert_ne!(requested_size(window), by_hand));
}

fn float(shell: &Entity<Workbench>, view: &mut VisualTestContext) -> AnyWindowHandle {
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    let id = view.update(|_, cx| {
        shell
            .read(cx)
            .pane_for(PanelKey::ScoreEditor, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    view.update(|w, cx| shell.update(cx, |s, cx| s.float_panels(id, false, w, cx)));
    view.run_until_parked();
    view.update(|_, cx| shell.read(cx).frames.host(id).unwrap().0)
}

#[gpui::test]
fn every_window_without_desktop_frames_has_one_title_bar(cx: &mut TestAppContext) {
    let (_dir, shell, mut main) = open_score(cx, STUDY, true);
    assert!(main.debug_bounds("window-title").is_none());
    let mut main = decorate(cx, main.window_handle());
    assert_framed(&mut main, "score.blue  —  Blue");
    // Docks are sized for the space below the title bar.
    main.update(|window, cx| {
        let measured = shell.read(cx).geometry.unwrap().0;
        assert_eq!(measured, window_frame::content_size(window));
    });

    let floated = float(&shell, &mut main);
    assert_framed(&mut decorate(cx, floated), "Score Object Editor");

    let target = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected project");
        };
        let mixer = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .mixer_snapshot();
        mixer.channels.last().unwrap().pre[0].id.clone()
    });
    main.update(|w, cx| shell.update(cx, |s, cx| s.open_effect(&target, w, cx)));
    main.run_until_parked();
    let (effect, name) = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        let document = project.read(cx).history().unwrap().document();
        (
            shell.read(cx).effect_handle(&target).unwrap(),
            document.effect_snapshot(&target).unwrap().name,
        )
    });
    // With desktop frames the window is the interface alone.
    let surface = VisualTestContext::from_window(effect, cx)
        .debug_bounds("bsb-performance")
        .unwrap()
        .size;
    let mut effect = decorate(cx, effect);
    assert_framed(&mut effect, &format!("{name} - Interface"));
    // The window grows by the frame, so the interface keeps its size. The test
    // platform records the new size without redrawing at it.
    effect.update(|window, _| assert_eq!(requested_size(window), surface + frame(window)));

    for (open, title) in [
        (crate::settings::show as fn(&mut gpui::App), "Settings"),
        (crate::about::show, "About Blue"),
    ] {
        let before = cx.windows();
        cx.update(open);
        cx.run_until_parked();
        let handle = cx
            .windows()
            .into_iter()
            .find(|handle| !before.contains(handle))
            .unwrap();
        let mut view = decorate(cx, handle);
        assert_framed(&mut view, title);
        view.update(window_frame::press_close);
        view.run_until_parked();
        assert_eq!(cx.windows().len(), before.len(), "{title} stayed open");
    }

    // The close buttons of a floated panel and an effect close only those.
    let count = cx.windows().len();
    effect.update(window_frame::press_close);
    cx.run_until_parked();
    VisualTestContext::from_window(floated, cx).update(window_frame::press_close);
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), count - 2);
    cx.read(|cx| assert!(shell.read(cx).effect_handle(&target).is_none()));
}

#[gpui::test]
fn the_welcome_window_has_a_title_bar(cx: &mut TestAppContext) {
    init(cx);
    let handle = cx.open_window(size(px(1200.), px(800.)), |window, cx| {
        let view = cx.new(|cx| crate::welcome::Welcome::new(window, cx));
        Root::new(crate::document_content(view, cx), window, cx)
    });
    let mut view = decorate(cx, handle.into());
    assert_framed(&mut view, "Blue");
    view.update(window_frame::press_close);
    view.run_until_parked();
    assert!(cx.windows().is_empty());
}

#[gpui::test]
fn closing_from_the_title_bar_asks_about_unsaved_work(cx: &mut TestAppContext) {
    let (_dir, shell, main) = open_score(cx, STUDY, true);
    let mut main = decorate(cx, main.window_handle());
    main.update(|window, cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        let score = project.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |editor, cx| editor.set_value("i1 0 1 610", window, cx));
    });
    main.run_until_parked();
    main.update(window_frame::press_close);
    main.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    main.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
}

#[gpui::test]
fn a_floated_panel_has_no_menu_bar_and_keeps_its_shortcuts(cx: &mut TestAppContext) {
    let (dir, shell, mut main) = open_score(cx, crate::test_support::TARGETS, true);
    let floated = float(&shell, &mut main);
    let mut child = decorate(cx, floated);
    assert!(child.debug_bounds("blue-file").is_none());
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            unreachable!()
        };
        project.clone()
    });
    child.update(|window, cx| {
        window.activate_window();
        let score = project.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |editor, cx| {
            editor.set_value("i1 0 2 831.12 0.2", window, cx);
            editor.focus(window, cx);
        });
    });
    child.run_until_parked();
    let (command, undo) = if cfg!(target_os = "macos") {
        ("cmd-s", "cmd-z")
    } else {
        ("ctrl-s", "ctrl-z")
    };
    child.simulate_keystrokes(command);
    child.run_until_parked();
    let saved = || std::fs::read_to_string(dir.path().join("score.blue")).unwrap();
    assert!(saved().contains("831.12"));
    // A saved editor with no local steps cannot consume project history.
    child.update(|window, cx| {
        let score = project.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |editor, cx| editor.focus(window, cx));
    });
    child.run_until_parked();
    child.simulate_keystrokes(undo);
    child.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    child.update(|window, cx| window.blur(cx));
    child.run_until_parked();
    child.simulate_keystrokes(undo);
    child.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    child.update(|window, cx| {
        assert!(window.is_action_available(&crate::RenderStopProject, cx));
        assert!(window.dispatch_keystroke(gpui::Keystroke::parse("f9").unwrap(), cx));
    });
}
