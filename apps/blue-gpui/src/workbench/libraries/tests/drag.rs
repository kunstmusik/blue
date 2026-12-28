//! Pause completed SQLite reads at the UI boundary, without timing assumptions.
mod peer;

use super::{Libraries, LibraryType, Node, Profile, setup};
use crate::workbench::{
    libraries::ReplyGate,
    library_transfer::{self, ProjectDrag, Transfer},
};
use blue_host::libraries::Client;
use gpui_kit::{self as gpui, Entity, TestAppContext, VisualTestContext};

fn voices() -> (tempfile::TempDir, Profile, [Node; 2]) {
    let dir = tempfile::tempdir().unwrap();
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut client, _) = Client::open(&profile, std::sync::Arc::default()).unwrap();
    let root = client.get_root(LibraryType::Instrument).unwrap();
    let nodes = ["Voice A", "Voice B"].map(|name| client.create_item(
        LibraryType::Instrument, &root.id, name,
        &format!(r#"<instrument type="blue.orchestra.GenericInstrument"><name>{name}</name><instrumentText>out 0</instrumentText></instrument>"#),
    ).unwrap());
    client.close().unwrap();
    (dir, profile, nodes)
}

pub(super) fn source(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<Libraries>,
    VisualTestContext,
    [Node; 2],
) {
    let (dir, profile, nodes) = voices();
    let (panel, mut view) = setup(cx);
    view.update(|window, cx| {
        panel.update(cx, |this, cx| {
            this.use_disposable(profile);
            this.set_query("Voice".into(), cx);
            this.activate(window, cx);
        })
    });
    view.run_until_parked();
    view.update(|window, cx| {
        panel.update(cx, |this, cx| {
            assert_eq!(this.rows.len(), 2);
            let index = this
                .rows
                .iter()
                .position(|row| row.id() == nodes[0].id)
                .unwrap();
            this.select(index);
            window.focus(&this.focus, cx);
            cx.notify();
        })
    });
    view.run_until_parked();
    (dir, panel, view, nodes)
}

fn drag(view: &mut VisualTestContext, panel: &Entity<Libraries>, node: &Node) -> ProjectDrag {
    view.update(|window, cx| {
        let drag = panel.read(cx).item_drag(node, panel.downgrade());
        let _preview = drag.start(Default::default(), window, cx);
        drag
    })
}

pub(super) fn gate_next(view: &mut VisualTestContext, panel: &Entity<Libraries>) -> ReplyGate {
    let gate = ReplyGate::default();
    view.update(|_, cx| {
        panel.update(cx, |this, _| {
            this.worker.as_mut().unwrap().gate = Some(gate.clone())
        })
    });
    gate
}

fn hover(view: &mut VisualTestContext, panel: &Entity<Libraries>, node: &Node) {
    view.update(|_, cx| panel.update(cx, |this, cx| this.hover_item(node, cx)));
    view.run_until_parked();
}

fn copy(view: &mut VisualTestContext) {
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-c"
    });
    view.run_until_parked();
    assert!(view.debug_bounds("library-organization-status").is_some());
}

#[gpui::test]
fn cold_drag_never_arms_late_and_keyboard_copy_is_independent(cx: &mut TestAppContext) {
    let (_dir, panel, mut view, [a, b]) = source(cx);
    let first = gate_next(&mut view, &panel);
    hover(&mut view, &panel, &a);
    first.verify_ui_progress(cx);
    let cold = drag(&mut view, &panel, &a);
    assert_eq!(cold.rejection(), Some("Loading. Retry drag or use Copy."));
    assert!(cold.transfer().is_none());

    let pending = gate_next(&mut view, &panel);
    copy(&mut view);
    pending.verify_ui_progress(cx);
    assert!(cx.read(|cx| library_transfer::current(cx).is_none()));
    hover(&mut view, &panel, &b);
    let warm = drag(&mut view, &panel, &b);
    assert_eq!(warm.transfer().unwrap().name, b.display_name);
    first.release();
    pending.release();
    view.run_until_parked();
    assert!(cold.transfer().is_none());
    assert!(view.debug_bounds("library-organization-status").is_none());
    cx.read(|cx| {
        assert_eq!(library_transfer::current(cx).unwrap().name, a.display_name);
        assert!(panel.read(cx).organization.cached(&b).is_some());
        assert!(library_transfer::drag_value(&warm, cx).is_some());
    });
    view.update(|_, cx| panel.update(cx, |this, cx| this.refresh(cx)));
    view.run_until_parked();
    cx.read(|cx| {
        assert!(library_transfer::drag_value(&warm, cx).is_none());
        assert!(!warm.transfer().unwrap().valid(cx));
        assert_eq!(library_transfer::current(cx).unwrap().name, a.display_name);
    });
}

