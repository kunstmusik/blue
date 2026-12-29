use super::{FileManager, FileTarget, Key};
use gpui_kit::{self as gpui, AppContext, TestAppContext, VisualTestContext, px, size};
use std::{cell::RefCell, fs, rc::Rc};

#[gpui::test]
fn file_drag_is_styled_without_a_document_ancestor(cx: &mut TestAppContext) {
    use crate::style::{TextRole, palette, probe::Probe};
    crate::test_support::init(cx);
    let probe = Probe::start();
    let (_, view) = cx.add_window_view(|_, _| super::FileDragPreview("Example.wav".into()));
    view.update(|window, cx| window.draw(cx).clear(cx));
    probe.assert_label(
        "drag-preview",
        TextRole::Body,
        gpui::rgb(palette::FOREGROUND).into(),
    );
}

#[gpui::test]
fn lazy_navigation_preserves_prior_expansion_and_routes_selected_files(cx: &mut TestAppContext) {
    cx.update(gpui_kit::component::init);
    let home = tempfile::tempdir().unwrap();
    let samples = home.path().join("Samples");
    fs::create_dir(&samples).unwrap();
    for name in ["a.WAV", "b.SF2", "c.txt"] {
        fs::write(samples.join(name), b"fixture").unwrap();
    }
    let received = Rc::new(RefCell::new(Vec::new()));
    let mut panel = None;
    let handle = cx.open_window(size(px(550.), px(220.)), |window, cx| {
        let received = received.clone();
        let view = cx.new(|cx| {
            FileManager::with_paths(
                None,
                Some(home.path().to_path_buf()),
                move |target, path, _, _| {
                    received.borrow_mut().push((target, path));
                },
                cx,
            )
        });
        panel = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let panel = panel.unwrap();
    let mut view = VisualTestContext::from_window(handle.into(), cx);
    view.run_until_parked();
    view.update(|window, cx| {
        panel.update(cx, |panel, cx| {
            assert!(panel.listings.is_empty());
            let home = panel
                .roots
                .iter()
                .find(|root| root.kind == blue_host::file_manager::RootKind::Home)
                .unwrap();
            let key = Key::root(&home.entry.path);
            panel.select(key);
            window.focus(&panel.focus, cx);
        });
    });
    view.simulate_keystrokes("right");
    view.run_until_parked();
    assert!(view.debug_bounds("file-manager-row-Samples").is_some());
    view.simulate_keystrokes("down enter");
    view.run_until_parked();
    view.update(|_, cx| {
        let browser = panel.read(cx);
        assert_eq!(browser.levels.len(), 3);
        assert_eq!(browser.level().folder.as_ref().unwrap().key.path, samples);
    });
    for keys in ["home down enter", "down enter", "down enter"] {
        view.simulate_keystrokes(keys);
        view.run_until_parked();
    }
    assert_eq!(
        *received.borrow(),
        [
            (
                FileTarget::Audio,
                samples.join("a.WAV").canonicalize().unwrap()
            ),
            (
                FileTarget::SoundFont,
                samples.join("b.SF2").canonicalize().unwrap()
            ),
        ]
    );
    view.simulate_keystrokes("backspace backspace");
    view.run_until_parked();
    view.update(|_, cx| {
        let browser = panel.read(cx);
        assert_eq!(browser.levels.len(), 1);
        assert!(browser.level().expanded.contains(&Key::root(home.path())));
        assert!(browser.selected().is_some());
    });
}

#[gpui::test]
fn collapsed_listing_and_changed_selection_drop_late_completions(cx: &mut TestAppContext) {
    cx.update(gpui_kit::component::init);
    let home = tempfile::tempdir().unwrap();
    let sound = home.path().join("bank.sf2");
    fs::write(&sound, b"fixture").unwrap();
    let mut panel = None;
    let handle = cx.open_window(size(px(550.), px(220.)), |window, cx| {
        let view = cx.new(|cx| {
            FileManager::with_paths(
                None,
                Some(home.path().to_path_buf()),
                |_, _, _, _| {
                    panic!("stale request opened a tool");
                },
                cx,
            )
        });
        panel = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let panel = panel.unwrap();
    let mut view = VisualTestContext::from_window(handle.into(), cx);
    view.run_until_parked();
    let key = Key::root(home.path());
    view.update(|_, cx| {
        panel.update(cx, |panel, cx| {
            panel.toggle(&key, cx);
            assert!(panel.running.as_ref().is_some_and(|run| run.listing));
            panel.toggle(&key, cx);
        });
    });
    view.run_until_parked();
    view.update(|_, cx| {
        panel.update(cx, |panel, cx| {
            assert!(!panel.listings.contains_key(&key));
            panel.toggle(&key, cx);
        });
    });
    view.run_until_parked();
    view.update(|window, cx| {
        panel.update(cx, |panel, cx| {
            window.focus(&panel.focus, cx);
            let file = panel
                .tree
                .rows
                .iter()
                .find(|row| row.folder.key.path == sound)
                .unwrap()
                .folder
                .key
                .clone();
            panel.select(file.clone());
            panel.activate(&file, window, cx);
            assert!(panel.open_pending);
            panel.select(key);
        });
    });
    view.run_until_parked();
    view.update(|_, cx| {
        assert!(!panel.read(cx).open_pending);
    });
}

#[cfg(unix)]
#[gpui::test]
fn latest_file_activation_uses_validated_target_and_close_discards_the_queue(
    cx: &mut TestAppContext,
) {
    use std::os::unix::fs::symlink;

    cx.update(gpui_kit::component::init);
    let home = tempfile::tempdir().unwrap();
    let first = home.path().join("first.sf2");
    let second = home.path().join("second.sf2");
    let alias = home.path().join("alias.sf2");
    fs::write(&first, b"first").unwrap();
    fs::write(&second, b"second").unwrap();
    symlink(&second, &alias).unwrap();
    let received = Rc::new(RefCell::new(Vec::new()));
    let mut panel = None;
    let handle = cx.open_window(size(px(550.), px(220.)), |window, cx| {
        let received = received.clone();
        let view = cx.new(|cx| {
            FileManager::with_paths(
                None,
                Some(home.path().to_path_buf()),
                move |target, path, _, _| received.borrow_mut().push((target, path)),
                cx,
            )
        });
        panel = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    let panel = panel.unwrap();
    let mut view = VisualTestContext::from_window(handle.into(), cx);
    view.run_until_parked();
    view.update(|_, cx| {
        panel.update(cx, |panel, cx| panel.toggle(&Key::root(home.path()), cx));
    });
    view.run_until_parked();
    for close_immediately in [false, true] {
        view.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                window.focus(&panel.focus, cx);
                for path in [&first, &alias] {
                    let key = panel
                        .tree
                        .rows
                        .iter()
                        .find(|row| &row.folder.key.path == path)
                        .unwrap()
                        .folder
                        .key
                        .clone();
                    panel.select(key.clone());
                    panel.activate(&key, window, cx);
                }
                assert!(panel.open_pending);
                assert!(!panel.open_current);
                assert_eq!(panel.queued_open.as_ref().unwrap().folder.entry.path, alias);
                if close_immediately {
                    panel.reset_activations();
                }
            });
        });
        view.run_until_parked();
        assert_eq!(
            *received.borrow(),
            [(FileTarget::SoundFont, second.canonicalize().unwrap())]
        );
        view.update(|_, cx| {
            assert!(!panel.read(cx).open_pending);
            assert!(panel.read(cx).queued_open.is_none());
        });
    }
}

#[gpui::test]
fn soundfont_row_drag_reaches_viewer(cx: &mut TestAppContext) {
    use crate::workbench::soundfont_viewer::{
        SoundFontViewer,
        tests::{check_piano, metadata_file},
    };
    use gpui_kit::{
        Context, Entity, IntoElement, Modifiers, MouseButton, Render, Window, div, prelude::*,
    };
    struct Panels(Entity<FileManager>, Entity<SoundFontViewer>);
    impl Render for Panels {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .flex()
                .child(div().w(px(450.)).child(self.0.clone()))
                .child(div().w(px(450.)).child(self.1.clone()))
        }
    }
    cx.update(gpui_kit::component::init);
    let home = tempfile::tempdir().unwrap();
    let bank = metadata_file(home.path(), "bank.sf2");
    let mut browser = None;
    let mut inspector = None;
    let handle = cx.open_window(size(px(900.), px(500.)), |window, cx| {
        let panel = cx.new(|cx| {
            FileManager::with_paths(None, Some(home.path().to_path_buf()), |_, _, _, _| {}, cx)
        });
        let viewer = cx.new(SoundFontViewer::new);
        browser = Some(panel.clone());
        inspector = Some(viewer.clone());
        let layout = cx.new(|_| Panels(panel, viewer));
        gpui_kit::component::Root::new(layout, window, cx)
    });
    let browser = browser.unwrap();
    let inspector = inspector.unwrap();
    let mut view = VisualTestContext::from_window(handle.into(), cx);
    view.run_until_parked();
    view.update(|window, cx| {
        browser.update(cx, |panel, cx| {
            let root = panel
                .roots
                .iter()
                .find(|root| root.kind == blue_host::file_manager::RootKind::Home)
                .unwrap();
            panel.select(Key::root(&root.entry.path));
            window.focus(&panel.focus, cx);
        })
    });
    view.simulate_keystrokes("right");
    view.run_until_parked();
    let from = view
        .debug_bounds("file-manager-row-bank.sf2")
        .unwrap()
        .center();
    let to = view.debug_bounds("soundfont-drop-target").unwrap().center();
    view.simulate_mouse_move(from, None, Modifiers::default());
    view.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
    view.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
    view.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(
            inspector.read(cx).requested_path(),
            Some(&bank.canonicalize().unwrap())
        );
        check_piano(inspector.read(cx));
    });
}
