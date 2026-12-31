use super::*;

#[gpui::test]
fn field_table_renders_header_and_add_control_with_no_rows(cx: &mut TestAppContext) {
    let (_dir, _shell, _project, mut view) = setup_active(cx, &fixture());
    click(&mut view, FIRST);
    click(&mut view, "piano-roll-tab-properties");
    assert!(view.debug_bounds("piano-roll-field-table").is_some());
    let button = view.debug_bounds("piano-roll-add-field").unwrap();
    let icon = view.debug_bounds("piano-roll-add-field-icon").unwrap();
    assert_eq!(icon.size.height, px(12.));
    assert_eq!(icon.size.width, px(12.));
    assert_eq!(button.size.height, px(15.));
    assert!(icon.top() >= button.top() && icon.bottom() <= button.bottom());
    assert!(view.debug_bounds("piano-roll-field-name-0").is_none());
}

const FORM: &str = "piano-roll-properties-form";
const NAME: &str = "piano-roll-field-name-0";
const TYPE: &str = "piano-roll-field-type-0";
const DISCRETE: &str = "piano-roll-field-kind-discrete";

fn xml_with_field() -> String {
    fixture().replacen(
        "<pianoNote>",
        r#"<fieldDef name="gain" fieldType="CONTINUOUS" min="0" max="10" default="1"/><pianoNote>"#,
        1,
    )
}

fn scroll_to_fields(view: &mut VisualTestContext) {
    let form = view.debug_bounds(FORM).unwrap();
    view.simulate_event(ScrollEvent {
        position: point(form.left() + px(4.), form.center().y),
        delta: ScrollDelta::Pixels(point(px(0.), px(-2400.))),
        ..Default::default()
    });
    view.run_until_parked();
}

fn assert_revealed(view: &mut VisualTestContext, control: &'static str) {
    let form = view.debug_bounds(FORM).unwrap();
    let bounds = view.debug_bounds(control).unwrap();
    assert!(
        form.contains(&bounds.center()),
        "{control}: {form:?} {bounds:?}"
    );
}

#[gpui::test]
fn field_cells_tab_into_view_in_a_compact_dock_and_escape_reverts_text(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &xml_with_field());
    click(&mut view, FIRST);
    let area = view.read(|cx| shell.read(cx).area.clone());
    view.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(155.), window, cx);
        });
    });
    view.run_until_parked();
    click(&mut view, "piano-roll-tab-properties");
    let original = view.read(|cx| binding(&project, cx));
    click(&mut view, "piano-roll-instrument-id");
    for _ in 0..6 {
        view.simulate_keystrokes("tab");
        view.run_until_parked();
    }
    assert_revealed(&mut view, NAME);
    view.simulate_input("discard");
    view.run_until_parked();
    assert!(view.read(|cx| shell.read(cx).score_editor_draft(cx)));
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(!view.read(|cx| shell.read(cx).score_editor_draft(cx)));
    assert!(Rc::ptr_eq(
        &original,
        &view.read(|cx| binding(&project, cx))
    ));

    for control in [
        TYPE,
        "piano-roll-field-min-0",
        "piano-roll-field-max-0",
        "piano-roll-field-default-0",
        "piano-roll-field-remove-0",
        "piano-roll-add-field",
    ] {
        view.simulate_keystrokes("tab");
        view.run_until_parked();
        assert_revealed(&mut view, control);
    }
}

#[gpui::test]
fn type_menu_settles_pending_name_and_applies_to_the_refreshed_field(cx: &mut TestAppContext) {
    use blue_data::project::PianoFieldType;

    let (_dir, _shell, project, mut view) = setup_active(cx, &xml_with_field());
    click(&mut view, FIRST);
    click(&mut view, "piano-roll-tab-properties");
    scroll_to_fields(&mut view);
    let original = view.read(|cx| binding(&project, cx));

    replace_field(&mut view, NAME, "volume");
    click(&mut view, TYPE);
    let renamed = view.read(|cx| binding(&project, cx));
    assert_eq!(renamed.revision, original.revision + 1);
    assert_eq!(renamed.roll.field_definitions[0].field_name, "volume");
    click(&mut view, DISCRETE);

    let typed = view.read(|cx| binding(&project, cx));
    assert_eq!(typed.revision, renamed.revision + 1);
    assert_eq!(
        typed.roll.field_definitions[0].field_type,
        PianoFieldType::Discrete
    );
    assert_eq!(typed.keys, original.keys);
    assert!(view.debug_bounds(DISCRETE).is_none());
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(view.read(|cx| binding(&project, cx)).roll, renamed.roll);
}

