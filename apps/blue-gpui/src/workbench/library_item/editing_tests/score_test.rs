mod blur;
use super::{Item, click, fixture_content, float_item, sqlite_content};
use crate::test_support;
use blue_data::project::{ResourceFieldKey as Key, ResourceKind};
use blue_host::libraries::{Client, LibraryType, Profile};
use gpui_kit::{
    self as gpui, Entity, EntityInputHandler, TestAppContext,
    component::{WindowExt, input::InputEvent},
};
use std::sync::{Arc, atomic::Ordering};

const XML: &str = r#"<soundObject type="blue.soundObject.GenericScore"><name>Row</name>
    <startTime>8</startTime><subjectiveDuration>4</subjectiveDuration>
    <score>i1 0 1 440 0.2</score></soundObject>"#;

fn result(item: &Entity<Item>, cx: &gpui::App) -> String {
    let shell = item.read(cx).owner.upgrade().unwrap();
    let editor = shell
        .read(cx)
        .score_panel()
        .unwrap()
        .score_test
        .editor
        .borrow()
        .as_ref()
        .unwrap()
        .upgrade()
        .unwrap();
    editor.read(cx).value().to_string()
}

#[gpui::test]
fn library_score_test_uses_pending_text_and_duration_without_publication(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut client, _) = Client::open(&profile, Arc::default()).unwrap();
    let kind = LibraryType::SoundObject;
    let root = client.get_root(kind).unwrap();
    let node = client.create_item(kind, &root.id, "Row", XML).unwrap();
    let before = client.get_snapshot().unwrap();
    let original = client.get_item_payload(&node.id).unwrap().payload_xml;
    let (item, playback) = view.update(|window, cx| {
        let owner = shell.read(cx);
        let panels = owner.library_panels().unwrap();
        let item = panels.item.clone();
        let user = panels.user.clone();
        let player = owner.player.clone();
        user.update(cx, |panel, _| panel.use_disposable(profile));
        let playback = player.update(cx, |player, _| player.watch_edits());
        shell.update(cx, |owner, cx| {
            assert!(owner.present_item(sqlite_content(&mut client, &node.id), window, cx));
        });
        (item, playback)
    });
    view.run_until_parked();
    let state = |cx: &gpui::App| {
        item.read(cx)
            .project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .history_state()
    };
    let history = cx.read(state);
    let text = "i1 0 2 777 0.2";
    let (code, duration) = view.update(|window, cx| {
        let draft = item.read(cx).draft.as_ref().unwrap();
        let code = draft.visible_text().unwrap().clone();
        let duration = draft
            .short
            .iter()
            .find(|(key, _)| *key == Key::SoundDuration)
            .unwrap()
            .1
            .clone();
        duration.update(cx, |field, cx| field.set_value("2", window, cx));
        code.update(cx, |field, cx| {
            field.set_value(text, window, cx);
            field.focus(window, cx);
        });
        (code, duration)
    });
    view.run_until_parked();
    click(&mut view, "library-score-test");
    assert!(view.debug_bounds("generated-score-preview").is_some());
    cx.read(|cx| assert_eq!(result(&item, cx), "i1\t0.0\t2\t777\t0.2"));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        assert_eq!(
            window.focused(cx),
            Some(gpui::Focusable::focus_handle(&code, cx))
        );
    });
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-t"
    } else {
        "ctrl-t"
    });
    view.run_until_parked();
    assert!(view.debug_bounds("generated-score-preview").is_some());
    cx.read(|cx| assert_eq!(result(&item, cx), "i1\t0.0\t2\t777\t0.2"));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.update(|window, cx| {
        duration.update(cx, |field, cx| field.set_value("invalid", window, cx));
    });
    view.run_until_parked();
    click(&mut view, "library-score-test");
    cx.read(|cx| assert!(result(&item, cx).to_lowercase().contains("duration")));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        assert_eq!(history, state(cx));
        assert!(item.read(cx).dirty(cx));
        assert_eq!(code.read(cx).value().as_ref(), text);
        assert_eq!(duration.read(cx).value().as_ref(), "invalid");
        assert!(!item.read(cx).busy);
    });
    assert!(!playback.load(Ordering::Acquire));
    assert_eq!(client.get_snapshot().unwrap(), before);
    assert_eq!(client.get_node(&node.id).unwrap(), node);
    assert_eq!(
        client.get_item_payload(&node.id).unwrap().payload_xml,
        original
    );
}

