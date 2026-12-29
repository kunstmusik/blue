use super::{copy, drag, gate_next, hover, library_transfer, source, voices};
use crate::workbench::libraries::tests::click_organization;
use gpui_kit::{self as gpui, TestAppContext};

#[gpui::test]
fn saving_in_another_project_retires_drag_copy_and_racing_preview(cx: &mut TestAppContext) {
    let (dir, panel, mut view, [voice, _]) = source(cx);
    let store = cx.read(|cx| panel.read(cx).source().unwrap());
    let path = dir.path().join("peer.blue");
    std::fs::write(&path, crate::test_support::SINE).unwrap();
    let (shell, mut peer) = crate::test_support::open(
        cx,
        crate::Input::from(crate::project::ProjectEditor::open(path, true)),
    );
    let writer = cx.read(|cx| shell.read(cx).library_panels().unwrap().user.clone());
    peer.update(|_, cx| {
        writer.update(cx, |this, cx| {
            this.source = Some(store);
            this.set_query("Voice".into(), cx);
        })
    });
    peer.dispatch_action(crate::ShowLibraries);
    peer.run_until_parked();
    peer.update(|_, cx| writer.update(cx, |this, cx| this.open_row(&voice.id, cx)));
    peer.run_until_parked();
    click_organization(&mut peer, "library-item-tab-comments");
    click_organization(&mut peer, "library-editor-comments");
    peer.simulate_input("Changed by another project");
    peer.run_until_parked();

    let pending = gate_next(&mut view, &panel);
    copy(&mut view);
    pending.verify_ui_progress(cx);
    hover(&mut view, &panel, &voice);
    let warm = drag(&mut view, &panel, &voice);
    let preview = gate_next(&mut view, &panel);
    view.update(|_, cx| panel.update(cx, |this, cx| this.open_row(&voice.id, cx)));
    preview.verify_ui_progress(cx);
    assert!(cx.read(|cx| library_transfer::drag_value(&warm, cx).is_some()));

    click_organization(&mut peer, "library-save");
    cx.read(|cx| {
        assert!(library_transfer::drag_value(&warm, cx).is_none());
        assert!(panel.read(cx).organization.copying.is_none());
    });
    preview.release();
    pending.release();
    view.run_until_parked();
    cx.read(|cx| {
        assert!(panel.read(cx).organization.cached(&voice).is_none());
        assert!(library_transfer::current(cx).is_none());
        assert!(!panel.read(cx).has_failure());
    });
    let row: &'static str = format!("library-row-{}", voice.id).leak();
    click_organization(&mut view, row);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-c"
    });
    view.run_until_parked();
    let fresh = cx
        .read(library_transfer::current)
        .expect("copy from the refreshed row");
    assert!(fresh.xml.contains("Changed by another project"));
}

#[gpui::test]
fn only_matching_store_retires_drag_and_completed_copy_survives(cx: &mut TestAppContext) {
    let (_dir, panel, mut view, [voice, _]) = source(cx);
    hover(&mut view, &panel, &voice);
    let warm = drag(&mut view, &panel, &voice);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-c"
    } else {
        "ctrl-c"
    });
    view.run_until_parked();
    let (_other, profile, _) = voices();
    cx.update(|cx| {
        crate::workbench::libraries::worker::Source::Disposable {
            profile,
            share_origin: None,
        }
        .notify_write(cx);
    });
    assert!(cx.read(|cx| library_transfer::drag_value(&warm, cx).is_some()));
    cx.update(|cx| {
        panel.update(cx, |this, cx| {
            this.revision = None;
            this.source().unwrap().notify_write(cx);
        })
    });
    cx.read(|cx| {
        assert!(library_transfer::drag_value(&warm, cx).is_none());
        assert_eq!(
            library_transfer::current(cx).unwrap().name,
            voice.display_name
        );
    });
}

#[gpui::test]
fn peer_write_keeps_inline_rename_available_for_correction(cx: &mut TestAppContext) {
    let (_dir, panel, mut view, [a, _]) = source(cx);
    hover(&mut view, &panel, &a);
    let warm = drag(&mut view, &panel, &a);
    assert!(cx.read(|cx| library_transfer::drag_value(&warm, cx).is_some()));
    view.simulate_keystrokes("f2");
    view.run_until_parked();
    view.simulate_input("Draft name");
    let generation = cx.read(|cx| panel.read(cx).generation);
    cx.update(|cx| panel.read(cx).source().unwrap().notify_write(cx));
    view.run_until_parked();
    assert!(view.debug_bounds("library-inline-rename").is_some());
    cx.read(|cx| {
        assert_eq!(panel.read(cx).generation, generation);
        assert!(panel.read(cx).organization_busy());
        assert!(library_transfer::drag_value(&warm, cx).is_none());
    });
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(view.debug_bounds("library-inline-rename").is_none());
    assert!(!cx.read(|cx| panel.read(cx).organization_busy()));
}