#[gpui::test]
fn return_to_same_row_rejects_the_first_hover_reply(cx: &mut TestAppContext) {
    let (_dir, panel, mut view, [a, b]) = source(cx);
    let first = gate_next(&mut view, &panel);
    hover(&mut view, &panel, &a);
    hover(&mut view, &panel, &b);
    let last = gate_next(&mut view, &panel);
    hover(&mut view, &panel, &a);
    first.release();
    view.run_until_parked();
    assert!(drag(&mut view, &panel, &a).transfer().is_none());
    last.release();
    view.run_until_parked();
    assert_eq!(
        drag(&mut view, &panel, &a).transfer().unwrap().name,
        a.display_name
    );
}

#[gpui::test]
fn escape_or_newer_clipboard_discards_pending_copy(cx: &mut TestAppContext) {
    let (_dir, panel, mut view, _) = source(cx);
    let cancelled = gate_next(&mut view, &panel);
    copy(&mut view);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(view.debug_bounds("library-organization-status").is_none());
    cancelled.release();
    view.run_until_parked();
    assert!(cx.read(|cx| library_transfer::current(cx).is_none()
        && !library_transfer::allows_score_clipboard("score", cx)));

    let old = gate_next(&mut view, &panel);
    copy(&mut view);
    cx.update(|cx| {
        library_transfer::copy(
            Transfer::detached(LibraryType::Effect, "Later".into(), "<effect/>".into()),
            cx,
        )
    });
    view.run_until_parked();
    assert!(view.debug_bounds("library-organization-status").is_none());
    old.release();
    view.run_until_parked();
    assert!(view.debug_bounds("library-organization-status").is_none());
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-v"
    } else {
        "ctrl-v"
    });
    view.run_until_parked();
    cx.read(|cx| {
        assert_eq!(library_transfer::current(cx).unwrap().name, "Later");
        assert!(!panel.read(cx).organization_busy());
    });
}

#[gpui::test]
fn editing_the_source_invalidates_a_resolved_drag_and_blocks_a_new_one(cx: &mut TestAppContext) {
    let (_dir, profile, [voice, _]) = voices();
    let (_project, shell, mut view) =
        crate::test_support::open_score(cx, crate::test_support::SINE, true);
    let panel = cx.read(|cx| shell.read(cx).library_panels().unwrap().user.clone());
    view.update(|_, cx| {
        panel.update(cx, |this, cx| {
            this.use_disposable(profile);
            this.set_query("Voice".into(), cx);
        })
    });
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    view.update(|_, cx| panel.update(cx, |this, cx| this.open_row(&voice.id, cx)));
    view.run_until_parked();
    let warm = drag(&mut view, &panel, &voice);
    assert!(cx.read(|cx| library_transfer::drag_value(&warm, cx).is_some()));
    super::click_organization(&mut view, "library-item-tab-comments");
    super::click_organization(&mut view, "library-editor-comments");
    view.simulate_input("Unsaved notes");
    view.run_until_parked();
    assert!(cx.read(|cx| library_transfer::drag_value(&warm, cx).is_none()));
    assert_eq!(
        drag(&mut view, &panel, &voice).rejection(),
        Some("Save or revert before dragging.")
    );
    assert!(cx.read(|cx| library_transfer::current(cx).is_none()));
}

