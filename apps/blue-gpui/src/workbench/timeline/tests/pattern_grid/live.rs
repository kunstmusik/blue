use super::super::header_context::menu;
use super::*;
use crate::engine::input::{Performer, Port};
use crate::workbench::PanelKey;
use blue_data::project::{BlueLiveSlot, BlueLiveTrigger};
use blue_host::engine::ManagedInputField::Number;

const LIVE: &str = include_str!("../../../../../../../rust/fixtures/blue-live-pattern.blue");
const ONE: &str = "blue-live-cell-0-0";
const TWO: &str = "blue-live-cell-0-1";

fn show_live(view: &mut VisualTestContext, shell: &Entity<Workbench>) {
    view.update(|window, cx| {
        window.activate_window();
        shell.update(cx, |s, cx| s.activate_panel(PanelKey::BlueLive, window, cx));
    });
    view.run_until_parked();
}

#[gpui::test]
fn live_pattern_disabled_paint_reaches_next_selected_trigger_and_save(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx, LIVE);
    show_live(&mut view, &shell);
    click(&mut view, ONE);
    assert!(cx.read(|cx| project.read(cx).inspected_pattern().is_none()));
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    let read = |cx: &App| project.read(cx).inspected_pattern().unwrap();
    let first = cx.read(read);
    assert_eq!(first.grid.id, "one");
    menu(&mut view, TWO);
    assert!(view.debug_bounds("blue-live-menu-Enable").is_some());
    click(&mut view, "blue-live-menu-Edit Pattern");
    let before = cx.read(read);
    assert_eq!(before.grid.id, "two");
    assert!(!cx.read(|cx| shell.read(cx).can_audition(cx)));
    let batches = |cx: &App| {
        let doc = project.read(cx).history().unwrap().document();
        (
            doc.prepare_blue_live_trigger(BlueLiveTrigger::Selected("two".into()))
                .unwrap()
                .notes,
            doc.prepare_blue_live_trigger(BlueLiveTrigger::Enabled)
                .unwrap()
                .notes,
        )
    };
    let initial = cx.read(batches);
    let to = stroke(&mut view);
    view.simulate_keystrokes("escape");
    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(read), before);
    let to = stroke(&mut view);
    view.simulate_mouse_up(to, Left, Modifiers::default());
    view.run_until_parked();
    let painted = cx.read(read);
    assert_eq!(painted.revision, before.revision + 1);
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().undo_label()),
        Some("Set Pattern Steps")
    );
    let changed = cx.read(batches);
    assert!(changed.0.len() > initial.0.len());
    assert_eq!(changed.1, initial.1);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(batches), initial);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(cx.read(batches), changed);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    let reopened = ProjectEditor::open(dir.path().join("score.blue"), true);
    let doc = reopened.history().unwrap().document();
    for owner in [first, painted] {
        assert_eq!(
            doc.blue_live_pattern_grid(&owner.live_slot.unwrap(), &owner.grid.id)
                .unwrap(),
            owner.grid
        );
    }
    assert!(
        !doc.blue_live()
            .unwrap()
            .cells
            .iter()
            .find(|c| c.id == "two")
            .unwrap()
            .enabled
    );
}

#[gpui::test]
fn live_pattern_grid_guards_pending_dimensions_and_follows_surviving_ids(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, LIVE);
    show_live(&mut view, &shell);
    super::super::double_click(&mut view, ONE);
    view.simulate_keystrokes("space");
    view.run_until_parked();
    let read = |cx: &App| project.read(cx).inspected_pattern().unwrap();
    let before = cx.read(read);
    assert_eq!(before.grid.id, "one");
    assert!(!cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .blue_live()
            .unwrap()
            .cells
            .iter()
            .find(|c| c.id == "one")
            .unwrap()
            .enabled
    }));
    // Invalid dimensions revert to the canonical value on blur.
    replace_field(&mut view, "pattern-beats", "65");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(cx.read(read), before);
    menu(&mut view, ONE);
    click(&mut view, "blue-live-menu-Insert Row Before");
    let shifted = cx.read(read);
    assert_eq!(shifted.grid, before.grid);
    assert_eq!(shifted.live_slot, Some(BlueLiveSlot { column: 0, row: 1 }));
    menu(&mut view, TWO);
    click(&mut view, "blue-live-menu-Remove");
    assert!(cx.read(|cx| project.read(cx).inspected_pattern().is_none()));
}