#[gpui::test]
fn library_score_test_retires_on_cancel_edit_tab_change_and_same_name_switch(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let phrase = |id: &str| {
        let mut node = super::super::tests::user_node();
        node.id = id.to_owned();
        node.library_type = LibraryType::SoundObject;
        fixture_content(node, ResourceKind::SoundObject, XML)
    };
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            assert!(owner.present_item(phrase("first"), window, cx))
        });
    });
    view.run_until_parked();
    let item = cx.read(|cx| shell.read(cx).library_panels().unwrap().item.clone());
    let start = |window: &mut gpui::Window, cx: &mut gpui::App| {
        item.update(cx, |item, cx| {
            item.start_library_test(item.request, window, cx);
            item.score_test.ticket().unwrap()
        })
    };
    view.update(|window, cx| {
        start(window, cx);
        item.update(cx, |item, cx| {
            let behavior = |item: &Item, cx: &gpui::App| {
                item.draft
                    .as_ref()
                    .unwrap()
                    .short_value(Key::SoundBehavior, cx)
                    .unwrap()
            };
            let first = behavior(item, cx);
            item.choose_sound_behavior(item.request, &first, window, cx);
            assert!(item.score_test.ticket().is_some());
            let alternate = if first == "Scale" { "Repeat" } else { "Scale" };
            item.choose_sound_behavior(item.request, alternate, window, cx);
            assert_eq!(behavior(item, cx), alternate);
            item.choose_sound_behavior(item.request, &first, window, cx);
            assert_eq!(behavior(item, cx), first);
            assert!(item.score_test.ticket().is_none());
        });
        let ticket = start(window, cx);
        item.update(cx, |item, cx| {
            assert!(item.cancel_library_ticket(&ticket, cx))
        });
        start(window, cx);
        item.update(cx, |item, cx| {
            assert!(!item.cancel_library_ticket(&ticket, cx))
        });
        let code = item
            .read(cx)
            .draft
            .as_ref()
            .unwrap()
            .visible_text()
            .unwrap()
            .clone();
        // Change followed by Undo can restore the identical string.
        code.update(cx, |_, cx| cx.emit(InputEvent::Change));
    });
    view.run_until_parked();
    view.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        start(window, cx);
        item.update(cx, |item, cx| {
            item.select_tab(1, window, cx);
            assert!(item.score_test.ticket().is_none());
            item.select_tab(0, window, cx);
        });
        start(window, cx);
        shell.update(cx, |owner, cx| {
            assert!(owner.present_item(phrase("second"), window, cx))
        });
    });
    view.run_until_parked();
    view.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        let code = item
            .read(cx)
            .draft
            .as_ref()
            .unwrap()
            .visible_text()
            .unwrap()
            .clone();
        code.update(cx, |field, cx| {
            field.focus(window, cx);
            field.replace_and_mark_text_in_range(None, "五", None, window, cx);
        });
        item.update(cx, |item, cx| {
            item.start_library_test(item.request, window, cx);
            assert!(item.draft.as_ref().unwrap().composing(cx));
            assert!(item.score_test.ticket().is_none());
        });
        code.update(cx, |field, cx| field.unmark_text(window, cx));
        start(window, cx);
        item.update(cx, |item, cx| item.clear(cx));
    });
    view.run_until_parked();
    view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
}

#[gpui::test]
fn library_score_test_remains_reachable_at_maximum_zoom(cx: &mut TestAppContext) {
    use gpui::{Modifiers, ScrollDelta, ScrollEvent, TouchPhase, point, px, size};
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    view.update(|window, _| window.activate_window());
    view.simulate_resize(size(px(900.), px(650.)));
    for _ in 0..20 {
        view.dispatch_action(crate::zoom::ZoomIn);
    }
    view.run_until_parked();
    assert_eq!(cx.read(crate::zoom::percent), 300);
    let mut node = super::super::tests::user_node();
    node.library_type = LibraryType::SoundObject;
    let phrase = fixture_content(node, ResourceKind::SoundObject, XML);
    view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            assert!(owner.present_item(phrase, window, cx))
        })
    });
    view.run_until_parked();
    let port = view.debug_bounds("library-editor-viewport").unwrap();
    let button = "library-score-test";
    for vertical in [true, false] {
        let at = view.debug_bounds(button).unwrap().center();
        if port.contains(&at) {
            break;
        }
        let delta = if vertical {
            point(px(0.), port.center().y - at.y)
        } else {
            point(port.center().x - at.x, px(0.))
        };
        view.simulate_mouse_move(port.center(), None, Modifiers::default());
        view.simulate_event(ScrollEvent {
            position: port.center(),
            delta: ScrollDelta::Pixels(delta),
            touch_phase: TouchPhase::Started,
            ..Default::default()
        });
        view.run_until_parked();
    }
    let rect = view.debug_bounds(button).unwrap();
    assert!(port.contains(&rect.center()), "{rect:?} outside {port:?}");
    click(&mut view, button);
    assert!(view.debug_bounds("generated-score-preview").is_some());
}

