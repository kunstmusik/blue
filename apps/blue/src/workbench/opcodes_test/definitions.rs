use super::super::opcodes::{OpcodeCommand, OpcodeField};
use super::*;
use gpui_kit::{MouseButton, point};

fn field(
    workspace: &Workspace,
    view: &mut VisualTestContext,
    field: OpcodeField,
    value: &'static str,
) {
    view.update(|window, cx| {
        let input = workspace.panel.read(cx).signature_input(field).unwrap();
        input.update(cx, |input, cx| {
            input.set_value(value, window, cx);
            input.focus(window, cx);
        });
    });
    view.run_until_parked();
}

fn action(workspace: &Workspace, view: &mut VisualTestContext, command: OpcodeCommand) {
    view.update(|window, cx| {
        workspace.panel.update(cx, |panel, cx| {
            assert!(panel.request_command(command, window, cx));
        });
    });
    view.run_until_parked();
}

fn menu(view: &mut VisualTestContext, selector: &'static str, command: &'static str) {
    let start = view.debug_bounds(selector).unwrap().center();
    let mods = Modifiers::default();
    view.simulate_mouse_move(start, None, mods);
    view.simulate_mouse_down(start, MouseButton::Right, mods);
    view.simulate_mouse_up(start, MouseButton::Right, mods);
    view.run_until_parked();
    let item = view
        .debug_bounds(command)
        .unwrap_or_else(|| panic!("missing {command}"))
        .center();
    view.simulate_mouse_move(item, None, mods);
    view.simulate_click(item, mods);
    view.run_until_parked();
}

