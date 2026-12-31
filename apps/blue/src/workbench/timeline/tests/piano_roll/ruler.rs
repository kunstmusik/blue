use super::*;

const FIRST_ROW: &str = "piano-roll-time-ruler";
const SECOND_ROW: &str = "piano-roll-secondary-ruler";

fn two_rows(global: bool) -> String {
    fixture().replacen(
        "<timeDisplay>1</timeDisplay>",
        &format!("<timeDisplay>1</timeDisplay><useGlobalRuler>{global}</useGlobalRuler><secondaryRulerEnabled>true</secondaryRulerEnabled><secondaryTimeDisplay>FRAME</secondaryTimeDisplay>"),
        1,
    )
}

fn resize(view: &mut VisualTestContext, shell: &Entity<Workbench>, height: f32) {
    let area = view.read(|cx| shell.read(cx).area.clone());
    view.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(height), window, cx);
        });
    });
    view.run_until_parked();
}

#[gpui::test]
fn local_rows_stay_passive_and_reappear_on_expansion(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &two_rows(false));
    resize(&mut view, &shell, 340.);
    click(&mut view, FIRST);
    let bound = |cx: &App| binding(&project, cx);
    let before = cx.read(bound);
    let top = view.debug_bounds(FIRST_ROW).unwrap();
    let second = view.debug_bounds(SECOND_ROW).unwrap();
    assert_eq!(top.size.height, px(20.));
    assert_eq!(second.size.height, px(20.));
    assert_eq!(top.bottom(), second.top());
    assert_eq!(second.bottom(), view.debug_bounds(GRID).unwrap().top());
    let patch = |cx: &App| project.read(cx).transport().unwrap().patch.clone();
    let original = cx.read(patch);
    view.simulate_click(second.center(), Modifiers::default());
    view.run_until_parked();
    assert_eq!(cx.read(patch), original);
    resize(&mut view, &shell, 150.);
    assert!(view.debug_bounds(FIRST_ROW).is_some());
    assert!(view.debug_bounds(SECOND_ROW).is_none());
    resize(&mut view, &shell, 340.);
    view.dispatch_action(zoom::ZoomIn);
    view.run_until_parked();
    assert!(view.debug_bounds(SECOND_ROW).unwrap().size.height > second.size.height);
    assert!(Rc::ptr_eq(&before, &cx.read(bound)));
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn inherited_ruler_uses_project_visibility_and_retains_local_values(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &two_rows(true));
    resize(&mut view, &shell, 340.);
    click(&mut view, FIRST);
    let local = cx.read(|cx| binding(&project, cx));
    assert!(local.roll.use_global_ruler);
    assert_eq!(local.roll.primary_time_display, "BEATS");
    assert!(local.roll.secondary_ruler_enabled);
    assert_eq!(local.roll.secondary_time_display, "FRAME");
    assert!(!cx.read(|cx| {
        project
            .read(cx)
            .transport()
            .unwrap()
            .secondary_ruler_enabled()
    }));
    assert!(view.debug_bounds(FIRST_ROW).is_some());
    assert!(view.debug_bounds(SECOND_ROW).is_none());
}