#[gpui::test]
fn library_score_test_checks_zoom_publication_and_detached_prompts(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let mut node = super::super::tests::user_node();
    node.library_type = LibraryType::SoundObject;
    let phrase = fixture_content(node, ResourceKind::SoundObject, XML);
    let (item, main) = view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            owner.show_panel(owner.score_panel().unwrap().id, window, cx);
            assert!(owner.present_item(phrase, window, cx));
            (
                owner.library_panels().unwrap().item.clone(),
                window.window_handle(),
            )
        })
    });
    view.run_until_parked();
    let start = |window: &mut gpui::Window, cx: &mut gpui::App| {
        item.update(cx, |item, cx| {
            item.start_library_test(item.request, window, cx);
            item.score_test.ticket().is_some()
        })
    };
    view.update(|window, cx| {
        item.update(cx, |item, _| item.busy = true);
        assert!(!start(window, cx));
        item.update(cx, |item, _| item.busy = false);
        assert!(start(window, cx));
        let owner = shell.read(cx);
        let area = owner.area.clone();
        let (_, node) = crate::workbench::score_panel::visible_tab(
            area.read(cx),
            owner.score_panel().unwrap().id,
        )
        .unwrap();
        area.update(cx, |area, cx| area.set_zoomed_in(node, window, cx));
    });
    view.run_until_parked();
    view.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        assert!(item.read(cx).score_test.ticket().is_none());
        assert!(!start(window, cx));
        shell
            .read(cx)
            .area
            .clone()
            .update(cx, |area, cx| area.set_zoomed_out(window, cx));
    });
    view.run_until_parked();
    let mut detached = float_item(&shell, &mut view, cx);
    click(&mut detached, "library-score-test");
    assert!(detached.debug_bounds("generated-score-preview").is_some());
    detached.simulate_keystrokes("escape");
    detached.run_until_parked();
    let _answer = detached.update(|window, cx| {
        let draft = item.read(cx).draft.as_ref().unwrap();
        let duration = draft
            .short
            .iter()
            .find(|(field, _)| *field == Key::SoundDuration)
            .unwrap()
            .1
            .clone();
        duration.update(cx, |field, cx| field.set_value("invalid", window, cx));
        assert!(start(window, cx));
        cx.set_prompt_builder(gpui::fallback_prompt_renderer);
        main.update(cx, |_, owner, cx| {
            owner.prompt(
                gpui::PromptLevel::Warning,
                "Pending save",
                None,
                &["Cancel"],
                cx,
            )
        })
        .unwrap()
    });
    detached.run_until_parked();
    view.update(|window, _| assert!(window.has_active_prompt()));
    detached.update(|window, cx| {
        assert!(!window.has_active_dialog(cx));
        assert!(item.read(cx).score_test.ticket().is_none());
        assert!(!start(window, cx));
    });
}

