use super::{OptionsState, WindowExt, open_options};
use crate::test_support;
use gpui_kit::{self as gpui, ClipboardItem, Modifiers, TestAppContext, VisualTestContext};
use std::fs;

fn click(view: &mut VisualTestContext, id: &'static str) {
    let bounds = view.debug_bounds(id).expect("expected dialog button");
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn stale_save_keeps_the_options_draft_and_cancel_leaves_disk_alone(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let path = dir.path().join(".csound7rc");
    let original = "\u{feff}-m0\t-d\r\n; 日本語\r\n";
    fs::write(&path, original).unwrap();
    let editor = view.update(|window, cx| open_options(Ok(path.clone()), window, cx).unwrap());
    view.run_until_parked();
    view.update(|window, cx| {
        shell.update(cx, |wb, cx| {
            assert!(!wb.should_close(window, cx));
        })
    });
    let draft = original.replace("-m0", "-m1");
    view.update(|window, cx| {
        let input = editor.read(cx).editor.clone();
        input.update(cx, |input, cx| {
            assert_eq!(input.value().as_ref(), original);
            input.set_value(draft.clone(), window, cx);
        });
    });

    fs::write(&path, "-m2").unwrap();
    click(&mut view, "save-csound-options");
    cx.read(|cx| {
        let editor = editor.read(cx);
        assert!(matches!(
            &editor.state,
            OptionsState::Ready { save_error: Some(error), .. } if error.contains("changed on disk")
        ));
        assert_eq!(editor.editor.read(cx).value().as_ref(), draft);
    });
    assert_eq!(fs::read_to_string(&path).unwrap(), "-m2");

    click(&mut view, "cancel-csound-options");
    view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    assert_eq!(fs::read_to_string(&path).unwrap(), "-m2");

    let editor = view.update(|window, cx| open_options(Ok(path.clone()), window, cx).unwrap());
    view.run_until_parked();
    view.update(|window, cx| {
        let input = editor.read(cx).editor.clone();
        input.update(cx, |input, cx| input.set_value(draft.clone(), window, cx));
    });
    click(&mut view, "save-csound-options");
    view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    assert_eq!(fs::read_to_string(path).unwrap(), draft);
}

#[gpui::test]
fn converter_copies_multiline_results_and_keeps_editable_drafts_when_reopened(
    cx: &mut TestAppContext,
) {
    const INPUT: &str = "\u{feff}f1 0 1024 10 1\rf 2 0 512 7 0 512 1\r\n";
    const OUTPUT: &str = "gi_\tftgen 0, 0, 1024, 10, 1\ngi_\tftgen 0, 0, 512, 7, 0, 512, 1\n";
    const MALFORMED: &str = "f 1 0 1024 10 1\nf 2 0 512";
    const EDITED: &str = "gi_sine\tftgen 0, 0, 1024, 10, 1";
    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    let shortcut = |keys| format!("{modifier}-{keys}");

    view.dispatch_action(crate::OpenFTableConverter);
    view.run_until_parked();
    let draft = cx.read(|cx| shell.read(cx).converter_draft.clone().unwrap());
    view.update(|window, cx| {
        draft.input.update(cx, |state, cx| state.focus(window, cx));
        cx.write_to_clipboard(ClipboardItem::new_string(INPUT.into()));
    });
    view.simulate_keystrokes(&shortcut("v"));
    view.run_until_parked();
    click(&mut view, "convert-ftgen");
    cx.read(|cx| assert_eq!(draft.output.read(cx).value().as_ref(), OUTPUT));

    view.update(|window, cx| draft.output.update(cx, |state, cx| state.focus(window, cx)));
    view.simulate_keystrokes(&format!("{} {}", shortcut("a"), shortcut("c")));
    view.run_until_parked();
    cx.read(|cx| {
        let copied = cx.read_from_clipboard().unwrap().text();
        assert_eq!(copied.as_deref(), Some(OUTPUT));
    });

    view.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(EDITED.into())));
    view.simulate_keystrokes(&shortcut("v"));
    view.run_until_parked();
    view.update(|window, cx| {
        draft.input.update(cx, |state, cx| state.focus(window, cx));
        cx.write_to_clipboard(ClipboardItem::new_string(MALFORMED.into()));
    });
    view.simulate_keystrokes(&format!("{} {}", shortcut("a"), shortcut("v")));
    view.run_until_parked();
    click(&mut view, "convert-ftgen");
    assert!(view.debug_bounds("ftable-error").is_some());
    cx.read(|cx| {
        assert_eq!(draft.input.read(cx).value().as_ref(), MALFORMED);
        assert_eq!(draft.output.read(cx).value().as_ref(), EDITED);
    });

    click(&mut view, "close-converter");
    view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    view.dispatch_action(crate::OpenFTableConverter);
    view.run_until_parked();
    view.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        let reopened = shell.read(cx).converter_draft.as_ref().unwrap();
        assert_eq!(reopened.input.read(cx).value().as_ref(), MALFORMED);
        assert_eq!(reopened.output.read(cx).value().as_ref(), EDITED);
    });

    let (_second_dir, second, mut second_view) =
        test_support::open_score(cx, test_support::SINE, true);
    second_view.dispatch_action(crate::OpenFTableConverter);
    second_view.run_until_parked();
    cx.read(|cx| {
        let independent = second.read(cx).converter_draft.as_ref().unwrap();
        assert!(independent.input.read(cx).value().is_empty());
        assert!(independent.output.read(cx).value().is_empty());
    });
}

