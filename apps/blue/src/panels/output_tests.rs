use super::{Output, Player};
use gpui_kit::{self as gpui, AppContext, TestAppContext, VisualTestContext, point, px};

#[gpui::test]
fn output_follows_until_reading_or_selecting_and_rebases_when_full(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let player = cx.new(|_| Player::default());
    let (output, view) = cx.add_window_view(|_, cx| Output::new(&player, cx));
    view.update(|window, _| window.set_rem_size(px(crate::style::BASE_REM * 1.2)));
    let append = |bytes: &[u8], view: &mut VisualTestContext| {
        view.update(|_, cx| {
            player.update(cx, |player, cx| {
                player.append_test_output(bytes);
                cx.notify();
            })
        });
        view.run_until_parked();
        view.update(|window, cx| window.draw(cx).clear(cx));
    };
    let line = "0123456789abcde\n";
    let scroll = view.update(|_, cx| output.read(cx).scroll.clone());
    append(line.repeat(212).as_bytes(), view);
    let initial = scroll.max_offset().y;
    assert!(initial > px(0.));
    append(line.repeat(300).as_bytes(), view);
    let delta = scroll.max_offset().y - initial;
    let height = delta / 300.;
    assert_eq!(scroll.offset().y, -scroll.max_offset().y);
    scroll.set_offset(point(px(0.), -delta - px(100.)));
    append(line.repeat(1536).as_bytes(), view);
    assert_eq!(scroll.offset().y, -delta - px(100.));
    append(line.repeat(300).as_bytes(), view);
    assert_eq!(scroll.offset().y, -px(100.));
    scroll.set_offset(point(px(0.), -scroll.max_offset().y + height));
    append(line.as_bytes(), view);
    assert_eq!(scroll.offset().y, -scroll.max_offset().y);
    view.update(|window, cx| output.read(cx).focus.clone().focus(window, cx));
    let (select, copy, clear) = if cfg!(target_os = "macos") {
        ("cmd-a", "cmd-c", "cmd-l")
    } else {
        ("ctrl-a", "ctrl-c", "ctrl-l")
    };
    view.simulate_keystrokes(select);
    append(b"unexpected text\n", view);
    assert_eq!(scroll.offset().y, -scroll.max_offset().y + height);
    view.simulate_keystrokes(copy);
    view.update(|_, cx| {
        assert_eq!(
            cx.read_from_clipboard().unwrap().text().unwrap(),
            line.repeat(2047)
        )
    });
    view.simulate_keystrokes(clear);
    append(line.repeat(150).as_bytes(), view);
    assert_eq!(scroll.offset().y, -scroll.max_offset().y);
    view.update(|_, cx| {
        let output = output.read(cx);
        assert_eq!(output.messages.as_ref(), line.repeat(150));
        assert!(output.selected.is_none());
    });
}

#[gpui::test]
fn output_reveals_a_new_notice_and_can_return_to_it_after_scrolling(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let player = cx.new(|_| Player::default());
    let (output, view) = cx.add_window_view(|_, cx| Output::new(&player, cx));
    let scroll = view.update(|_, cx| output.read(cx).scroll.clone());
    player.update(view, |player, cx| {
        player.append_test_output("a line\n".repeat(150).as_bytes());
        cx.notify();
    });
    view.run_until_parked();
    view.update(|window, cx| window.draw(cx).clear(cx));
    assert!(scroll.max_offset().y > px(0.));
    assert_eq!(scroll.offset().y, -scroll.max_offset().y);
    player.update(view, |player, cx| player.report_input("Error".into(), cx));
    view.run_until_parked();
    view.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(scroll.offset().y, px(0.));
    scroll.set_offset(point(px(0.), -px(120.)));
    player.update(view, |player, cx| player.report_input("Warning".into(), cx));
    view.run_until_parked();
    view.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(scroll.offset().y, -px(120.));
    let button = view.debug_bounds("output-notice").unwrap();
    view.simulate_click(button.center(), Default::default());
    view.run_until_parked();
    view.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(scroll.offset().y, px(0.));
}

#[gpui::test]
fn output_can_scroll_to_the_end_of_a_long_unwrapped_line(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let player = cx.new(|_| Player::default());
    let (output, view) = cx.add_window_view(|_, cx| Output::new(&player, cx));
    let scroll = view.update(|_, cx| output.read(cx).scroll.clone());
    player.update(view, |player, cx| {
        player.append_test_output(&[b'x'; 2000]);
        cx.notify();
    });
    view.run_until_parked();
    view.update(|window, cx| window.draw(cx).clear(cx));
    let width = scroll.max_offset().x;
    assert!(width > px(0.));
    scroll.set_offset(point(-width, px(0.)));
    view.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(scroll.offset().x, -width);
}