#[gpui::test]
fn field_type_menu_handles_keyboard_selection_and_returns_focus_to_trigger(
    cx: &mut TestAppContext,
) {
    use blue_data::project::PianoFieldType;
    let (_dir, shell, project, mut view) = setup_active(cx, &xml_with_field());
    click(&mut view, FIRST);
    click(&mut view, "piano-roll-tab-properties");
    scroll_to_fields(&mut view);
    click(&mut view, NAME);
    view.simulate_keystrokes("tab enter");
    view.run_until_parked();
    assert!(view.debug_bounds(DISCRETE).is_some());
    view.simulate_keystrokes("down enter");
    view.run_until_parked();
    assert!(view.debug_bounds(DISCRETE).is_none());
    assert_eq!(
        view.read(|cx| binding(&project, cx)).roll.field_definitions[0].field_type,
        PianoFieldType::Discrete
    );

    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert!(view.debug_bounds(DISCRETE).is_some());
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(view.debug_bounds(DISCRETE).is_none());
    view.simulate_keystrokes("tab");
    view.simulate_input("-1");
    view.run_until_parked();
    assert!(view.read(|cx| shell.read(cx).score_editor_draft(cx)));
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(
        view.read(|cx| binding(&project, cx)).roll.field_definitions[0].min_value,
        -1.
    );
}

#[gpui::test]
fn destructive_remove_drops_stale_activation_and_wrong_button_releases(cx: &mut TestAppContext) {
    use gpui::MouseButton::Right;
    let (_dir, _shell, project, mut view) = setup_active(cx, &xml_with_field());
    click(&mut view, FIRST);
    click(&mut view, "piano-roll-tab-properties");
    scroll_to_fields(&mut view);
    let original = view.read(|cx| binding(&project, cx));
    const REMOVE: &str = "piano-roll-field-remove-0";
    let remove = view.debug_bounds(REMOVE).unwrap().center();
    let mods = Modifiers::default();

    view.simulate_mouse_move(remove, None, mods);
    view.simulate_mouse_down(remove, Left, mods);
    view.run_until_parked();
    view.deactivate_window();
    view.run_until_parked();
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    view.simulate_mouse_up(remove, Left, mods);
    view.run_until_parked();
    assert!(Rc::ptr_eq(
        &original,
        &view.read(|cx| binding(&project, cx))
    ));

    view.simulate_mouse_down(remove, Left, mods);
    view.simulate_mouse_up(remove, Right, mods);
    view.run_until_parked();
    assert!(Rc::ptr_eq(
        &original,
        &view.read(|cx| binding(&project, cx))
    ));

    click(&mut view, REMOVE);
    assert!(
        view.read(|cx| binding(&project, cx))
            .roll
            .field_definitions
            .is_empty()
    );
}

#[gpui::test]
fn field_table_wheel_scroll_stays_on_each_axis_at_large_zoom(cx: &mut TestAppContext) {
    let (_dir, shell, _project, mut view) = setup_active(cx, &xml_with_field());
    click(&mut view, FIRST);
    view.simulate_resize(size(px(780.), px(640.)));
    for _ in 0..20 {
        view.dispatch_action(zoom::ZoomIn);
    }
    let area = view.read(|cx| shell.read(cx).area.clone());
    view.update(|window, cx| {
        area.update(cx, |area, cx| {
            area.set_dock_size(DockPlacement::Bottom, px(360.), window, cx);
        });
    });
    view.run_until_parked();
    click(&mut view, "piano-roll-tab-properties");
    scroll_to_fields(&mut view);

    let scroll = |view: &mut VisualTestContext, dx, dy| {
        let form = view.debug_bounds(FORM).unwrap();
        let table = view.debug_bounds("piano-roll-field-table").unwrap();
        let y = (table.top().max(form.top()) + table.bottom().min(form.bottom())) * 0.5;
        let position = point(table.left() + px(45.), y);
        assert!(
            form.contains(&position) && table.contains(&position),
            "{form:?} {table:?} {position:?}"
        );
        view.simulate_event(ScrollEvent {
            position,
            delta: ScrollDelta::Pixels(point(px(dx), px(dy))),
            ..Default::default()
        });
        view.run_until_parked();
    };
    let original = view.debug_bounds(NAME).unwrap();
    scroll(&mut view, 0., 35.);
    let from_vertical = view.debug_bounds(NAME).unwrap();
    assert!(from_vertical.top() > original.top());
    assert_eq!(from_vertical.left(), original.left());
    scroll(&mut view, -65., 0.);
    let from_horizontal = view.debug_bounds(NAME).unwrap();
    assert!(from_horizontal.left() < from_vertical.left());
    assert_eq!(from_horizontal.top(), from_vertical.top());
}
