use super::*;
use crate::workbench::bsb::layout::SliderRects;
use blue_data::project::{BsbAxis, BsbBankSlider, BsbBinding, BsbBindingLock, BsbFont, BsbWidget};

const BODY: Rect = Rect {
    x: 10.,
    y: 20.,
    w: 94.,
    h: 94.,
};

fn binding(lock: Option<BsbBindingLock>) -> BsbBinding {
    BsbBinding {
        name: String::new(),
        parameter_id: None,
        automation_allowed: true,
        automation_enabled: lock == Some(BsbBindingLock::Automated),
        fixed_value: None,
        parameter_resolution: None,
        lock,
    }
}

fn placed(kind: BsbKind) -> Placed {
    Placed {
        widget: BsbWidget {
            id: "control".into(),
            name: String::new(),
            x: BODY.x as i64,
            y: BODY.y as i64,
            comment: String::new(),
            kind,
        },
        outer: Rect { h: 124., ..BODY },
        body: BODY,
        label: None,
        value: Some(Rect {
            y: 114.,
            h: 30.,
            ..BODY
        }),
        sliders: Vec::new(),
        text: Vec::new(),
    }
}

fn slider(orientation: BsbOrientation, current: f64, resolution: f64) -> Placed {
    placed(BsbKind::Slider {
        min: 0.,
        max: 1.08,
        value: current,
        orientation,
        length: 94,
        resolution: BsbResolution {
            text: resolution.to_string(),
            value: resolution,
        },
        randomizable: false,
        value_display_enabled: true,
        binding: binding(None),
    })
}

fn knob() -> Placed {
    placed(BsbKind::Knob {
        min: 0.,
        max: 1.,
        value: 0.2,
        width: 94,
        label: String::new(),
        label_enabled: false,
        font: BsbFont {
            name: String::new(),
            size: 12.,
            style: 0,
        },
        randomizable: false,
        value_display_enabled: true,
        binding: binding(None),
    })
}

fn bank_member(id: &str, lock: Option<BsbBindingLock>) -> BsbBankSlider {
    BsbBankSlider {
        id: id.into(),
        name: String::new(),
        x: 0,
        y: 0,
        comment: String::new(),
        length: 94,
        value: 0.25,
        randomizable: false,
        value_display_enabled: true,
        automation_allowed: true,
        parameter_name: String::new(),
        binding: binding(lock),
    }
}

fn scalar(edit: Option<BsbEdit>) -> f64 {
    let Some(BsbEdit::SetValue { widget, value }) = edit else {
        panic!("expected a scalar edit, got {edit:?}");
    };
    assert_eq!(widget, "control");
    value
}

fn xy(edit: Option<BsbEdit>) -> (f64, f64) {
    let Some(BsbEdit::SetXy { widget, x, y }) = edit else {
        panic!("expected a pad edit, got {edit:?}");
    };
    assert_eq!(widget, "control");
    (x, y)
}

#[test]
fn dial_uses_the_visible_arc_and_retains_the_preview_in_the_gap() {
    let mut item = knob();
    assert_eq!(regions(&item), vec![(0, BODY)]);
    assert_eq!(scalar(pointer(&mut item, 0, (57., 40.))), 0.5);
    assert!(pointer(&mut item, 0, (57., 180.)).is_none());
    assert_eq!(scalar(key(&item, 0, "left", false)), 0.49);
    assert_eq!(scalar(key(&item, 0, "up", true)), 0.6);
    assert_eq!(scalar(key(&item, 0, "pageup", false)), 0.6);
    assert_eq!(scalar(key(&item, 0, "home", false)), 0.);
    assert_eq!(scalar(key(&item, 0, "end", false)), 1.);
    assert!(key(&item, 1, "up", false).is_none());
    assert!(key(&item, 0, "space", false).is_none());
}