#[gpui::test]
fn library_score_test_only_launches_the_latest_waiting_draft(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let mut node = super::super::tests::user_node();
    node.library_type = LibraryType::SoundObject;
    let phrase = fixture_content(node, ResourceKind::SoundObject, XML);
    let item = view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            assert!(owner.present_item(phrase, window, cx));
            owner.library_panels().unwrap().item.clone()
        })
    });
    view.run_until_parked();
    let code = cx.read(|cx| {
        item.read(cx)
            .draft
            .as_ref()
            .unwrap()
            .visible_text()
            .unwrap()
            .clone()
    });
    view.update(|window, cx| code.update(cx, |field, cx| field.focus(window, cx)));
    view.run_until_parked();

    // One foreground turn holds the first completion until all requests
    // have arrived. Changing time behavior retires the ticket synchronously.
    view.update(|window, cx| {
        item.update(cx, |item, cx| {
            item.start_library_test(item.request, window, cx);
            let stale = item.score_test.ticket().unwrap();
            for i in 0..32 {
                let current = item
                    .draft
                    .as_ref()
                    .unwrap()
                    .short_value(Key::SoundBehavior, cx)
                    .unwrap();
                let next = if current == "Scale" {
                    "Repeat"
                } else {
                    "Scale"
                };
                item.choose_sound_behavior(item.request, next, window, cx);
                assert!(item.score_test.ticket().is_none());
                code.update(cx, |field, cx| {
                    field.set_value(format!("i1 0 1 {} 0.2", 700 + i), window, cx)
                });
                item.start_library_test(item.request, window, cx);
                assert!(item.score_test.ticket().is_some());
                assert!(!item.cancel_library_ticket(&stale, cx));
                assert_eq!(item.score_test.launches, 1);
            }
        });
    });
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(item.read(cx).score_test.launches, 2);
        assert!(item.read(cx).score_test.ticket().is_none());
        assert!(result(&item, cx).contains("\t731\t"));
        assert!(item.read(cx).dirty(cx));
    });
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    view.update(|window, cx| {
        assert_eq!(
            window.focused(cx),
            Some(gpui::Focusable::focus_handle(&code, cx))
        );
    });

    // Each burst may launch only the first job. Retire its queued retry
    // by Cancel, a programmatic change without Change, then editor close.
    for round in 0..3 {
        view.update(|window, cx| {
            item.update(cx, |item, cx| {
                item.start_library_test(item.request, window, cx);
                let first = item.score_test.ticket().unwrap();
                assert!(item.cancel_library_ticket(&first, cx));
                item.start_library_test(item.request, window, cx);
                let waiting = item.score_test.ticket().unwrap();
                match round {
                    0 => assert!(item.cancel_library_ticket(&waiting, cx)),
                    1 => code.update(cx, |field, cx| {
                        field.set_value("i1 0 1 999 0.2", window, cx);
                    }),
                    _ => item.clear(cx),
                }
            });
        });
        view.run_until_parked();
        view.update(|window, cx| {
            assert_eq!(item.read(cx).score_test.launches, 3 + round);
            assert!(item.read(cx).score_test.ticket().is_none());
            assert!(!window.has_active_dialog(cx));
        });
    }
}

#[gpui::test]
fn library_score_test_releases_failed_generation_for_retry_and_item_handoff(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let phrase = |id: &str| {
        let mut node = super::super::tests::user_node();
        node.id = id.to_owned();
        node.library_type = LibraryType::SoundObject;
        fixture_content(node, ResourceKind::SoundObject, XML)
    };
    let item = view.update(|window, cx| {
        shell.update(cx, |owner, cx| {
            assert!(owner.present_item(phrase("first"), window, cx));
            owner.library_panels().unwrap().item.clone()
        })
    });
    view.run_until_parked();
    let fail = |window: &mut gpui::Window, cx: &mut gpui::App| {
        item.update(cx, |item, cx| {
            item.score_test.panic_next = true;
            item.start_library_test(item.request, window, cx);
            item.score_test.ticket().unwrap()
        })
    };
    view.update(|window, cx| {
        fail(window, cx);
    });
    view.run_until_parked();
    cx.read(|cx| {
        assert!(item.read(cx).score_test.ticket().is_none());
        assert!(result(&item, cx).contains("Try Test again"));
    });
    view.simulate_keystrokes("escape");
    view.run_until_parked();

    // Retry on the original item. Switch before its failure can reach
    // the foreground and test a different item with identical fields.
    view.update(|window, cx| {
        let old = fail(window, cx);
        shell.update(cx, |owner, cx| {
            assert!(owner.present_item(phrase("second"), window, cx))
        });
        item.update(cx, |item, cx| {
            item.start_library_test(item.request, window, cx);
            assert!(item.score_test.ticket().is_some());
            assert!(!item.cancel_library_ticket(&old, cx));
            assert_eq!(item.score_test.launches, 2);
        });
    });
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(item.read(cx).score_test.launches, 3);
        assert!(item.read(cx).score_test.ticket().is_none());
        assert_eq!(item.read(cx).library_test_source().unwrap().id, "second");
        assert!(result(&item, cx).contains("\t440\t"));
    });
}
