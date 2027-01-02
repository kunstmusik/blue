use super::{Field, PropertiesBinding, ScoreObjectProperties};
use blue_data::project::{
    ObjectPropertyEdit, ObjectTime, ObjectTimeBase, ProjectDocument, ProjectOperation, TimeBehavior,
};
use gpui_kit::{
    self as gpui, AppContext as _, Context, Entity, TestAppContext, VisualTestContext, Window,
    component::{Root, input::InputEvent},
    px, size,
};
use std::{cell::RefCell, rc::Rc};

fn bindings() -> [PropertiesBinding; 2] {
    let mut document = ProjectDocument::default();
    let report = document.load_xml(crate::test_support::TARGETS, "targets", "properties");
    assert!(report.ok, "{report:?}");
    let mut properties = document.object_properties_targets().into_iter();
    let transport = document.transport().unwrap();
    std::array::from_fn(|_| PropertiesBinding {
        properties: properties.next().unwrap(),
        transport: transport.clone(),
    })
}

fn open(cx: &mut TestAppContext) -> (Entity<ScoreObjectProperties>, VisualTestContext) {
    crate::test_support::init(cx);
    let mut properties = None;
    let handle = cx.open_window(size(px(310.), px(570.)), |window, cx| {
        let view = cx.new(|cx| ScoreObjectProperties::new(None, window, cx));
        properties = Some(view.clone());
        Root::new(view, window, cx)
    });
    let view = VisualTestContext::from_window(handle.into(), cx);
    (properties.unwrap(), view)
}

fn set_text(
    pane: &mut ScoreObjectProperties,
    field: Field,
    text: &str,
    window: &mut Window,
    cx: &mut Context<ScoreObjectProperties>,
) {
    let input = pane.input(field).state.clone();
    input.update(cx, |state, cx| state.set_value(text.to_owned(), window, cx));
    // set_value updates the input programmatically without emitting Change.
    pane.field_event(field, &input, &InputEvent::Change, window, cx);
}

#[gpui::test]
fn property_menus_open_across_the_label_center_and_chevron(cx: &mut TestAppContext) {
    use gpui_kit::{Role, base::test_support::snapshots, point, test::TestWindowExt};

    let (pane, mut view) = open(cx);
    let [mut binding, _] = bindings();
    binding.properties.time_behavior = TimeBehavior::Scale;
    let _subscription = view.update(|_, cx| {
        cx.subscribe(&pane, |_, _: &ProjectOperation, _| {
            panic!("navigating or dismissing a menu must not emit a project edit")
        })
    });
    view.update(|window, cx| {
        pane.update(cx, |pane, cx| {
            pane.set_projection(Some(binding), false, window, cx);
        });
    });
    view.run_until_parked();

    let formats = |cx: &gpui::App| {
        let panel = pane.read(cx);
        [Field::Start, Field::Duration, Field::Repeat].map(|field| panel.input(field).smpte)
    };
    let initial = cx.read(formats);
    for (selector, name) in [
        ("score-properties-start-format", "Start Time format"),
        (
            "score-properties-duration-format",
            "Subjective Duration format",
        ),
        ("score-properties-behavior", "Time Behavior"),
    ] {
        let frame = view.debug_bounds(selector).unwrap();
        let button = view.update(|window, _| {
            snapshots(window)
                .into_iter()
                .find(|node| node.role() == Some(Role::Button) && node.label() == Some(name))
                .unwrap_or_else(|| panic!("missing {name} button"))
                .bounds()
        });
        for x in [
            frame.left() + px(15.),
            frame.center().x,
            frame.right() - px(15.),
        ] {
            let at = point(x, frame.center().y);
            assert!(button.contains(&at), "{name} missed {at:?} in {frame:?}");
            view.simulate_click(at, Default::default());
            view.run_until_parked();
            view.update(|window, _| {
                assert!(window.try_find("popup-menu").is_some(), "{name} at {at:?}");
            });
            view.simulate_keystrokes("down escape");
            view.run_until_parked();
            view.update(|window, _| assert!(window.try_find("popup-menu").is_none()));
            assert_eq!(cx.read(formats), initial);
        }
    }

    let repeat = view.debug_bounds("score-properties-repeat-format").unwrap();
    let start = view.debug_bounds("score-properties-start-format").unwrap();
    assert_eq!(
        repeat.size.height, start.size.height,
        "disabled units retain their height"
    );
    view.simulate_click(
        point(repeat.right() - px(15.), repeat.center().y),
        Default::default(),
    );
    view.run_until_parked();
    view.update(|window, _| assert!(window.try_find("popup-menu").is_none()));
    assert_eq!(cx.read(formats), initial);
}