#[test]
fn slider_pointer_uses_thumb_centres_and_clamps_to_authored_endpoints() {
    let mut horizontal = slider(BsbOrientation::Horizontal, 0.23, 0.1);
    let mut vertical = slider(BsbOrientation::Vertical, 0.23, 0.1);
    assert_eq!(regions(&horizontal), vec![(0, BODY)]);
    assert_eq!(regions(&vertical), vec![(0, BODY)]);
    assert_eq!(scalar(pointer(&mut horizontal, 0, (57., 60.))), 0.5);
    assert_eq!(scalar(pointer(&mut vertical, 0, (40., 67.))), 0.5);
    assert_eq!(scalar(pointer(&mut horizontal, 0, (17., 60.))), 0.);
    assert_eq!(scalar(pointer(&mut horizontal, 0, (97., 60.))), 1.08);
    assert_eq!(scalar(pointer(&mut vertical, 0, (40., -300.))), 1.08);
    assert_eq!(scalar(pointer(&mut vertical, 0, (40., 107.))), 0.);
    assert!(pointer(&mut vertical, 0, (f32::NAN, 30.)).is_none());
}

#[test]
fn slider_input_selects_the_nearest_step_before_model_snapping() {
    let eighths = BsbResolution {
        text: "0.125".into(),
        value: 0.125,
    };
    // First horizontal bank rail in bsb-controls.blue at canvas (323, 174).
    let click = 41. / 86.;
    assert_eq!(eighths.snap_slider(click, 0., 1.), Some(0.375));
    assert_eq!(slider_value(click, 0., 1., &eighths), Some(0.5));
    assert_eq!(slider_value(0.436, 0., 1., &eighths), Some(0.375));
    assert_eq!(slider_value(0.4375, 0., 1., &eighths), Some(0.5));

    let quarters = BsbResolution {
        text: "0.25".into(),
        value: 0.25,
    };
    // With a nonzero minimum the renderer submits 0.63, which the model
    // snaps to the nearest accepted value on its own exact grid.
    assert_eq!(round_fixed(0.625, 2), 0.63);
    assert_eq!(round_fixed(-0.625, 2), -0.63);
    assert_eq!(quarters.snap_slider(0.51, 0.125, 1.), Some(0.375));
    assert_eq!(slider_value(0.51, 0.125, 1., &quarters), Some(0.625));
    assert_eq!(quarters.snap_slider(0.625, 0.125, 1.), Some(0.625));

    let tenths = BsbResolution {
        text: "0.1".into(),
        value: 0.1,
    };
    // Renderer rounding to 0.2 can change which grid value the model stores.
    assert_eq!(slider_value(0.145, 0.05, 1., &tenths), Some(0.25));
}

#[test]
fn keyboard_snaps_from_offstep_values_and_keeps_the_maximum_reachable() {
    let item = slider(BsbOrientation::Horizontal, 0.32, 0.25);
    assert_eq!(scalar(key(&item, 0, "right", false)), 0.5);
    assert_eq!(scalar(key(&item, 0, "down", false)), 0.);
    assert_eq!(scalar(key(&item, 0, "end", false)), 1.08);
    assert_eq!(scalar(key(&item, 0, "pageup", false)), 1.08);
    assert_eq!(scalar(key(&item, 0, "pagedown", false)), 0.);

    let eighths = slider(BsbOrientation::Vertical, 0.32, 0.125);
    assert_eq!(scalar(key(&eighths, 0, "up", false)), 0.5);

    let continuous = slider(BsbOrientation::Vertical, 0.3, -1.);
    assert_eq!(scalar(key(&continuous, 0, "up", false)), 0.3108);
}