#[gpui::test]
fn converter_keeps_visible_code_lines_and_reachable_actions_at_maximum_zoom(
    cx: &mut TestAppContext,
) {
    use gpui::{ScrollDelta, ScrollEvent, point, px, size};

    let (_dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    view.simulate_resize(size(px(900.), px(650.)));
    for _ in 0..20 {
        view.dispatch_action(crate::zoom::ZoomIn);
    }
    view.dispatch_action(crate::OpenFTableConverter);
    view.run_until_parked();
    let draft = cx.read(|cx| {
        assert_eq!(crate::zoom::percent(cx), 300);
        shell.read(cx).converter_draft.clone().unwrap()
    });
    let viewport = view.debug_bounds("ftable-converter").unwrap();
    assert!(viewport.top() >= px(0.) && viewport.bottom() <= px(650.));

    // Check the actual text layout inside the field, including the part
    // visible through the dialog, before clicking to give it focus.
    let visible_editor = |editor: &gpui::Entity<super::EditorState>| {
        cx.read(|cx| {
            let caret = editor.read(cx).prepaint_caret_geometry().unwrap();
            let input = caret.input_bounds();
            assert_eq!(caret.line_height(), px(48.));
            assert!(input.size.height >= caret.line_height() * 2.);
            assert!(
                input.top() >= viewport.top() && input.bottom() <= viewport.bottom(),
                "editor {input:?} clipped by {viewport:?}"
            );
            input.center()
        })
    };
    let scroll = |view: &mut VisualTestContext, position, dy| {
        view.simulate_mouse_move(position, None, Modifiers::default());
        view.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(0.), dy)),
            ..Default::default()
        });
        view.run_until_parked();
    };
    view.simulate_click(visible_editor(&draft.input), Modifiers::default());
    view.simulate_input("f1 0 1024 10 1");
    view.run_until_parked();

    // Scroll over the label, outside the editor's own scroll surface.
    scroll(
        &mut view,
        point(viewport.center().x, viewport.top() + px(10.)),
        -viewport.size.height * 0.5,
    );
    let convert = view.debug_bounds("convert-ftgen").unwrap();
    assert!(convert.top() >= viewport.top() && convert.bottom() <= viewport.bottom());
    click(&mut view, "convert-ftgen");
    cx.read(|cx| {
        assert_eq!(
            draft.output.read(cx).value().as_ref(),
            "gi_\tftgen 0, 0, 1024, 10, 1"
        )
    });
    scroll(&mut view, convert.center(), -viewport.size.height * 2.);
    view.simulate_click(visible_editor(&draft.output), Modifiers::default());
    let close = view.debug_bounds("close-converter").unwrap();
    assert!(close.top() >= viewport.top() && close.bottom() <= viewport.bottom());
    click(&mut view, "close-converter");
    view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
}