#[gpui::test]
fn live_pattern_composing_row_stays_with_the_original_cell(cx: &mut TestAppContext) {
    use gpui::EntityInputHandler;
    let (_dir, shell, project, mut view) = setup(cx, LIVE);
    show_live(&mut view, &shell);
    click(&mut view, ONE);
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    click(&mut view, "pattern-row-score");
    let input = cx.read(|cx| {
        shell
            .read(cx)
            .score_panel()
            .unwrap()
            .pattern
            .read(cx)
            .row_score_buffer()
    });
    view.update(|window, cx| {
        input.update(cx, |input, cx| {
            input.replace_and_mark_text_in_range(None, "五", None, window, cx)
        });
    });
    view.run_until_parked();
    assert!(cx.read(|cx| input.read(cx).is_composing()));
    click(&mut view, TWO);
    assert_eq!(
        cx.read(|cx| project
            .read(cx)
            .inspected_pattern()
            .unwrap()
            .grid
            .id
            .clone()),
        "one"
    );
    assert_eq!(
        cx.read(|cx| shell
            .read(cx)
            .blue_live
            .as_ref()
            .unwrap()
            .read(cx)
            .selected_id())
            .as_deref(),
        Some("one")
    );
    assert!(cx.read(|cx| shell.read(cx).pattern_draft(cx)));
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

fn install_input(
    view: &mut VisualTestContext,
    shell: &Entity<Workbench>,
    project: &Entity<ProjectEditor>,
) -> (Port, Performer) {
    let port =
        view.update(|_, cx| Port::for_document(project.read(cx).history().unwrap().document()));
    let worker = Performer::new(port.clone());
    view.update(|_, cx| {
        shell.read(cx).player.clone().update(cx, |player, cx| {
            player.set_test_input_port(Some(port.clone()));
            cx.notify();
        });
    });
    view.run_until_parked();
    (port, worker)
}

#[gpui::test]
fn live_pattern_trigger_normalizes_equivalent_dimensions_without_changing_history(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup(cx, LIVE);
    show_live(&mut view, &shell);
    click(&mut view, ONE);
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    click(&mut view, "pattern-row-mute-0");
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let binding = cx.read(|cx| project.read(cx).inspected_pattern().unwrap());
    let history = |cx: &App| {
        let history = project.read(cx).history().unwrap();
        (history.dirty(), history.undo_label(), history.redo_label())
    };
    let before = cx.read(history);
    assert!(!before.0 && before.2.is_some());
    let (port, _worker) = install_input(&mut view, &shell, &project);
    for (field, button) in [
        ("pattern-beats", "blue-live-trigger"),
        ("pattern-subdivisions", "blue-live-trigger-selected"),
    ] {
        replace_field(&mut view, field, "04");
        assert!(cx.read(|cx| shell.read(cx).pattern_draft(cx)));
        let queued = port.queued_notes().len();
        click(&mut view, button);
        let batches = port.queued_notes();
        assert_eq!(batches.len(), queued + 1);
        assert_eq!(
            batches[queued]
                .iter()
                .filter(|n| n.pfields.first() == Some(&Number(550.)))
                .count(),
            2
        );
        assert!(!cx.read(|cx| shell.read(cx).pattern_draft(cx)));
        assert_eq!(cx.read(history), before);
        assert_eq!(
            cx.read(|cx| project.read(cx).inspected_pattern().unwrap()),
            binding
        );
    }
}

#[gpui::test]
fn live_pattern_trigger_buttons_publish_focused_scores_before_preparation(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, LIVE);
    show_live(&mut view, &shell);
    let (port, _worker) = install_input(&mut view, &shell, &project);
    for (slot, button, pitch, score) in [
        (
            TWO,
            "blue-live-trigger-selected",
            880.,
            "i1 0 0.125 880 0.12",
        ),
        (ONE, "blue-live-trigger", 990., "i1 0 0.125 990 0.12"),
    ] {
        click(&mut view, slot);
        view.simulate_keystrokes("enter");
        view.run_until_parked();
        let count = port.queued_notes().len();
        replace_field(&mut view, "pattern-beats", "65");
        click(&mut view, button);
        assert_eq!(port.queued_notes().len(), count);
        assert!(cx.read(|cx| shell.read(cx).pattern_draft(cx)));
        view.simulate_keystrokes("escape");
        view.run_until_parked();
        let revision = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
        replace_field(&mut view, "pattern-row-score", score);
        assert!(cx.read(|cx| shell.read(cx).pattern_draft(cx)));
        click(&mut view, button);
        let batches = port.queued_notes();
        assert_eq!(batches.len(), count + 1);
        let batch = &batches[count];
        assert_eq!(
            batch
                .iter()
                .filter(|n| n.pfields.first() == Some(&Number(pitch)))
                .count(),
            2
        );
        assert!(
            !batch
                .iter()
                .any(|n| n.pfields.first() == Some(&Number(550.)))
        );
        assert_eq!(
            cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
            revision + 1
        );
        assert!(!cx.read(|cx| shell.read(cx).pattern_draft(cx)));
    }
}

#[gpui::test]
fn live_pattern_row_selection_follows_cell_but_old_gestures_do_not(cx: &mut TestAppContext) {
    use crate::workbench::pattern_editor::PatternGridRequest;
    use blue_data::project::PatternGridEdit;
    let (_dir, shell, project, mut view) = setup(cx, LIVE);
    show_live(&mut view, &shell);
    click(&mut view, ONE);
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    click(&mut view, "pattern-row-add");
    click(&mut view, "pattern-row-down");
    let panel = cx.read(|cx| shell.read(cx).score_panel().unwrap().pattern.clone());
    let read = |cx: &App| project.read(cx).inspected_pattern().unwrap();
    let before = cx.read(read);
    assert_eq!(cx.read(|cx| panel.read(cx).selected_row()), Some(1));
    for (selector, column, row) in [
        ("blue-live-menu-Insert Row Before", 0, 1),
        ("blue-live-menu-Insert Column Before", 1, 0),
    ] {
        menu(&mut view, ONE);
        click(&mut view, selector);
        for (index, shifted) in [true, false, true, false].into_iter().enumerate() {
            let current = cx.read(read);
            assert_eq!(
                current.live_slot,
                if shifted {
                    Some(BlueLiveSlot { column, row })
                } else {
                    before.live_slot
                }
            );
            assert_eq!(cx.read(|cx| panel.read(cx).selected_row()), Some(1));
            view.update(|window, cx| {
                panel.update(cx, |_, cx| {
                    cx.emit(PatternGridRequest {
                        window: window.window_handle(),
                        binding: before.clone(),
                        edit: PatternGridEdit::SetRowMute {
                            row: 1,
                            muted: true,
                        },
                    })
                })
            });
            view.run_until_parked();
            assert_eq!(cx.read(read), current);
            if shifted {
                view.dispatch_action(crate::UndoProject);
            } else if index == 1 {
                view.dispatch_action(crate::RedoProject);
            }
            view.run_until_parked();
        }
    }
}