#[test]
fn bank_regions_leave_locked_members_out_without_renumbering() {
    for orientation in [BsbOrientation::Horizontal, BsbOrientation::Vertical] {
        let mut item = placed(BsbKind::SliderBank {
            min: 0.,
            max: 1.,
            orientation,
            length: 94,
            gap: 5,
            resolution: BsbResolution {
                text: "0.125".into(),
                value: 0.125,
            },
            randomizable: false,
            value_display_enabled: true,
            automation_allowed: true,
            parameter_name: String::new(),
            sliders: vec![
                bank_member("first", Some(BsbBindingLock::Automated)),
                bank_member("second", None),
            ],
        });
        let second = match orientation {
            BsbOrientation::Horizontal => Rect { y: 119., ..BODY },
            BsbOrientation::Vertical => Rect { x: 109., ..BODY },
        };
        item.body = Rect {
            w: second.x - BODY.x + second.w - 1.,
            h: second.y - BODY.y + second.h - 1.,
            ..BODY
        };
        item.sliders = [BODY, second]
            .into_iter()
            .map(|body| SliderRects {
                outer: Rect {
                    w: body.w + 50.,
                    ..body
                },
                body,
                value: Some(Rect {
                    x: body.x + body.w,
                    w: 50.,
                    ..body
                }),
            })
            .collect();
        let hit = Rect {
            w: second.w - 1.,
            h: second.h - 1.,
            ..second
        };
        assert_eq!(regions(&item), vec![(1, hit)]);
        assert!(pointer(&mut item, 0, (20., 50.)).is_none());
        assert!(key(&item, 0, "up", false).is_none());
        assert!(key(&item, 2, "up", false).is_none());
        let midpoint = match orientation {
            BsbOrientation::Horizontal => (second.x + 42., second.y + second.h / 2.),
            BsbOrientation::Vertical => (second.x + second.w / 2., second.y + 52.),
        };
        let edit = pointer(&mut item, 1, midpoint);
        assert!(
            matches!(edit, Some(BsbEdit::SetSlider { widget, index: 1, value: 0.5 }) if widget == "control")
        );
        let BsbKind::SliderBank { sliders, .. } = &item.widget.kind else {
            panic!("expected a bank");
        };
        assert_eq!((sliders[0].value, sliders[1].value), (0.25, 0.5));
        assert!(matches!(
            key(&item, 1, "up", false),
            Some(BsbEdit::SetSlider {
                index: 1,
                value: 0.625,
                ..
            })
        ));
    }
}

#[test]
fn pad_uses_screen_axes_and_refuses_partially_locked_pairs() {
    let x = |value| {
        Some(BsbEdit::SetX {
            widget: "control".into(),
            value,
        })
    };
    let y = |value| {
        Some(BsbEdit::SetY {
            widget: "control".into(),
            value,
        })
    };
    let mut item = placed(BsbKind::XyController {
        x_axis: BsbAxis {
            min: -1.,
            max: 1.,
            value: 0.,
            binding: binding(None),
        },
        y_axis: BsbAxis {
            min: 10.,
            max: 30.,
            value: 20.,
            binding: binding(None),
        },
        width: 94,
        height: 94,
        randomizable: false,
        value_display_enabled: true,
        parameter_name: String::new(),
    });
    item.widget.name = "control".into();
    assert_eq!(regions(&item), vec![(0, BODY), (1, BODY)]);
    assert_eq!(xy(pointer(&mut item, 0, (-30., 250.))), (-1., 30.));
    assert_eq!(xy(pointer(&mut item, 0, (57., 67.))), (0., 20.));
    assert_eq!(focus_label(&item, 0), "control X");
    assert_eq!(focus_label(&item, 1), "control Y");
    assert_eq!(key(&item, 0, "right", false), x(0.02));
    assert_eq!(key(&item, 0, "home", false), x(-1.));
    assert_eq!(key(&item, 0, "pageup", false), x(0.2));
    assert_eq!(key(&item, 1, "up", false), y(20.2));
    assert_eq!(key(&item, 1, "down", true), y(18.));
    assert_eq!(key(&item, 1, "end", false), y(30.));
    assert_eq!(key(&item, 1, "pagedown", false), y(18.));
    assert!(key(&item, 0, "up", false).is_none());
    assert!(key(&item, 1, "left", false).is_none());

    let BsbKind::XyController { y_axis, .. } = &mut item.widget.kind else {
        panic!("expected a pad");
    };
    y_axis.binding.lock = Some(BsbBindingLock::Ambiguous);
    assert_eq!(regions(&item), vec![(0, BODY)]);
    assert!(pointer(&mut item, 0, (10., 20.)).is_none());
    assert_eq!(key(&item, 0, "right", false), x(0.02));
    assert!(key(&item, 1, "up", false).is_none());
}
