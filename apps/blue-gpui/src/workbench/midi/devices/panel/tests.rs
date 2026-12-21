use super::{Panel, Scan, Scope, Stamp, device_labels};
use crate::test_support::{SINE, open_score};
use gpui_kit::{self as gpui, AppContext, TestAppContext};

#[test]
fn duplicate_device_names_get_short_scan_local_ordinals() {
    assert_eq!(
        device_labels(["Piano", "Piano", "Piano (1)"].into_iter()),
        ["Piano (2)", "Piano (3)", "Piano (1)"]
    );
    assert_eq!(
        device_labels(["Controller", "Keyboard", "Controller", "Controller"].into_iter()),
        [
            "Controller (1)",
            "Keyboard",
            "Controller (2)",
            "Controller (3)"
        ]
    );
}

#[gpui::test]
fn cancelled_and_superseded_device_scans_cannot_retire_the_current_scan(cx: &mut TestAppContext) {
    let (_dir, owner, mut view) = open_score(cx, SINE, true);
    view.update(|window, cx| {
        let scope = Scope {
            stamp: Stamp {
                document: "current".into(),
                revision: 1,
                prompt: None,
            },
            host: window.window_handle(),
            root: owner.entity_id(),
        };
        let panel = cx.new(|_| Panel::default());
        panel.update(cx, |panel, cx| {
            let mut previous = scope.clone();
            previous.stamp.revision = 0;
            panel.scan = Some(Scan {
                scope: previous.clone(),
                _activation: cx.observe_window_activation(window, |_, _, _| {}),
            });
            panel.scan_id = 1;
            assert!(panel.retire_scan(1, &previous));
            assert!(!panel.retire_scan(1, &previous));

            panel.scan = Some(Scan {
                scope: scope.clone(),
                _activation: cx.observe_window_activation(window, |_, _, _| {}),
            });
            panel.scan_id = 2;
            assert!(!panel.retire_scan(1, &scope));
            assert!(!panel.retire_scan(2, &previous));
            assert_eq!(panel.scan_scope(), Some(&scope));
            assert!(panel.retire_scan(2, &scope));
            assert!(!panel.current_menu(1));
            assert!(panel.current_menu(2));

            let disabled =
                serde_json::from_str(r#"{"coremidi:12":{"name":"Piano","enabled":false}}"#)
                    .unwrap();
            assert!(panel.update_preferences(disabled));
            assert!(!panel.current_menu(2));
            assert!(panel.sources(&scope).is_empty());
            assert!(panel.update_preferences(Default::default()));
            assert!(!panel.current_menu(2));
            assert!(!panel.update_preferences(Default::default()));
        });
    });
}