#[gpui::test]
fn output_selection_tracks_notice_identity_and_clear_is_local(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let player = cx.new(|_| Player::default());
    let reader = cx.new(|cx| Output::new(&player, cx));
    let other = cx.new(|cx| Output::new(&player, cx));
    player.update(cx, |player, cx| {
        player.append_test_output(b"old\xff");
        player.report_input("notice".into(), cx);
    });
    reader.update(cx, |output, cx| output.select_all(cx));
    other.update(cx, |output, cx| output.clear(cx));
    player.update(cx, |player, cx| {
        player.append_test_output(b"new");
        player.report_input("notice".into(), cx);
    });
    cx.read(|cx| {
        let output = reader.read(cx);
        let (_, range) = output.selected.as_ref().unwrap();
        assert_eq!(&output.messages[range.clone()], "old�");
        assert_eq!(other.read(cx).messages, "notice\n\nnew");
        assert_eq!(player.read(cx).messages(), "notice\n\nold�new");
    });
    player.update(cx, |player, cx| {
        player.append_test_output(&vec![b'x'; 32 * 1024]);
        cx.notify();
    });
    cx.read(|cx| assert!(reader.read(cx).selected.is_none()));
}

#[gpui::test]
fn output_selection_keeps_the_prefix_before_a_split_scalar(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let player = cx.new(|_| Player::default());
    let reader = cx.new(|cx| Output::new(&player, cx));
    let append = |bytes: &[u8], cx: &mut TestAppContext| {
        player.update(cx, |player, cx| {
            player.append_test_output(bytes);
            cx.notify();
        });
    };
    append(b"old\xff\xe2", cx);
    reader.update(cx, |output, cx| output.select_all(cx));
    append(b"\x82", cx);
    append(b"\xac new", cx);
    reader.update(cx, |output, cx| {
        assert_eq!(output.messages, "old�€ new");
        output.copy(cx);
        assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), "old�");
        assert!(output.selected.is_some());
    });
}

use super::Stream;
use gpui_kit::{Entity, Modifiers, MouseButton::Left, component::input};

fn drag(
    view: &mut VisualTestContext,
    output: &Entity<Output>,
    stream: Stream,
    from: usize,
    to: usize,
) {
    let (start, finish) = view.update(|window, cx| {
        window.draw(cx).clear(cx);
        let point = |byte| output.read(cx).text_point(stream, byte).unwrap();
        (point(from), point(to))
    });
    let modifiers = Modifiers::default();
    view.simulate_mouse_down(start, Left, modifiers);
    view.simulate_mouse_move(finish, Left, modifiers);
    view.simulate_mouse_up(finish, Left, modifiers);
    view.run_until_parked();
}

fn copy(view: &mut VisualTestContext) -> String {
    view.dispatch_action(input::Copy);
    view.run_until_parked();
    view.update(|_, cx| cx.read_from_clipboard().unwrap().text().unwrap())
}

#[gpui::test]
fn output_selects_each_stream_and_copies_only_the_active_range(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let player = cx.new(|_| Player::default());
    let (output, view) = cx.add_window_view(|_, cx| Output::new(&player, cx));
    view.update(|_, cx| {
        output.update(cx, |out, cx| {
            out.message = "Project warning".into();
            out.diagnostics = vec!["Compiler problem".into()];
            out.syntax = Some(("Syntax problem".into(), gpui::rgb(0xffffff)));
            out.project.text = "Migrated object".into();
            cx.notify();
        })
    });
    view.run_until_parked();
    for (stream, start, end, expected) in [
        (Stream::Status, 0, 4, "blue"),
        (Stream::Message, 7, 0, "Project"),
        (Stream::Diagnostic(0), 0, 8, "Compiler"),
        (Stream::Syntax, 0, 6, "Syntax"),
    ] {
        drag(view, &output, stream, start, end);
        view.update(|window, cx| {
            window.draw(cx).clear(cx);
            let fill = gpui::rgb(crate::style::palette::TEXT_SELECTION).into();
            assert!(
                window
                    .painted_quads()
                    .iter()
                    .any(|quad| quad.background.as_solid() == Some(fill))
            );
        });
        assert_eq!(copy(view), expected);
    }
    view.update(|_, cx| output.update(cx, |out, cx| out.show_project_messages(true, cx)));
    view.run_until_parked();
    drag(view, &output, Stream::Project, 0, 8);
    assert_eq!(copy(view), "Migrated");
    view.dispatch_action(input::SelectAll);
    assert_eq!(copy(view), "Migrated object");
}

