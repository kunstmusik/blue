//! Deliver callbacks after their captured presentation or revision has expired.
use super::{Chain, MixerEdit, MixerPanel, MixerTap, PanelId, PanelKey, Request, Scope, Workbench};
use crate::test_support::open_score;
use crate::workbench::mixer_test::linked_study_xml;
use gpui_kit::{
    self as gpui, AppContext as _, Entity, TestAppContext, VisualTestContext, component::Root, px,
    size,
};

fn open_floating(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<MixerPanel>,
    PanelId,
    VisualTestContext,
    VisualTestContext,
) {
    let (dir, shell, mut main) = open_score(cx, &linked_study_xml(), true);
    main.update(|window, _| window.activate_window());
    main.dispatch_action(crate::ShowMixer);
    main.run_until_parked();
    let (panel, id) = main.update(|w, cx| {
        shell.update(cx, |wb, cx| {
            let panel = wb.mixer.clone().unwrap();
            let id = wb.pane_for(PanelKey::Mixer, cx).unwrap().entity_id().into();
            wb.float_panels(id, false, w, cx);
            (panel, id)
        })
    });
    main.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.simulate_resize(size(px(1000.), px(650.)));
    child.update(|w, _| w.activate_window());
    child.run_until_parked();
    (dir, shell, panel, id, main, child)
}

fn meter_setting(panel: &Entity<MixerPanel>, view: &mut VisualTestContext) -> Request {
    view.update(|window, cx| {
        let panel = panel.read(cx);
        let scope = Scope::new(panel, window, cx).unwrap();
        Request::new(
            panel,
            &scope,
            MixerEdit::SetMetersEnabled { enabled: true },
            None,
        )
    })
}

#[gpui::test]
fn mixer_request_from_a_replaced_frame_cannot_publish(cx: &mut TestAppContext) {
    let (_dir, shell, panel, id, main, mut child) = open_floating(cx);
    let request = meter_setting(&panel, &mut child);
    let expected = child.update(|window, cx| {
        let expected = panel.update(cx, |panel, cx| {
            let chain = Chain {
                channel: 4,
                tap: MixerTap::Pre,
            };
            let state = panel.state.as_ref().unwrap();
            let before = state.mixer.clone();
            let target = before.channels[chain.channel].pre[0].id.clone();
            panel.select(chain, Some(&target), window, cx);
            panel.transfer(
                chain,
                &request.scope,
                super::clipboard::Action::Cut,
                window,
                cx,
            );
            panel.new_effect(chain, &request.scope, window, cx);
            before
        });
        window.replace_root(cx, |window, cx| {
            let view = cx.new(|cx| crate::welcome::Welcome::new(window, cx));
            Root::new(view, window, cx)
        });
        let owner = shell.read(cx);
        assert!(owner.active_panel(id, cx));
        assert!(
            request
                .scope
                .live(panel.read(cx), owner.panel_window(id, cx), cx)
        );
        assert!(!request.scope.matches_host(panel.read(cx), window, cx));
        panel.update(cx, |_, cx| cx.emit(request));
        expected
    });
    main.run_until_parked();
    assert!(!cx.has_pending_prompt());
    assert!(child.debug_bounds("effect-definition-fields").is_none());
    cx.read(|cx| {
        let project = panel.read(cx).project.read(cx);
        assert!(project.history().unwrap().undo_label().is_none());
        assert_eq!(
            project.history().unwrap().document().mixer_snapshot(),
            expected
        );
        assert!(project.mixer_clipboard().is_none());
    });
}

#[gpui::test]
fn queued_mixer_control_from_before_docking_leaves_the_new_field_and_redo_intact(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, panel, id, mut main, mut child) = open_floating(cx);
    let request = meter_setting(&panel, &mut child);
    child.update(|_, cx| panel.update(cx, |_, cx| cx.emit(request.clone())));
    child.run_until_parked();
    child.dispatch_action(crate::UndoProject);
    child.run_until_parked();
    main.update(|w, cx| shell.update(cx, |wb, cx| wb.dock_floating(id, false, w, cx)));
    main.run_until_parked();
    main.update(|window, _| window.activate_window());
    main.dispatch_action(crate::ShowMixer);
    main.run_until_parked();
    main.update(|window, cx| {
        panel.update(cx, |panel, cx| {
            let scope = Scope::new(panel, window, cx).unwrap();
            panel.start_extra_render_time_draft(&scope, window, cx);
        });
    });
    main.simulate_input("2.5");
    main.run_until_parked();
    main.update(|_, cx| panel.update(cx, |_, cx| cx.emit(request)));
    main.run_until_parked();
    cx.read(|cx| {
        let panel = panel.read(cx);
        assert_eq!(
            panel.draft.as_ref().unwrap().input.value(cx).as_ref(),
            "2.5"
        );
        let history = panel.project.read(cx).history().unwrap();
        assert_eq!(
            history.redo_label(),
            Some(MixerEdit::SetMetersEnabled { enabled: true }.label())
        );
        assert!(history.undo_label().is_none());
        assert_eq!(history.document().mixer_snapshot().extra_render_time, 0.);
    });
    main.simulate_keystrokes("escape");
    main.run_until_parked();
    main.dispatch_action(crate::RedoProject);
    main.run_until_parked();
    cx.read(|cx| {
        let panel = panel.read(cx);
        assert!(panel.draft.is_none());
        let history = panel.project.read(cx).history().unwrap();
        assert!(history.document().mixer_snapshot().meters_enabled);
        assert!(history.redo_label().is_none());
    });
}

