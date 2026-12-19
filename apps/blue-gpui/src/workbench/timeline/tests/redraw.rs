use super::*;
use crate::workbench::timeline::{Timeline, TimelineWork};
use gpui::MouseButton::Left;

fn work(timeline: &Entity<Timeline>, view: &mut VisualTestContext) -> TimelineWork {
    view.run_until_parked();
    view.update(|_, cx| timeline.update(cx, |timeline, _| std::mem::take(&mut timeline.work)))
}

// The measured baseline caps invalidation work while allowing later reductions.
fn check_work(
    label: &str,
    timeline: &Entity<Timeline>,
    view: &mut VisualTestContext,
    baseline: TimelineWork,
) {
    let actual = work(timeline, view);
    eprintln!("{label}: {actual:?}");
    assert!(
        actual.renders <= baseline.renders
            && actual.project_notifications <= baseline.project_notifications
            && actual.player_notifications <= baseline.player_notifications
            && actual.score_changes <= baseline.score_changes,
        "{label}: {actual:?} exceeded {baseline:?}"
    );
}

#[gpui::test]
fn timeline_redraw_baseline(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx, TARGETS);
    let (timeline, player) = cx.read(|cx| {
        let shell = shell.read(cx);
        (shell.timeline.clone().unwrap(), shell.player.clone())
    });
    let block = view.debug_bounds(FIRST).unwrap();
    let initial_revision = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    // Drain construction, resize and first paint before measuring each input.
    work(&timeline, &mut view);
    check_work("idle", &timeline, &mut view, TimelineWork::default());

    // Exercise a general project notification with the score projection unchanged.
    view.update(|_, cx| project.update(cx, |_, cx| cx.notify()));
    check_work(
        "unrelated project notification",
        &timeline,
        &mut view,
        TimelineWork {
            renders: 1,
            project_notifications: 1,
            ..TimelineWork::default()
        },
    );
    for seconds in [0.25, 0.5, 0.75] {
        view.update(|_, cx| {
            player.update(cx, |player, cx| {
                player.set_test_elapsed(Some(seconds));
                cx.notify();
            });
        });
        check_work(
            "playback progress",
            &timeline,
            &mut view,
            TimelineWork {
                renders: 1,
                player_notifications: 1,
                ..TimelineWork::default()
            },
        );
        let playhead = view.debug_bounds("timeline-playhead").unwrap();
        assert_eq!(playhead.left(), block.left() + px((seconds * 100.) as f32));
    }

    let mods = Modifiers::default();
    let from = block.center();
    view.simulate_mouse_move(from, None, mods);
    work(&timeline, &mut view);
    let before_selection = cx.read(|cx| project.read(cx).score_selection().to_vec());
    view.simulate_click(from, mods);
    check_work(
        "score selection",
        &timeline,
        &mut view,
        TimelineWork {
            renders: 2,
            project_notifications: 1,
            ..TimelineWork::default()
        },
    );
    assert_ne!(
        cx.read(|cx| project.read(cx).score_selection().to_vec()),
        before_selection
    );

    view.simulate_mouse_down(from, Left, mods);
    let drag_work = || TimelineWork {
        renders: 1,
        ..TimelineWork::default()
    };
    check_work("drag press", &timeline, &mut view, drag_work());
    for dx in [50., 100.] {
        let destination = from + point(px(dx), px(0.));
        view.simulate_mouse_move(destination, Left, mods);
        check_work("drag preview", &timeline, &mut view, drag_work());
        assert_eq!(
            view.debug_bounds(FIRST).unwrap().left(),
            block.left() + px(dx)
        );
    }
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
        initial_revision
    );
    view.simulate_mouse_up(from + point(px(100.), px(0.)), Left, mods);
    check_work(
        "drag commit",
        &timeline,
        &mut view,
        TimelineWork {
            renders: 1,
            project_notifications: 1,
            player_notifications: 1,
            score_changes: 1,
        },
    );
    assert_eq!(
        cx.read(|cx| project.read(cx).history().unwrap().document().revision()),
        initial_revision + 1
    );
    assert_eq!(
        view.debug_bounds(FIRST).unwrap().left(),
        block.left() + px(100.)
    );
}