#[gpui::test]
fn opcode_signature_and_code_apply_in_one_revision_and_reopen(cx: &mut TestAppContext) {
    let (w, mut v) = Workspace::open(cx);
    let initial = w.state(cx);
    click(&mut v, "opcode-row-1");
    w.edit(&mut v, "kValue = kLevel + kAmount\n\txout kValue");
    field(&w, &mut v, OpcodeField::Name, "Adjusted");
    field(&w, &mut v, OpcodeField::Inputs, "kLevel, kAmount");
    assert_eq!(w.state(cx), initial);
    v.simulate_keystrokes("enter");
    v.run_until_parked();
    let changed = w.state(cx);
    assert_eq!(changed.revision, initial.revision + 1);
    assert_eq!(changed.opcodes[0], initial.opcodes[0]);
    let row = &changed.opcodes[1];
    assert_eq!(row.id, initial.opcodes[1].id);
    assert_eq!(row.name, "Adjusted");
    assert_eq!(row.inputs, "kLevel, kAmount");
    assert!(row.code.contains("kAmount"));
    assert!(!cx.read(|cx| w.panel.read(cx).dirty(cx)));
    v.dispatch_action(crate::SaveProject);
    v.run_until_parked();
    let opened = ProjectEditor::open(w.dir.path().join("score.blue"), true);
    let saved = opened
        .history()
        .unwrap()
        .document()
        .project_opcode_state()
        .unwrap();
    assert_eq!(saved.opcodes[1].inputs, row.inputs);
    assert_eq!(saved.opcodes[1].name, row.name);
    assert_eq!(saved.opcodes[1].code, row.code);
    v.dispatch_action(crate::UndoProject);
    v.run_until_parked();
    assert_eq!(w.state(cx).opcodes, initial.opcodes);
    assert!(cx.read(|cx| w.project.read(cx).history().unwrap().dirty()));
    v.dispatch_action(crate::RedoProject);
    v.run_until_parked();
    assert_eq!(w.state(cx).opcodes, changed.opcodes);
    assert!(!cx.read(|cx| w.project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn default_udo_style_setting_applies_on_add(cx: &mut TestAppContext) {
    let (w, mut v) = Workspace::open(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(
        &path,
        r#"{"version":1,"defaults":{"author":"","mixer":true,"follow":true,"realtime":{"sample_rate":"44100","ksmps":"64","channels":"2","use_zero_dbfs":true,"zero_dbfs":"1"},"disk":{"sample_rate":"44100","ksmps":"64","channels":"2","use_zero_dbfs":true,"zero_dbfs":"1"},"project":{"udo_style":"CLASSIC"}}}"#,
    )
    .unwrap();
    cx.update(|cx| crate::settings::install_at(path.clone(), cx));

    let before = w.state(cx).opcodes.len();
    click(&mut v, "opcode-add");
    let state = w.state(cx);
    assert_eq!(state.opcodes.len(), before + 1);
    assert_eq!(state.opcodes.last().unwrap().style, "CLASSIC");

    std::fs::write(
        &path,
        r#"{"version":1,"defaults":{"author":"","mixer":true,"follow":true,"realtime":{"sample_rate":"44100","ksmps":"64","channels":"2","use_zero_dbfs":true,"zero_dbfs":"1"},"disk":{"sample_rate":"44100","ksmps":"64","channels":"2","use_zero_dbfs":true,"zero_dbfs":"1"},"project":{"udo_style":"MODERN"}}}"#,
    )
    .unwrap();
    cx.update(|cx| crate::settings::install_at(path, cx));

    click(&mut v, "opcode-add");
    let state = w.state(cx);
    assert_eq!(state.opcodes.len(), before + 2);
    assert_eq!(state.opcodes.last().unwrap().style, "MODERN");
}

#[gpui::test]
fn opcode_menu_copy_and_reorder_keep_the_selected_key_and_original(cx: &mut TestAppContext) {
    let (w, mut v) = Workspace::open(cx);
    let original = w.state(cx);
    click(&mut v, "opcode-row-0");
    menu(&mut v, "opcode-row-1", "opcode-duplicate");
    let copied = w.state(cx);
    assert_eq!(copied.opcodes.len(), 3);
    assert_eq!(copied.opcodes[..2], original.opcodes);
    let copy = &copied.opcodes[2];
    assert_ne!(copy.id, original.opcodes[1].id);
    assert_eq!(copy.code, original.opcodes[1].code);
    assert!(cx.read(|cx| w.panel.read(cx).selected_key() == Some(&copy.id)));
    menu(&mut v, "opcode-row-2", "opcode-move-up");
    let moved = w.state(cx);
    assert_eq!(&moved.opcodes[1], copy);
    assert!(cx.read(|cx| w.panel.read(cx).selected_key() == Some(&copy.id)));
    menu(&mut v, "opcode-row-1", "opcode-move-down");
    assert_eq!(w.state(cx).opcodes, copied.opcodes);
    menu(&mut v, "opcode-row-2", "opcode-remove");
    cx.simulate_prompt_answer("Remove");
    v.run_until_parked();
    assert_eq!(w.state(cx).opcodes, original.opcodes);
    assert!(cx.read(|cx| w.panel.read(cx).selected_key().is_none()));
    v.dispatch_action(crate::UndoProject);
    v.run_until_parked();
    assert_eq!(w.state(cx).opcodes, copied.opcodes);
}

#[gpui::test]
fn opcode_copy_paste_cut_and_history_are_independent_of_text(cx: &mut TestAppContext) {
    let (w, mut v) = Workspace::open(cx);
    let original = w.state(cx);
    click(&mut v, "opcode-row-0");
    menu(&mut v, "opcode-row-1", "opcode-transfer-Copy");
    assert_eq!(w.state(cx), original);
    menu(&mut v, "opcode-row-1", "opcode-transfer-Paste");
    let copied = w.state(cx);
    assert_eq!(copied.opcodes.len(), 3);
    let copy = &copied.opcodes[2];
    assert_ne!(copy.id, original.opcodes[1].id);
    assert_ne!(copy.name, original.opcodes[1].name);
    assert_eq!(copy.code, original.opcodes[1].code);
    assert_eq!(copy.comments, original.opcodes[1].comments);
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    click(&mut v, "opcode-row-2");
    v.simulate_keystrokes(&format!("{modifier}-x"));
    v.run_until_parked();
    assert_eq!(w.state(cx).opcodes, original.opcodes);
    v.dispatch_action(crate::UndoProject);
    v.run_until_parked();
    assert_eq!(w.state(cx).opcodes, copied.opcodes);
    click(&mut v, "opcode-row-2");
    w.edit(&mut v, "kEdited = 2");
    v.simulate_keystrokes(&format!("{modifier}-a {modifier}-c"));
    v.run_until_parked();
    let clipboard = cx.read(|cx| {
        cx.try_global::<super::super::opcodes::Clipboard>()
            .unwrap()
            .0
            .clone()
    });
    assert_eq!(clipboard.name, copy.name);
    assert_eq!(clipboard.code, copy.code);
}

#[gpui::test]
fn opcode_cut_of_a_legacy_signature_preserves_the_row_and_clipboard(cx: &mut TestAppContext) {
    let legacy = XML.replace("<inTypes>ak</inTypes>", "<inTypes>?</inTypes>");
    let (_dir, shell, mut view) = open_score(cx, &legacy, true);
    view.simulate_keystrokes(PanelKey::Opcodes.shortcut().unwrap());
    view.run_until_parked();
    let rows = |cx: &gpui::App| {
        shell
            .read(cx)
            .opcodes
            .as_ref()
            .unwrap()
            .read(cx)
            .state()
            .unwrap()
            .clone()
    };
    let original = cx.read(rows);
    menu(&mut view, "opcode-row-1", "opcode-transfer-Copy");
    menu(&mut view, "opcode-row-0", "opcode-transfer-Cut");
    assert!(cx.has_pending_prompt());
    assert_eq!(cx.read(rows), original);
    let payload = cx.read(|cx| {
        cx.try_global::<super::super::opcodes::Clipboard>()
            .unwrap()
            .0
            .clone()
    });
    assert_eq!(payload.code, original.opcodes[1].code);
}

#[gpui::test]
fn opcode_add_after_an_overload_and_invalid_name_preserve_redo(cx: &mut TestAppContext) {
    let (w, mut v) = Workspace::open(cx);
    let before = w.state(cx);
    click(&mut v, "opcode-row-0");
    click(&mut v, "opcode-add");
    let added = w.state(cx);
    assert_eq!(added.opcodes[0], before.opcodes[0]);
    assert_eq!(added.opcodes[2], before.opcodes[1]);
    assert_eq!(added.opcodes[1].name, "newOpcode");
    assert_eq!(added.opcodes[1].style, "MODERN");
    assert!(cx.read(|cx| w.panel.read(cx).selected_key() == Some(&added.opcodes[1].id)));
    v.dispatch_action(crate::UndoProject);
    v.run_until_parked();
    click(&mut v, "opcode-row-0");
    field(&w, &mut v, OpcodeField::Name, "bad name");
    v.dispatch_action(crate::ApplyProject);
    v.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    v.run_until_parked();
    assert!(cx.read(|cx| w.panel.read(cx).dirty(cx)));
    assert_eq!(w.state(cx).opcodes, before.opcodes);
    v.simulate_keystrokes("escape");
    v.run_until_parked();
    v.dispatch_action(crate::RedoProject);
    v.run_until_parked();
    assert_eq!(w.state(cx).opcodes, added.opcodes);
}

#[gpui::test]
fn opcode_reorder_keeps_uncommitted_text_and_redo(cx: &mut TestAppContext) {
    let (w, mut v) = Workspace::open(cx);
    click(&mut v, "opcode-add");
    v.dispatch_action(crate::UndoProject);
    v.run_until_parked();
    click(&mut v, "opcode-row-0");
    let before = w.state(cx);
    click(&mut v, "opcode-comments-tab");
    w.edit(&mut v, COMMENT);
    action(
        &w,
        &mut v,
        OpcodeCommand::MoveDown(before.opcodes[0].id.clone()),
    );
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("OK");
    v.run_until_parked();
    assert_eq!(w.visible(cx), COMMENT);
    assert_eq!(w.state(cx), before);
    assert!(cx.read(|cx| w.project.read(cx).history().unwrap().redo_label().is_some()));
}

#[gpui::test]
fn opcode_remove_cancel_and_late_text_preserve_both_definitions(cx: &mut TestAppContext) {
    let (w, mut v) = Workspace::open(cx);
    let before = w.state(cx);
    click(&mut v, "opcode-row-1");
    let remove = OpcodeCommand::Remove(before.opcodes[1].id.clone());
    action(&w, &mut v, remove.clone());
    cx.simulate_prompt_answer("Cancel");
    v.run_until_parked();
    assert_eq!(w.state(cx), before);
    action(&w, &mut v, remove);
    w.edit(&mut v, BODY);
    cx.simulate_prompt_answer("Remove");
    v.run_until_parked();
    assert_eq!(w.state(cx), before);
    assert_eq!(w.visible(cx), BODY);
    assert!(!cx.read(|cx| w.project.read(cx).prompt_active()));
}

#[gpui::test]
fn opcode_split_is_local_and_escape_restores_the_prior_height(cx: &mut TestAppContext) {
    let (w, mut v) = Workspace::open(cx);
    v.simulate_resize(size(px(1200.), px(980.)));
    v.run_until_parked();
    let before = w.state(cx);
    let divider = |v: &mut VisualTestContext| v.debug_bounds("opcode-divider").unwrap().center();
    let start = divider(&mut v);
    let mods = Modifiers::default();
    let left = MouseButton::Left;
    let to = start - point(px(0.), px(25.));
    v.simulate_mouse_down(start, left, mods);
    v.simulate_mouse_move(to, left, mods);
    v.simulate_mouse_up(to, left, mods);
    v.run_until_parked();
    assert_eq!(divider(&mut v).y, to.y);
    v.simulate_mouse_down(to, left, mods);
    v.simulate_mouse_move(start, left, mods);
    v.run_until_parked();
    assert_eq!(divider(&mut v).y, start.y);
    v.simulate_keystrokes("escape");
    v.simulate_mouse_up(start, left, mods);
    v.run_until_parked();
    assert_eq!(divider(&mut v).y, to.y);
    assert_eq!(w.state(cx), before);
}

#[gpui::test]
fn opcode_switching_tabs_and_returning_invalidates_pending_removal(cx: &mut TestAppContext) {
    let (w, mut v) = Workspace::open(cx);
    let before = w.state(cx);
    click(&mut v, "opcode-row-1");
    action(
        &w,
        &mut v,
        OpcodeCommand::Remove(before.opcodes[1].id.clone()),
    );
    assert!(cx.has_pending_prompt());
    for key in [PanelKey::Score, PanelKey::Opcodes] {
        v.update(|window, cx| {
            let shell = w.shell.read(cx);
            let id = shell.pane_for(key, cx).unwrap().entity_id().into();
            shell
                .area
                .clone()
                .update(cx, |area, cx| area.select_panel(id, window, cx));
        });
        v.run_until_parked();
    }
    cx.simulate_prompt_answer("Remove");
    v.run_until_parked();
    assert_eq!(w.state(cx), before);
    assert!(!cx.read(|cx| w.project.read(cx).prompt_active()));
}

#[gpui::test]
fn opcode_normalized_noop_clears_the_field_without_creating_history(cx: &mut TestAppContext) {
    let (w, mut v) = Workspace::open(cx);
    click(&mut v, "opcode-add");
    let before = w.state(cx);
    field(&w, &mut v, OpcodeField::OutTypes, "void");
    v.simulate_keystrokes("enter");
    v.run_until_parked();
    assert_eq!(w.state(cx), before);
    assert!(!cx.read(|cx| w.panel.read(cx).dirty(cx)));
    v.dispatch_action(crate::UndoProject);
    v.run_until_parked();
    assert_eq!(w.state(cx).opcodes.len(), 2);
}

#[gpui::test]
fn udo_files_dropped_on_the_list_import_by_content(cx: &mut TestAppContext) {
    let (w, mut v) = Workspace::open(cx);
    let initial = w.state(cx).opcodes;
    let folder = tempfile::tempdir().unwrap();
    let source = folder.path().join("halve.udo");
    std::fs::write(
        &source,
        "opcode Halve, k, k\n\tkIn xin\n\txout kIn * 0.5\nendop\n",
    )
    .unwrap();
    let xml = folder.path().join("identity.blueUDO");
    std::fs::write(
        &xml,
        "<udo><opcodeName>Identity</opcodeName><outTypes>k</outTypes><inTypes>k</inTypes><codeBody>kIn xin</codeBody></udo>",
    )
    .unwrap();
    use crate::workbench::file_drop::{
        CHANGED,
        tests::{drop_files_then_edit, said},
    };
    for (name, content) in [
        ("broken.blueUDO", "<udo>"),
        ("other.udo", "<effect/>"),
        ("empty.udo", ""),
        ("a.txt", ""),
    ] {
        let path = folder.path().join(name);
        std::fs::write(&path, content).unwrap();
        crate::test_support::drop_files(&mut v, "opcode-rows", &[path]);
        assert_eq!(w.state(cx).opcodes, initial, "{name}");
        said(&mut v, cx, "");
    }
    drop_files_then_edit(
        &mut v,
        &w.shell,
        "opcode-rows",
        std::slice::from_ref(&source),
    );
    said(&mut v, cx, CHANGED);
    assert_eq!(w.state(cx).opcodes, initial);
    v.dispatch_action(crate::UndoProject);
    v.run_until_parked();
    crate::test_support::drop_files(&mut v, "opcode-rows", &[source]);
    crate::test_support::drop_files(&mut v, "opcode-rows", std::slice::from_ref(&xml));
    let added = w.state(cx).opcodes;
    assert_eq!(added.len(), initial.len() + 2);
    v.dispatch_action(crate::UndoProject);
    v.run_until_parked();
    v.dispatch_action(crate::UndoProject);
    v.run_until_parked();
    assert_eq!(w.state(cx).opcodes, initial);
    // Selecting another row while the file is read refuses nothing.
    let (panel, other) = (w.panel.clone(), initial[1].id.clone());
    crate::workbench::file_drop::tests::drop_files_then(
        &mut v,
        "opcode-rows",
        std::slice::from_ref(&xml),
        move |window, cx| {
            panel.update(cx, |panel, cx| {
                assert!(panel.request_select(&other, window, cx));
            });
        },
    );
    assert!(cx.pending_prompt().is_none());
    assert_eq!(w.state(cx).opcodes.len(), initial.len() + 1);
    v.dispatch_action(crate::UndoProject);
    v.run_until_parked();
    assert_eq!(w.state(cx).opcodes, initial);
    // A project prompt blocks the edit although nothing changed.
    let kept = w.state(cx).opcodes;
    v.update(|_, cx| {
        w.project.update(cx, |project, cx| {
            project.begin_prompt(cx).unwrap();
        })
    });
    crate::test_support::drop_files(&mut v, "opcode-rows", std::slice::from_ref(&xml));
    said(&mut v, cx, crate::workbench::file_drop::PENDING);
    assert_eq!(w.state(cx).opcodes, kept);
}
