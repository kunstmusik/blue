use super::{OptionsState, WindowExt, open_options};
use crate::test_support;
use gpui_kit::{self as gpui, Modifiers, TestAppContext, VisualTestContext};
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
            wb.utility_dialog = Some(editor.clone().into_any().downgrade());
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