#[gpui::test]
fn retained_zak_timing_keeps_repeat_dormant_during_rename(cx: &mut TestAppContext) {
    let (pane, mut view) = open(cx);
    let [mut binding, _] = bindings();
    binding.properties.kind = blue_data::project::ObjectPropertiesKind::ZakLineObject;
    binding.properties.time_behavior = TimeBehavior::NotSupported;
    binding.properties.repeat_point = Some(binding.properties.duration);
    assert!(!binding.repeat_enabled());
    view.update(|window, cx| {
        pane.update(cx, |pane, cx| {
            pane.set_projection(Some(binding), false, window, cx);
            set_text(pane, Field::Name, "Curve", window, cx);
            let Some(ProjectOperation::ObjectProperties(patch)) = pane.prepare_draft(cx).unwrap()
            else {
                panic!("Expected a rename");
            };
            assert_eq!(
                patch.op,
                ObjectPropertyEdit::Rename {
                    name: "Curve".into()
                }
            );
        });
    });
}

#[gpui::test]
fn draft_checks_input_and_does_not_reparse_unchanged_display(cx: &mut TestAppContext) {
    let (pane, mut view) = open(cx);
    let [mut binding, _] = bindings();
    binding.properties.duration = ObjectTime {
        beats: 1.000_001,
        time_base: ObjectTimeBase::Beats,
    };
    view.update(|window, cx| {
        pane.update(cx, |pane, cx| {
            pane.set_projection(Some(binding), false, window, cx);
            let canonical = pane.input(Field::Duration).canonical.clone();
            set_text(pane, Field::Duration, &canonical, window, cx);
            assert!(pane.prepare_draft(cx).unwrap().is_none());

            set_text(pane, Field::Duration, "0", window, cx);
            assert_eq!(
                pane.prepare_draft(cx).unwrap_err(),
                "Enter a positive duration."
            );
            set_text(pane, Field::Duration, "2.5", window, cx);
            let Some(ProjectOperation::ObjectProperties(patch)) = pane.prepare_draft(cx).unwrap()
            else {
                panic!("Expected a duration operation");
            };
            assert_eq!(
                patch.op,
                ObjectPropertyEdit::SetDuration {
                    beats: 2.5,
                    time_base: ObjectTimeBase::Beats,
                }
            );
            let input = pane.input(Field::Duration).state.clone();
            pane.field_event(Field::Duration, &input, &InputEvent::Blur, window, cx);
            assert!(pane.has_draft());
            pane.cancel_activity(window, cx);
            assert!(!pane.has_draft());
            assert_eq!(
                pane.input(Field::Duration).state.read(cx).value().as_ref(),
                canonical
            );
        });
    });
}

#[gpui::test]
fn late_color_choice_menu_and_input_cannot_retarget_the_next_selection(cx: &mut TestAppContext) {
    let (pane, mut view) = open(cx);
    let operations = Rc::new(RefCell::new(Vec::new()));
    let observed = operations.clone();
    let subscription = view.update(|_, cx| {
        cx.subscribe(&pane, move |_, operation: &ProjectOperation, _| {
            observed.borrow_mut().push(operation.clone());
        })
    });
    let [first, second] = bindings();
    let next = second.properties.id.clone();
    view.update(|window, cx| {
        pane.update(cx, |pane, cx| {
            pane.set_projection(Some(first), false, window, cx);
            set_text(pane, Field::Name, "first draft", window, cx);
            let input = pane.input(Field::Name).state.clone();
            let stale = pane.interaction;
            pane.open_color(stale, window, cx);

            pane.set_projection(Some(second), false, window, cx);
            pane.accept_color(stale, 0x123456, cx);
            pane.choose(
                stale,
                ObjectPropertyEdit::SetTimeBehavior {
                    behavior: TimeBehavior::Repeat,
                },
                cx,
            );
            pane.field_event(Field::Name, &input, &InputEvent::Blur, window, cx);
            assert!(!pane.has_draft());

            let active = pane.interaction;
            pane.choose(
                active,
                ObjectPropertyEdit::SetTimeBehavior {
                    behavior: TimeBehavior::Repeat,
                },
                cx,
            );
        });
    });
    view.run_until_parked();
    let operations = operations.borrow();
    let [ProjectOperation::ObjectProperties(patch)] = operations.as_slice() else {
        panic!("Expected one current operation, got {operations:?}");
    };
    assert_eq!(patch.target, next);
    drop(subscription);
}