#[gpui::test]
fn escape_cancels_a_ready_row_drag_with_focus_outside_the_tree(cx: &mut TestAppContext) {
    use gpui_kit::{Focusable, Modifiers, MouseButton, point, px};

    let (_dir, panel, mut view, [a, b]) = source(cx);
    let [from, to] = [&a, &b].map(|node| {
        let selector: &'static str = format!("library-row-{}", node.id).leak();
        view.debug_bounds(selector).unwrap().center()
    });
    let modifiers = Modifiers::default();
    // Repeat the same gesture without Escape to prove that release over
    // the second row would actually submit an insert.
    for cancel in [true, false] {
        view.simulate_mouse_move(from, None, modifiers);
        view.run_until_parked();
        assert!(cx.read(|cx| panel.read(cx).organization.cached(&a).is_some()));
        view.simulate_mouse_down(from, MouseButton::Left, modifiers);
        view.simulate_mouse_move(
            point(from.x + px(12.), from.y),
            MouseButton::Left,
            modifiers,
        );
        view.run_until_parked();
        view.simulate_mouse_move(to, MouseButton::Left, modifiers);
        view.run_until_parked();
        view.update(|window, cx| {
            let search = panel.read(cx).search.state.focus_handle(cx);
            window.focus(&search, cx);
            assert!(search.is_focused(window));
            assert!(!panel.read(cx).focus.is_focused(window));
            assert!(cx.has_active_drag());
        });
        if cancel {
            view.simulate_keystrokes("escape");
            assert!(cx.read(|cx| !cx.has_active_drag()));
        }
        view.simulate_mouse_up(to, MouseButton::Left, modifiers);
        view.run_until_parked();
        // The standalone panel has no mutation subscriber, so a submitted
        // request remains pending.
        assert_eq!(cx.read(|cx| panel.read(cx).organization_busy()), !cancel);
    }
}

#[gpui::test]
fn another_writer_retires_warm_drag_and_a_held_copy_on_the_next_read(cx: &mut TestAppContext) {
    for superseded_preview in [false, true] {
        let (_dir, panel, mut view, [a, b]) = source(cx);
        hover(&mut view, &panel, &b);
        let warm = drag(&mut view, &panel, &b);
        assert!(cx.read(|cx| library_transfer::drag_value(&warm, cx).is_some()));
        let gate = gate_next(&mut view, &panel);
        copy(&mut view);
        gate.verify_ui_progress(cx);
        let mut peer = cx
            .read(|cx| panel.read(cx).source().unwrap())
            .open(Default::default())
            .unwrap();
        let payload = peer.get_item_payload(&b.id).unwrap();
        peer.update_item(
            &b.id,
            b.revision,
            "Updated",
            &payload.payload_xml.replace("out 0", "out 0.1"),
        )
        .unwrap();
        peer.close().unwrap();
        if superseded_preview {
            let preview = gate_next(&mut view, &panel);
            view.update(|_, cx| panel.update(cx, |p, cx| p.open_row(&a.id, cx)));
            preview.verify_ui_progress(cx);
            view.update(|_, cx| panel.update(cx, |p, cx| p.invalidate_preview(cx)));
            preview.release();
            view.run_until_parked();
        } else {
            hover(&mut view, &panel, &a);
        }

        assert!(!cx.read(|cx| panel.read(cx).has_failure()));
        assert!(cx.read(|cx| library_transfer::drag_value(&warm, cx).is_none()));
        gate.release();
        view.run_until_parked();
        cx.read(|cx| {
            assert!(panel.read(cx).copy_status(cx).is_none());
            assert!(library_transfer::current(cx).is_none());
        });
    }
}