#[gpui::test]
fn output_selects_words_and_scrolled_unicode_across_lines(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let player = cx.new(|_| Player::default());
    let (output, view) = cx.add_window_view(|_, cx| Output::new(&player, cx));
    let prefix = "a".repeat(400);
    let text = format!("{prefix} αβγ_42 now\n{prefix} signal end");
    view.update(|_, cx| {
        player.update(cx, |p, cx| {
            p.append_test_output(text.as_bytes());
            cx.notify();
        })
    });
    view.run_until_parked();
    view.update(|window, cx| {
        window.draw(cx).clear(cx);
        let scroll = &output.read(cx).scroll;
        assert!(scroll.max_offset().x > px(0.));
        scroll.set_offset(point(-scroll.max_offset().x, px(0.)));
        window.draw(cx).clear(cx);
    });
    let start = text.find('α').unwrap();
    let end = text.find(" end").unwrap();
    drag(view, &output, Stream::Engine, end, start);
    assert_eq!(copy(view), &text[start..end]);
    let position = view.update(|_, cx| output.read(cx).message_point(start + 2).unwrap());
    view.simulate_event(gpui::MouseDownEvent {
        position,
        button: Left,
        click_count: 2,
        modifiers: Modifiers::default(),
        first_mouse: false,
    });
    view.simulate_event(gpui::MouseUpEvent {
        position,
        button: Left,
        click_count: 2,
        modifiers: Modifiers::default(),
    });
    view.run_until_parked();
    assert_eq!(copy(view), "αβγ_42");
}

#[gpui::test]
fn output_partial_selection_trims_only_evicted_bytes(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let player = cx.new(|_| Player::default());
    let output = cx.new(|cx| Output::new(&player, cx));
    let append = |cx: &mut TestAppContext, bytes: &[u8]| {
        player.update(cx, |p, cx| {
            p.append_test_output(bytes);
            cx.notify();
        })
    };
    let text = "0123456789abcdef".repeat(2048);
    append(cx, text.as_bytes());
    output.update(cx, |out, _| out.selected = Some((Stream::Engine, 3..11)));
    for (bytes, expected) in [(2, "3456789a"), (4, "6789a")] {
        append(cx, &vec![b'x'; bytes]);
        output.update(cx, |out, cx| {
            out.copy(cx);
            assert_eq!(cx.read_from_clipboard().unwrap().text().unwrap(), expected);
        });
    }
    append(cx, b"56789a");
    cx.read(|cx| assert!(output.read(cx).selected.is_none()));
}

#[gpui::test]
fn output_rebases_a_press_before_first_motion_even_for_identical_rows(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let player = cx.new(|_| Player::default());
    let (output, view) = cx.add_window_view(|_, cx| Output::new(&player, cx));
    let row = "0123456789abcde\n";
    let append = |view: &mut VisualTestContext, n: usize| {
        view.update(|_, cx| {
            player.update(cx, |p, cx| {
                p.append_test_output(row.repeat(n).as_bytes());
                cx.notify();
            })
        });
        view.run_until_parked();
        view.update(|window, cx| window.draw(cx).clear(cx));
    };
    append(view, 2048);
    let at = |view: &mut VisualTestContext, offset| {
        view.update(|_, cx| output.read(cx).message_point(offset).unwrap())
    };
    let start = at(view, 2045 * 16 + 3);
    view.simulate_mouse_down(start, Left, Modifiers::default());
    append(view, 1);
    let finish = at(view, 2044 * 16 + 8);
    view.simulate_mouse_move(finish, Left, Modifiers::default());
    view.simulate_mouse_up(finish, Left, Modifiers::default());
    assert_eq!(copy(view), "34567");
    let position = at(view, 2044 * 16 + 3);
    view.simulate_event(gpui::MouseDownEvent {
        position,
        button: Left,
        modifiers: Modifiers::default(),
        click_count: 2,
        first_mouse: false,
    });
    append(view, 1);
    let finish = at(view, 2042 * 16 + 11);
    view.simulate_mouse_move(finish, Left, Modifiers::default());
    view.simulate_mouse_up(finish, Left, Modifiers::default());
    assert_eq!(copy(view), "bcde\n0123456789abcde");
}