#[gpui::test]
fn smpte_is_a_local_format_and_text_uses_the_smpte_parser(cx: &mut TestAppContext) {
    let (pane, mut view) = open(cx);
    let [mut binding, _] = bindings();
    binding.properties.start = ObjectTime {
        beats: 0.,
        time_base: ObjectTimeBase::Time,
    };
    let operations = Rc::new(RefCell::new(Vec::new()));
    let observed = operations.clone();
    let _subscription = view.update(|_, cx| {
        cx.subscribe(&pane, move |_, operation: &ProjectOperation, _| {
            observed.borrow_mut().push(operation.clone());
        })
    });
    view.update(|window, cx| {
        pane.update(cx, |pane, cx| {
            pane.set_projection(Some(binding), false, window, cx);
            let start = pane.input(Field::Start).canonical.clone();
            let end = pane.end.clone();
            pane.choose_format(
                pane.interaction,
                Field::Start,
                ObjectTimeBase::Smpte,
                window,
                cx,
            );
            assert!(pane.input(Field::Start).smpte);
            assert!(!pane.input(Field::Duration).smpte);
            assert_ne!(pane.input(Field::Start).canonical, start);
            assert_ne!(pane.end, end);

            let binding = pane.binding.as_ref().unwrap();
            let draft = binding.format(2., ObjectTimeBase::Smpte, false);
            let expected = binding
                .transport
                .parse_object_time(&draft, ObjectTimeBase::Smpte, false)
                .unwrap();
            set_text(pane, Field::Start, &draft, window, cx);
            let Some(ProjectOperation::ObjectProperties(patch)) = pane.prepare_draft(cx).unwrap()
            else {
                panic!("Expected a start-time operation");
            };
            assert_eq!(
                patch.op,
                ObjectPropertyEdit::SetStart {
                    beats: expected,
                    time_base: ObjectTimeBase::Smpte
                }
            );
            pane.cancel_activity(window, cx);
            pane.choose_format(
                pane.interaction,
                Field::Start,
                ObjectTimeBase::Time,
                window,
                cx,
            );
            assert_eq!(pane.input(Field::Start).canonical, start);
            assert_eq!(pane.end, end);
        });
    });
    view.run_until_parked();
    assert!(operations.borrow().is_empty());
}

#[gpui::test]
fn choosing_smpte_from_beats_requests_a_durable_base_change(cx: &mut TestAppContext) {
    let (pane, mut view) = open(cx);
    let [binding, _] = bindings();
    assert_eq!(binding.properties.start.time_base, ObjectTimeBase::Beats);
    let changes = Rc::new(RefCell::new(Vec::new()));
    let output = changes.clone();
    let _events = view.update(|_, cx| {
        cx.subscribe(&pane, move |_, op: &ProjectOperation, _| {
            output.borrow_mut().push(op.clone())
        })
    });
    view.update(|window, cx| {
        pane.update(cx, |s, cx| {
            s.set_projection(Some(binding), false, window, cx);
            s.choose_format(
                s.interaction,
                Field::Start,
                ObjectTimeBase::Smpte,
                window,
                cx,
            );
        })
    });
    view.run_until_parked();
    let operations = changes.borrow();
    let [ProjectOperation::ObjectProperties(patch)] = operations.as_slice() else {
        panic!("expected one property edit")
    };
    assert!(matches!(
        patch.op,
        ObjectPropertyEdit::SetStart {
            time_base: ObjectTimeBase::Smpte,
            ..
        }
    ));
}
