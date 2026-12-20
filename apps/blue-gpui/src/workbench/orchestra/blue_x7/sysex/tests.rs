use super::{ArrangementEdit, Scope, read_voice};
use crate::test_support;
use gpui_kit::{self as gpui, TestAppContext, VisualTestContext};
use std::fs;

fn dump(bank: bool) -> Vec<u8> {
    let mut bytes = vec![0; if bank { 4104 } else { 163 }];
    bytes[..6].copy_from_slice(if bank {
        &[240, 67, 0, 9, 32, 0]
    } else {
        &[240, 67, 0, 0, 1, 0]
    });
    *bytes.last_mut().unwrap() = 247;
    bytes
}

#[test]
fn bounded_regular_file_and_frame_validation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("dump.bin");
    assert!(read_voice(dir.path()).is_err());
    fs::File::create(&path).unwrap().set_len(4105).unwrap();
    assert!(read_voice(&path).is_err());
    let mut data = dump(false);
    data[10] = 3;
    fs::write(&path, data).unwrap();
    assert!(
        read_voice(&path)
            .unwrap_err()
            .to_string()
            .to_lowercase()
            .contains("checksum")
    );
}

fn click(view: &mut VisualTestContext, id: &'static str) {
    let bounds = view
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"));
    view.simulate_click(bounds.center(), Default::default());
    view.run_until_parked();
}

#[gpui::test]
fn review_cancel_choose_and_reject_superseded_reply(cx: &mut TestAppContext) {
    let (dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    let panel = cx.read(|cx| shell.read(cx).orchestra.as_ref().unwrap().clone());
    let project = cx.read(|cx| panel.read(cx).project.clone());
    view.update(|window, cx| {
        panel.update(cx, |panel, cx| {
            cx.emit(
                Scope::new(panel, window, cx)
                    .unwrap()
                    .operation(ArrangementEdit::AddBlueX7 {}),
            );
        })
    });
    view.run_until_parked();
    let row = view.debug_bounds("instrument-1").unwrap();
    view.simulate_click(
        gpui::point(row.left() + gpui::px(4.), row.center().y),
        Default::default(),
    );
    view.run_until_parked();
    let voice = |cx: &TestAppContext| {
        cx.read(|cx| {
            let p = project.read(cx);
            p.history()
                .unwrap()
                .document()
                .blue_x7(p.selected_instrument().unwrap())
                .unwrap()
        })
    };
    let before = voice(cx);
    let path = dir.path().join("test.syx");
    let choose = |bank: bool, view: &mut VisualTestContext, cx: &mut TestAppContext| {
        fs::write(&path, dump(bank)).unwrap();
        click(view, "blue-x7-import");
        assert!(cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
        view.run_until_parked();
        cx.read(|cx| assert!(!project.read(cx).prompt_active()));
    };
    choose(false, &mut view, cx);
    click(&mut view, "cancel-sysex");
    assert_eq!(voice(cx), before);
    choose(true, &mut view, cx);
    click(&mut view, "sysex-slot-1");
    assert_ne!(voice(cx), before);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(voice(cx), before);
    click(&mut view, "blue-x7-import");
    view.dispatch_action(crate::ShowScore);
    view.run_until_parked();
    cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    view.run_until_parked();
    assert!(view.debug_bounds("sysex-slot-1").is_none());
    assert!(!cx.read(|cx| project.read(cx).prompt_active()));
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    choose(false, &mut view, cx);
    view.update(|_, cx| {
        project.update(cx, |project, cx| {
            let prompt = project.begin_prompt(cx).unwrap();
            assert!(project.finish_prompt(prompt, cx));
        })
    });
    click(&mut view, "confirm-sysex");
    assert_eq!(voice(cx), before);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_ne!(voice(cx), before);
}