#[gpui::test]
fn same_revision_mixer_request_does_not_touch_a_new_field(cx: &mut TestAppContext) {
    let (_dir, _, panel, _, _main, mut child) = open_floating(cx);
    for value in ["2.5", "invalid"] {
        let request = meter_setting(&panel, &mut child);
        child.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                let scope = Scope::new(panel, window, cx).unwrap();
                panel.start_extra_render_time_draft(&scope, window, cx);
            });
        });
        child.simulate_input(value);
        child.run_until_parked();
        child.update(|_, cx| panel.update(cx, |_, cx| cx.emit(request)));
        child.run_until_parked();
        cx.read(|cx| {
            let panel = panel.read(cx);
            assert_eq!(
                panel.draft.as_ref().unwrap().input.value(cx).as_ref(),
                value
            );
            let history = panel.project.read(cx).history().unwrap();
            assert!(history.undo_label().is_none());
            assert!(!history.document().mixer_snapshot().meters_enabled);
        });
        child.simulate_keystrokes("escape");
        child.run_until_parked();
    }
}

#[gpui::test]
fn queued_send_rejection_clears_its_own_pending_dialog(cx: &mut TestAppContext) {
    let (_dir, shell, panel, _, _main, mut child) = open_floating(cx);
    let chain = Chain {
        channel: 0,
        tap: MixerTap::Pre,
    };
    let entry =
        cx.read(|cx| panel.read(cx).state.as_ref().unwrap().mixer.channels[0].pre[0].clone());
    child.update(|window, cx| {
        panel.update(cx, |panel, cx| {
            let scope = Scope::new(panel, window, cx).unwrap();
            panel.open_send_editor(&scope, chain, &entry.id, window, cx);
        })
    });
    child.run_until_parked();
    child.update(|window, cx| {
        let scope = Scope::new(panel.read(cx), window, cx).unwrap();
        panel.update(cx, |panel, cx| {
            panel.test_queue_send_amount(entry.id.clone(), 0.4, window, cx)
        });
        shell.update(cx, |shell, cx| {
            assert!(
                shell.run_project_command(
                    scope
                        .operation(MixerEdit::SetMetersEnabled { enabled: true })
                        .into(),
                    window,
                    cx,
                )
            )
        });
    });
    child.run_until_parked();
    cx.read(|cx| {
        let panel = panel.read(cx);
        assert!(panel.send_dialog.is_none());
        let history = panel.project.read(cx).history().unwrap();
        assert_eq!(
            history.document().mixer_snapshot().channels[0].pre[0],
            entry
        );
        assert_eq!(history.undo_label(), Some("Enable Mixer Meters"));
    });
}

#[gpui::test]
fn queued_effect_editors_leave_new_mixer_fields_and_redo_intact(cx: &mut TestAppContext) {
    let (_dir, _, panel, _, _main, mut child) = open_floating(cx);
    let request = meter_setting(&panel, &mut child);
    child.update(|_, cx| panel.update(cx, |_, cx| cx.emit(request)));
    child.run_until_parked();
    child.dispatch_action(crate::UndoProject);
    child.run_until_parked();

    for (open_definition, value) in [
        (true, "2.5"),
        (true, "invalid"),
        (false, "2.5"),
        (false, "invalid"),
    ] {
        child.update(|window, cx| {
            panel.update(cx, |panel, cx| {
                let scope = Scope::new(panel, window, cx).unwrap();
                let chain = Chain {
                    channel: 4,
                    tap: MixerTap::Pre,
                };
                if open_definition {
                    let target = panel.state.as_ref().unwrap().mixer.channels[4].pre[0]
                        .id
                        .clone();
                    cx.emit(super::OpenEffect {
                        view: super::EffectView::Definition,
                        target,
                        scope: scope.clone(),
                        input: panel.draft_id(),
                    });
                } else {
                    panel.new_effect(chain, &scope, window, cx);
                }
                // Mount the replacement before the request subscription runs.
                panel.start_extra_render_time_draft(&scope, window, cx);
                let input = panel.draft.as_ref().unwrap().input.as_input().unwrap();
                input.update(cx, |input, cx| input.set_value(value, window, cx));
            });
        });
        child.run_until_parked();
        assert!(child.debug_bounds("effect-definition-fields").is_none());
        cx.read(|cx| {
            let panel = panel.read(cx);
            assert_eq!(
                panel.draft.as_ref().unwrap().input.value(cx).as_ref(),
                value
            );
            let history = panel.project.read(cx).history().unwrap();
            assert_eq!(history.redo_label(), Some("Enable Mixer Meters"));
            assert!(history.undo_label().is_none());
            assert_eq!(history.document().mixer_snapshot().extra_render_time, 0.);
        });
        child.simulate_keystrokes("escape");
        child.run_until_parked();
    }
}
