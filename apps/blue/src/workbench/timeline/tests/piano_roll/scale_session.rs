//! Scale imports and their original document target.
use super::*;

const CHOOSE: &str = "piano-roll-load-scale";
const PROPERTIES: &str = "piano-roll-tab-properties";
const TUNING: &str = "Five just intervals\n5\n9/8\n5/4\n3/2\n5/3\n2/1\n";

fn reset_scale(view: &mut VisualTestContext) {
    let pos = view.debug_bounds("piano-roll-scale").unwrap().center();
    let button = gpui::MouseButton::Right;
    view.simulate_mouse_move(pos, None, Modifiers::default());
    view.simulate_mouse_down(pos, button, Modifiers::default());
    view.simulate_mouse_up(pos, button, Modifiers::default());
    view.run_until_parked();
}

fn select_file(cx: &TestAppContext, view: &mut VisualTestContext, path: &Path) {
    assert!(cx.did_prompt_for_paths());
    cx.simulate_path_prompt_response(|options| {
        assert!(options.files && !options.directories && !options.multiple);
        Some(vec![path.to_owned()])
    });
    view.run_until_parked();
}

#[gpui::test]
fn scale_import_saves_and_reloads_then_reset_restores_the_canonical_default(
    cx: &mut TestAppContext,
) {
    let (dir, shell, project, mut view) = setup_active(cx, &fixture());
    let scale = dir.path().join("test 五.SCL");
    std::fs::write(&scale, TUNING).unwrap();
    click(&mut view, FIRST);
    click(&mut view, PROPERTIES);
    let bound = |cx: &App| binding(&project, cx);
    let dirty = |cx: &App| project.read(cx).history().unwrap().dirty();
    let initial = cx.read(bound);
    let initial_csd = cx.read(|cx| project.read(cx).csd().unwrap());
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    click(&mut view, CHOOSE);
    assert!(!token.load(Ordering::Acquire));
    select_file(cx, &mut view, &scale);
    let imported = cx.read(bound);
    assert_eq!(imported.revision, initial.revision + 1);
    assert_eq!(imported.roll.scale_name, "Five just intervals");
    assert_eq!(imported.roll.degrees, 5);
    assert_eq!(imported.roll.notes, initial.roll.notes);
    assert_eq!(imported.keys, initial.keys);
    assert!(token.load(Ordering::Acquire));
    assert!(cx.read(dirty));
    let result = cx.read(|cx| project.read(cx).csd().unwrap());
    assert_ne!(result, initial_csd);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(!cx.read(dirty));
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    assert_eq!(reopened.csd(), Some(result));
    let doc = reopened.history().unwrap().document();
    let saved = doc.piano_roll(&doc.piano_roll_targets()[0].id).unwrap();
    assert_eq!(saved.scale_name, imported.roll.scale_name);
    assert_eq!(saved.notes, initial.roll.notes);

    reset_scale(&mut view);
    let reset = cx.read(bound);
    assert_eq!(reset.revision, imported.revision + 1);
    assert_eq!(reset.roll.scale_name, "12TET");
    assert_eq!(reset.roll.degrees, 12);
    assert_eq!(reset.roll.base_frequency, 261.625565);
    assert!(cx.read(dirty));
    reset_scale(&mut view);
    assert_eq!(cx.read(bound).revision, reset.revision);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, imported.roll);
    assert!(!cx.read(dirty));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(bound).roll, reset.roll);
    assert_eq!(cx.read(bound).keys, initial.keys);
}

#[gpui::test]
fn cancelled_bad_or_obsolete_scale_file_preserves_playback_and_project(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    click(&mut view, PROPERTIES);
    let bound = |cx: &App| binding(&project, cx);
    let initial = cx.read(bound);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    click(&mut view, CHOOSE);
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    assert!(!cx.has_pending_prompt());

    let files = [
        ("not-blue.txt", Some(TUNING.as_bytes())),
        ("gone.scl", None),
        ("bad.scl", Some(&[0xff][..])),
        ("negative.scl", Some("broken\n1\n-3/2".as_bytes())),
    ];
    for (file, contents) in files {
        let path = dir.path().join(file);
        if let Some(bytes) = contents {
            std::fs::write(&path, bytes).unwrap();
        }
        click(&mut view, CHOOSE);
        select_file(cx, &mut view, &path);
        assert!(cx.has_pending_prompt(), "{file}");
        cx.simulate_prompt_answer("OK");
        view.run_until_parked();
        assert_eq!(cx.read(bound).revision, initial.revision);
        assert_eq!(cx.read(bound).roll, initial.roll);
    }
    let good = dir.path().join("late.scl");
    std::fs::write(&good, TUNING).unwrap();
    click(&mut view, CHOOSE);
    click(&mut view, SECOND);
    assert_ne!(cx.read(bound).roll.id, initial.roll.id);
    click(&mut view, FIRST);
    select_file(cx, &mut view, &good);
    assert!(!cx.has_pending_prompt());
    assert_eq!(cx.read(bound).revision, initial.revision);
    assert_eq!(cx.read(bound).roll, initial.roll);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    assert!(!token.load(Ordering::Acquire));
}

#[gpui::test]
fn hidden_then_restored_roll_does_not_accept_its_old_picker(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    click(&mut view, PROPERTIES);
    let initial = cx.read(|cx| binding(&project, cx));
    let path = dir.path().join("late.scl");
    std::fs::write(&path, TUNING).unwrap();
    click(&mut view, CHOOSE);
    view.dispatch_action(crate::ShowOutput);
    view.run_until_parked();
    assert!(view.debug_bounds(CHOOSE).is_none());
    view.update(|window, cx| {
        shell.update(cx, |s, cx| {
            s.show_panel(s.score_panel().unwrap().id, window, cx)
        })
    });
    view.run_until_parked();
    assert!(view.debug_bounds(CHOOSE).is_some());
    select_file(cx, &mut view, &path);
    assert_eq!(cx.read(|cx| binding(&project, cx)), initial);
    assert!(!cx.has_pending_prompt());
}

#[gpui::test]
fn finished_picker_allows_save_and_its_late_read_cannot_unlock_another_picker(
    cx: &mut TestAppContext,
) {
    use crate::workbench::piano_roll::PianoScaleRequest;
    let (_dir, shell, project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    click(&mut view, PROPERTIES);
    reset_scale(&mut view);
    let bound = |cx: &App| binding(&project, cx);
    let initial = cx.read(bound);
    assert!(cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    let held = Rc::new(std::cell::RefCell::new(None));
    let capture = held.clone();
    let sub = view.update(|_, cx| {
        cx.subscribe(
            &editor(&shell, cx),
            move |panel, request: &PianoScaleRequest, cx| {
                *capture.borrow_mut() = panel.read(cx).scale_completion(request, cx);
            },
        )
    });
    click(&mut view, CHOOSE);
    drop(sub);
    let token = held.take().unwrap();
    // Close the native prompt and hold its response outside the executor.
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).picking));
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    click(&mut view, CHOOSE);
    view.update(|w, cx| {
        shell.update(cx, |s, cx| {
            s.finish_scale_read(token, Ok(TUNING.into()), w, cx)
        })
    });
    view.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).picking));
    assert_eq!(cx.read(bound), initial);
    cx.simulate_path_prompt_response(|_| None);
    view.run_until_parked();
    assert!(!cx.read(|cx| shell.read(cx).picking));
}
