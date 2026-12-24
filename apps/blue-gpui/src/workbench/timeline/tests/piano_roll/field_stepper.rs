use super::*;

const DEFAULT: &str = "piano-roll-field-default-0";
const INCREASE: &str = "piano-roll-field-default-0-increment";
const NAME: &str = "piano-roll-field-name-0";

#[gpui::test]
fn stepping_a_decimal_default_to_its_exact_lower_bound(cx: &mut TestAppContext) {
    let source = xml_with_fractional_default().replace(
        r#"min="0" max="10" default="0.25""#,
        r#"min="0.2" max="10" default="1.2""#,
    );
    let (_dir, shell, project, mut view) = setup_active(cx, &source);
    open_fields(&mut view);
    click(&mut view, DEFAULT);
    view.simulate_keystrokes("down");
    view.run_until_parked();
    let edited = view.read(|cx| binding(&project, cx));
    assert_eq!(edited.roll.field_definitions[0].default_value, 0.2);
    assert!(!view.read(|cx| shell.read(cx).score_editor_draft(cx)));
}

fn xml_with_fractional_default() -> String {
    fixture().replacen(
        "<pianoNote>",
        r#"<fieldDef name="gain" fieldType="CONTINUOUS" min="0" max="10" default="0.25"/><pianoNote>"#,
        1,
    )
}

fn open_fields(view: &mut VisualTestContext) {
    click(view, FIRST);
    click(view, "piano-roll-tab-properties");
    let form = view.debug_bounds("piano-roll-properties-form").unwrap();
    view.simulate_event(ScrollEvent {
        position: point(form.left() + px(4.), form.center().y),
        delta: ScrollDelta::Pixels(point(px(0.), px(-600.))),
        ..Default::default()
    });
    view.run_until_parked();
}

fn increase(view: &mut VisualTestContext) {
    let bounds = view.debug_bounds(DEFAULT).unwrap();
    view.simulate_mouse_move(bounds.center(), None, Modifiers::default());
    view.run_until_parked();
    click(view, INCREASE);
}

#[gpui::test]
fn numeric_field_arrows_settle_a_pending_name_before_stepping(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &xml_with_fractional_default());
    open_fields(&mut view);
    let original = view.read(|cx| binding(&project, cx));
    let player = view.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|_, cx| player.update(cx, |p, _| p.watch_edits()));
    replace_field(&mut view, NAME, "volume");
    increase(&mut view);

    let stepped = view.read(|cx| binding(&project, cx));
    assert_eq!(stepped.revision, original.revision + 2);
    assert_eq!(stepped.roll.field_definitions[0].field_name, "volume");
    assert_eq!(stepped.roll.field_definitions[0].default_value, 1.25);
    assert_eq!(stepped.keys, original.keys);
    assert!(token.load(Ordering::Acquire));
    assert!(!view.read(|cx| shell.read(cx).score_editor_draft(cx)));

    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    let renamed = view.read(|cx| binding(&project, cx));
    assert_eq!(renamed.roll.field_definitions[0].field_name, "volume");
    assert_eq!(renamed.roll.field_definitions[0].default_value, 0.25);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert_eq!(view.read(|cx| binding(&project, cx)).roll, stepped.roll);
}

#[gpui::test]
fn numeric_field_arrows_guard_invalid_drafts_and_use_focused_text(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup_active(cx, &xml_with_fractional_default());
    open_fields(&mut view);
    let original = view.read(|cx| binding(&project, cx));
    replace_field(&mut view, NAME, "START");
    increase(&mut view);
    assert_eq!(view.read(|cx| binding(&project, cx)), original);
    assert!(view.debug_bounds("piano-roll-properties-error").is_some());
    assert!(view.read(|cx| shell.read(cx).score_editor_draft(cx)));

    view.simulate_keystrokes("escape");
    view.run_until_parked();
    replace_field(&mut view, DEFAULT, "bad");
    increase(&mut view);
    assert_eq!(view.read(|cx| binding(&project, cx)), original);
    assert!(view.debug_bounds("piano-roll-properties-error").is_some());

    view.simulate_keystrokes("escape");
    view.run_until_parked();
    replace_field(&mut view, DEFAULT, "2.5");
    view.simulate_keystrokes("down");
    view.run_until_parked();
    let stepped = view.read(|cx| binding(&project, cx));
    assert_eq!(stepped.revision, original.revision + 1);
    assert_eq!(stepped.roll.field_definitions[0].default_value, 1.5);
    assert!(!view.read(|cx| shell.read(cx).score_editor_draft(cx)));
}