#[gpui::test]
fn output_release_without_motion_and_interrupted_presses(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let player = cx.new(|_| Player::default());
    let (output, view) = cx.add_window_view(|_, cx| Output::new(&player, cx));
    view.update(|window, cx| {
        window.activate_window();
        player.update(cx, |p, cx| {
            p.append_test_output(b"one two three");
            cx.notify();
        });
    });
    view.run_until_parked();
    let at = |view: &mut VisualTestContext, byte| {
        view.update(|window, cx| {
            window.draw(cx).clear(cx);
            output.read(cx).message_point(byte).unwrap()
        })
    };
    let start = at(view, 4);
    let finish = at(view, 7);
    let mods = Modifiers::default();
    view.simulate_mouse_down(start, Left, mods);
    view.simulate_mouse_up(finish, Left, mods);
    assert_eq!(copy(view), "two");
    for deactivate in [false, true] {
        view.simulate_mouse_down(start, Left, mods);
        view.run_until_parked();
        view.update(|_, cx| assert!(output.read(cx).drag.is_some()));
        if deactivate {
            view.deactivate_window();
        } else {
            view.update(|window, cx| window.blur(cx));
        }
        view.run_until_parked();
        view.update(|window, cx| {
            assert!(output.read(cx).drag.is_none());
            window.activate_window();
            output.read(cx).focus.clone().focus(window, cx);
            player.update(cx, |p, cx| {
                p.append_test_output(b"\nfresh");
                cx.notify();
            });
        });
        view.run_until_parked();
        view.simulate_mouse_move(finish, Left, mods);
        view.simulate_mouse_up(finish, Left, mods);
        view.update(|_, cx| assert!(output.read(cx).selected.is_none()));
    }
}

#[gpui::test]
fn output_clips_status_selection_to_the_visible_word_prefix(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let player = cx.new(|_| Player::default());
    let (output, view) = cx.add_window_view(|_, cx| Output::new(&player, cx));
    view.simulate_resize(gpui::size(px(340.), px(190.)));
    view.update(|_, cx| {
        output.update(cx, |out, cx| {
            out.heading = format!("{}hidden", "visible".repeat(50)).into();
            cx.notify();
        })
    });
    view.run_until_parked();
    let (start, end) = view.update(|window, cx| {
        window.draw(cx).clear(cx);
        let out = output.read(cx);
        (
            out.text_point(Stream::Status, 0).unwrap(),
            out.text_point(Stream::Status, 100).unwrap(),
        )
    });
    let modifiers = Modifiers::default();
    view.simulate_mouse_down(start, Left, modifiers);
    view.simulate_mouse_up(end, Left, modifiers);
    let prefix = copy(view);
    assert!(
        prefix.starts_with("visible") && prefix.len() < 100,
        "{prefix:?}"
    );
    view.simulate_event(gpui::MouseDownEvent {
        position: start,
        button: Left,
        click_count: 2,
        modifiers,
        first_mouse: false,
    });
    view.simulate_mouse_up(start, Left, modifiers);
    assert_eq!(copy(view), prefix);
}

#[gpui::test]
fn output_stationary_release_keeps_the_original_tail_and_reading_position(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let player = cx.new(|_| Player::default());
    let (output, view) = cx.add_window_view(|_, cx| Output::new(&player, cx));
    let append = |view: &mut VisualTestContext, bytes: &[u8]| {
        view.update(|_, cx| {
            player.update(cx, |p, cx| {
                p.append_test_output(bytes);
                cx.notify();
            })
        });
        view.run_until_parked();
        view.update(|window, cx| window.draw(cx).clear(cx));
    };
    for (prefix, appended) in [("", 10), ("short prefix\n", 5), ("short prefix\n", 23)] {
        let text = format!("{prefix}{}0123456789", "x".repeat(32758 - prefix.len()));
        append(view, text.as_bytes());
        let scroll = view.update(|_, cx| output.read(cx).scroll.clone());
        scroll.set_offset(point(-scroll.max_offset().x, px(0.)));
        let (start, finish) = view.update(|window, cx| {
            window.draw(cx).clear(cx);
            let out = output.read(cx);
            (
                out.message_point(32758).unwrap(),
                out.message_point(32768).unwrap(),
            )
        });
        view.simulate_mouse_down(start, Left, Modifiers::default());
        view.simulate_mouse_move(finish, Left, Modifiers::default());
        append(view, &b"abcdefghijklmnopqrstuvw"[..appended]);
        let retained =
            view.update(|_, cx| output.read(cx).message_point(32758 - appended).unwrap());
        assert!(
            (start.x - retained.x).abs() < px(1.),
            "{start:?} {retained:?}"
        );
        view.simulate_mouse_up(finish, Left, Modifiers::default());
        assert_eq!(copy(view), "0123456789");
        view.update(|_, cx| output.update(cx, |out, cx| out.clear(cx)));
        view.run_until_parked();
    }
}
