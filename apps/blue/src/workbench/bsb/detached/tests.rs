use super::{BsbInterface, BsbKind, DetachedKnobs, KnobAction, KnobRequest, Layout, Rc};
use blue_data::project::{ResourceKind, ResourceOrigin, ResourceSource, read_resource_xml};
use gpui_kit::{self as gpui, Modifiers, MouseButton::Left, TestAppContext, point, px};
use std::cell::RefCell;

fn study() -> BsbInterface {
    let xml = include_str!("../../../../../../rust/fixtures/bsb-controls.blue");
    let start = xml.find("<instrument type=").unwrap();
    let end = xml.find("</instrument>").unwrap() + "</instrument>".len();
    read_resource_xml(
        &xml[start..end],
        &ResourceSource {
            kind: ResourceKind::Instrument,
            origin: ResourceOrigin::Library,
            label: "Signal".into(),
            id_prefix: "detached".into(),
        },
    )
    .value
    .unwrap()
    .bsb_interface()
    .unwrap()
    .unwrap()
}

#[gpui::test]
fn nested_knob_emits_once_and_drops_escaped_and_replaced_previews(cx: &mut TestAppContext) {
    crate::test_support::init(cx);
    let interface = study();
    let actions = Rc::new(RefCell::new(Vec::new()));
    let (surface, view) = cx.add_window_view(|_, cx| {
        let log = actions.clone();
        cx.subscribe_self(move |_, event: &KnobRequest, _| {
            log.borrow_mut().push(event.action.clone())
        })
        .detach();
        DetachedKnobs::new(&interface, 0, cx)
    });
    view.update(|window, cx| window.draw(cx).clear(cx));
    let center = view
        .debug_bounds("library-knob-gain-control")
        .unwrap()
        .center();
    assert!(view.debug_bounds("library-knob-amount").is_none());
    let top = center - point(px(0.), px(12.));
    let mods = Modifiers::default();
    view.simulate_mouse_move(center, None, mods);
    view.simulate_mouse_down(center, Left, mods);
    view.simulate_mouse_move(top, Left, mods);
    assert!(actions.borrow().is_empty());
    view.simulate_mouse_up(top, Left, mods);
    view.simulate_keystrokes("end");
    let set = |value| KnobAction::Set {
        widget: "gain-control".into(),
        value,
    };
    assert_eq!(*actions.borrow(), [set(0.5), set(1.)]);
    actions.borrow_mut().clear();

    for replace in [false, true] {
        view.simulate_mouse_down(top, Left, mods);
        view.update(|_, cx| assert!(surface.read(cx).drag.is_some()));
        if replace {
            view.update(|_, cx| surface.update(cx, |s, cx| s.refresh(&interface, 1, cx)));
        } else {
            view.simulate_keystrokes("escape");
        }
        view.update(|_, cx| assert!(surface.read(cx).drag.is_none()));
        view.simulate_mouse_up(top, Left, mods);
        assert!(actions.borrow().is_empty());
    }
}

#[gpui::test]
fn automation_and_missing_bindings_remove_the_knob_from_input(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui::init(cx);
        let mut layout = Layout::new(&study(), cx);
        let initial = DetachedKnobs::stops(&layout, cx);
        assert_eq!(initial.len(), 1);
        let index = initial[0].index;
        for automated in [true, false] {
            let BsbKind::Knob { binding, .. } = &mut layout.items[index].widget.kind else {
                panic!("gain should be a knob")
            };
            binding.automation_enabled = automated;
            if !automated {
                binding.parameter_id = None;
            }
            assert!(DetachedKnobs::stops(&layout, cx).is_empty());
        }
    });
}
