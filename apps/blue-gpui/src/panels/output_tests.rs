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