#[gpui::test]
fn hiding_the_tree_retires_pending_reads_and_resolved_drags(cx: &mut TestAppContext) {
    let (_dir, profile, [a, b]) = voices();
    let (_project, shell, mut view) =
        crate::test_support::open_score(cx, crate::test_support::SINE, true);
    let panel = cx.read(|cx| shell.read(cx).library_panels().unwrap().user.clone());
    view.update(|_, cx| {
        panel.update(cx, |p, cx| {
            p.use_disposable(profile);
            p.set_query("Voice".into(), cx);
        })
    });
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    view.update(|window, cx| {
        panel.update(cx, |p, cx| {
            p.select(p.rows.iter().position(|row| row.id() == a.id).unwrap());
            window.focus(&p.focus, cx);
            cx.notify();
        })
    });
    view.run_until_parked();
    hover(&mut view, &panel, &b);
    let warm = drag(&mut view, &panel, &b);
    assert!(cx.read(|cx| library_transfer::drag_value(&warm, cx).is_some()));
    let gate = gate_next(&mut view, &panel);
    copy(&mut view);
    gate.verify_ui_progress(cx);
    view.dispatch_action(crate::ShowProjectSounds);
    view.run_until_parked();
    assert!(view.debug_bounds("library-tree").is_none());
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    assert!(view.debug_bounds("library-tree").is_some());
    gate.release();
    view.run_until_parked();
    cx.read(|cx| {
        assert!(library_transfer::drag_value(&warm, cx).is_none());
        assert!(library_transfer::current(cx).is_none());
        assert!(panel.read(cx).copy_status(cx).is_none());
    });
}

#[gpui::test]
fn failed_copy_stops_loading_and_never_reveals_the_old_clipboard(cx: &mut TestAppContext) {
    use crate::workbench::libraries::{Outcome, organization::TransferRead};
    let (_dir, panel, mut view, [a, _]) = source(cx);
    let gate = gate_next(&mut view, &panel);
    copy(&mut view);
    view.update(|_, cx| {
        panel.update(cx, |p, cx| {
            let request = TransferRead::Copy(p.organization.copying.unwrap());
            p.complete_transfer(
                p.store_identity.clone(),
                p.revision,
                &a.id,
                request,
                Outcome::Failed("private details".into()),
                cx,
            );
            assert!(!p.has_failure());
            assert!(p.organization_status_text().unwrap().contains("Refresh"));
            assert!(p.copy_status(cx).is_none());
        })
    });
    gate.release();
    view.run_until_parked();
    assert!(cx.read(|cx| library_transfer::current(cx).is_none()
        && !library_transfer::allows_score_clipboard("local", cx)));
}

#[gpui::test]
fn selecting_a_library_effect_keeps_copy_on_the_tree(cx: &mut TestAppContext) {
    use gpui_kit::Focusable;
    let (dir, shell, mut view) =
        crate::test_support::open_score(cx, crate::test_support::SINE, true);
    let panel = cx.read(|cx| shell.read(cx).library_panels().unwrap().user.clone());
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let (mut client, _) = Client::open(&profile, Default::default()).unwrap();
    let root = client.get_root(LibraryType::Effect).unwrap();
    let study = include_str!("../../../../../../rust/fixtures/mixer-insert-study.blue");
    let xml = &study
        [study.find("<effect>").unwrap()..study.find("</effect>").unwrap() + "</effect>".len()];
    let node = client
        .create_item(LibraryType::Effect, &root.id, "Gain", xml)
        .unwrap();
    client.close().unwrap();
    view.update(|_, cx| panel.update(cx, |p, _| p.use_disposable(profile)));
    view.dispatch_action(crate::ShowLibraries);
    view.run_until_parked();
    for id in [root.id, node.id.clone()] {
        super::click_organization(&mut view, format!("library-row-{id}").leak());
    }
    assert!(view.debug_bounds("library-knob-pre-knob").is_some());
    view.update(|window, cx| assert!(panel.focus_handle(cx).is_focused(window)));
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-c"
    });
    view.run_until_parked();
    let value = cx.read(library_transfer::current).unwrap();
    assert_eq!(value.kind, LibraryType::Effect);
    assert!(value.xml.contains("pre-knob"));
    let preview = gate_next(&mut view, &panel);
    view.update(|_, cx| panel.update(cx, |p, cx| p.open_row(&node.id, cx)));
    preview.verify_ui_progress(cx);
    let search = view.update(|window, cx| {
        let handle = panel.read(cx).search.state.focus_handle(cx);
        window.focus(&handle, cx);
        handle
    });
    preview.release();
    view.run_until_parked();
    view.update(|window, _| assert!(search.is_focused(window)));
}
