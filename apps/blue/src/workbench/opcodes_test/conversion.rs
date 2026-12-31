use super::*;
use gpui_kit::component::WindowExt;
use std::sync::atomic::Ordering;

#[gpui::test]
fn opcode_style_picker_converts_only_the_selected_overload_and_replays(cx: &mut TestAppContext) {
    let (w, mut v) = Workspace::open(cx);
    let initial = w.state(cx);
    click(&mut v, "opcode-row-0");
    click(&mut v, "opcode-style");
    click(&mut v, "opcode-style-modern");
    let converted = w.state(cx);
    assert_eq!(converted.revision, initial.revision + 1);
    assert_eq!(converted.opcodes[1], initial.opcodes[1]);
    assert_eq!(converted.opcodes[0].id, initial.opcodes[0].id);
    assert_eq!(converted.opcodes[0].style, "MODERN");
    assert_eq!(converted.opcodes[0].inputs, "aSignal, kGain");
    assert_eq!(
        converted.opcodes[0].code,
        "aScaled = aSignal * kGain\nxout aScaled"
    );
    assert_eq!(w.visible(cx), converted.opcodes[0].code);
    v.dispatch_action(crate::UndoProject);
    v.run_until_parked();
    assert_eq!(w.state(cx).opcodes, initial.opcodes);
    assert_eq!(w.visible(cx), initial.opcodes[0].code);
    v.dispatch_action(crate::RedoProject);
    v.run_until_parked();
    assert_eq!(w.state(cx).opcodes, converted.opcodes);
    click(&mut v, "opcode-style");
    click(&mut v, "opcode-style-classic");
    let back = w.state(cx);
    assert_eq!(back.opcodes[0].style, "CLASSIC");
    assert_eq!(back.opcodes[0].inputs, "ak");
    assert!(back.opcodes[0].code.contains("xin"));
}

#[gpui::test]
fn opcode_preview_formats_a_pending_body_and_never_starts_or_cancels_playback(
    cx: &mut TestAppContext,
) {
    let (w, mut v) = Workspace::open(cx);
    let initial = w.state(cx);
    click(&mut v, "opcode-row-1");
    let run = v.update(|_, cx| {
        w.shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    w.edit(&mut v, BODY);
    click(&mut v, "opcode-test");
    let source = v.update(|window, cx| {
        assert!(window.has_active_dialog(cx));
        let editor = w.panel.read(cx).preview_editor(window, cx).unwrap();
        editor.read(cx).value().to_string()
    });
    assert_eq!(
        source,
        "opcode AdjustLevel(kLevel, kOffset):k\n    kAdjusted = kLevel - kOffset\n    \txout kAdjusted\nendop"
    );
    // A Window command from another frame cannot steal the modal's focus.
    v.update(|window, cx| {
        w.shell.update(cx, |owner, cx| {
            owner.activate_panel(PanelKey::Opcodes, window, cx)
        })
    });
    v.simulate_keystrokes("escape");
    v.run_until_parked();
    v.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    assert_eq!(w.state(cx), initial);
    assert_eq!(w.visible(cx), BODY);
    assert!(cx.read(|cx| w.panel.read(cx).dirty(cx)));
    assert!(!run.load(Ordering::Acquire));
}

#[gpui::test]
fn opcode_style_request_with_an_unapplied_draft_preserves_redo(cx: &mut TestAppContext) {
    let (w, mut v) = Workspace::open(cx);
    click(&mut v, "opcode-row-1");
    w.edit(&mut v, BODY);
    v.dispatch_action(crate::ApplyProject);
    v.run_until_parked();
    v.dispatch_action(crate::UndoProject);
    v.run_until_parked();
    let before = w.state(cx);
    w.edit(&mut v, "pending");
    click(&mut v, "opcode-style");
    click(&mut v, "opcode-style-classic");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    v.run_until_parked();
    assert_eq!(w.visible(cx), "pending");
    assert_eq!(w.state(cx), before);
    assert!(cx.read(|cx| w.project.read(cx).history().unwrap().redo_label().is_some()));
}

#[gpui::test]
fn opcode_floating_preview_is_read_only_and_closes_in_its_own_frame(cx: &mut TestAppContext) {
    let (w, mut main) = Workspace::open(cx);
    let original = w.state(cx);
    click(&mut main, "opcode-row-0");
    let panel = main.update(|window, cx| {
        w.shell.update(cx, |owner, cx| {
            let panel = owner
                .pane_for(PanelKey::Opcodes, cx)
                .unwrap()
                .entity_id()
                .into();
            owner.float_panels(panel, false, window, cx);
            panel
        })
    });
    main.run_until_parked();
    let host = cx.read(|cx| w.shell.read(cx).frames.host(panel).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.simulate_resize(size(px(900.), px(650.)));
    child.run_until_parked();
    click(&mut child, "opcode-test");
    main.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    let preview = child.update(|window, cx| w.panel.read(cx).preview_editor(window, cx).unwrap());
    click(&mut child, "opcode-preview-code");
    child.simulate_keystrokes("a b c");
    child.run_until_parked();
    assert_eq!(
        cx.read(|cx| preview.read(cx).value().to_string()),
        original.opcodes[0].source()
    );
    click(&mut child, "opcode-preview-close");
    child.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    assert_eq!(w.state(cx), original);

    w.edit(&mut child, BODY);
    click(&mut child, "opcode-test");
    main.simulate_keystrokes(PanelKey::Opcodes.shortcut().unwrap());
    main.run_until_parked();
    child.simulate_keystrokes("escape");
    child.run_until_parked();
    child.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    assert_eq!(w.visible(cx), BODY);
    assert!(cx.read(|cx| w.panel.read(cx).dirty(cx)));

    click(&mut child, "opcode-test");
    main.dispatch_action(crate::DiscardProject);
    main.run_until_parked();
    child.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    assert_eq!(w.visible(cx), original.opcodes[0].code);
    assert_eq!(w.state(cx), original);
}
