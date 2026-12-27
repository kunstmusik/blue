//! Two SQLite items deliberately share every display name and widget ID.
use super::{Item, click, sqlite_content};
use crate::{
    test_support,
    workbench::{
        Workbench,
        bsb::{KnobAction, KnobRequest},
    },
};
use blue_data::project::{ProjectDocument, ResourceFieldKey};
use blue_host::libraries::{Client, LibraryType, Node, Profile};
use gpui_kit::{
    self as gpui, Entity, MouseButton::Left, TestAppContext, VisualTestContext, point, px,
};
use std::sync::Arc;

const FREQ: &str = "lib-freq-knob";
const DIAL: &str = "library-knob-lib-freq-knob";
const CODE: &str = "kFreq, iMult, kAmp xin\naSig poscil kAmp, kFreq * iMult * 3\nxout aSig";

struct Session {
    view: VisualTestContext,
    shell: Entity<Workbench>,
    item: Entity<Item>,
    client: Client,
    nodes: [Node; 2],
    _dir: tempfile::TempDir,
}

impl Session {
    fn open(cx: &mut TestAppContext) -> Self {
        let mut source = ProjectDocument::default();
        let study =
            include_str!("../../../../../../rust/fixtures/structured-bsb-two-copy-rust.blue");
        assert!(source.load_xml(study, "source", "source").ok);
        // The second nested synth still has the Base preset at 440 Hz.
        let xml = source
            .instrument_targets()
            .into_iter()
            .filter(|t| t.kind == "blue.orchestra.BlueSynthBuilder")
            .map(|t| source.copy_library_instrument(&t.id).unwrap())
            .find(|voice| voice.xml().contains("library-instrument-3-2"))
            .unwrap()
            .xml()
            .replace("library-instrument-3-2", FREQ);
        let (dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
        let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
        let (mut client, _) = Client::open(&profile, Arc::default()).unwrap();
        let kind = LibraryType::Instrument;
        let root = client.get_root(kind).unwrap();
        let nodes = std::array::from_fn(|_| {
            client
                .create_item(kind, &root.id, "Nested Synth", &xml)
                .unwrap()
        });
        let item = view.update(|_, cx| {
            let panels = shell.read(cx).library_panels().unwrap();
            let item = panels.item.clone();
            panels
                .user
                .clone()
                .update(cx, |user, _| user.use_disposable(profile));
            item
        });
        let mut session = Self {
            view,
            shell,
            item,
            client,
            nodes,
            _dir: dir,
        };
        session.show(0);
        session
    }

    fn show(&mut self, index: usize) {
        let content = sqlite_content(&mut self.client, &self.nodes[index].id);
        self.view.update(|window, cx| {
            window.activate_window();
            self.shell.update(cx, |owner, cx| {
                assert!(owner.present_item(content, window, cx))
            });
        });
        self.view.run_until_parked();
        assert!(self.view.debug_bounds("library-bsb-interface").is_some());
        assert!(self.view.debug_bounds(DIAL).is_some());
        assert!(
            self.view
                .debug_bounds("library-knob-library-instrument-3-3")
                .is_none()
        );
    }

    fn check(&self, pending: Option<f64>, dirty: bool) {
        self.view.read(|cx| {
            let item = self.item.read(cx);
            assert!(!item.busy);
            assert_eq!(item.dirty(cx), dirty, "{:?}", item.notice);
            let edits = item.draft.as_ref().unwrap().knobs.as_ref().unwrap().edits();
            assert_eq!(edits.len(), usize::from(pending.is_some()));
            if let Some(value) = pending {
                assert_eq!((edits[0].widget(), edits[0].value()), (FREQ, value));
            }
            let history = item.project.read(cx).history().unwrap();
            assert!(!history.dirty());
            assert_eq!(history.document().revision(), 0);
        });
    }

    fn set(&mut self, value: f64) {
        self.view.update(|_, cx| {
            let item = self.item.read(cx);
            let surface = item.knob_editor().unwrap();
            let generation = item.draft.as_ref().unwrap().generation().unwrap();
            surface.update(cx, |_, cx| {
                cx.emit(KnobRequest {
                    generation,
                    action: KnobAction::Set {
                        widget: FREQ.into(),
                        value,
                    },
                })
            });
        });
        self.view.run_until_parked();
        self.check(Some(value), true);
    }

    fn check_saved(&mut self, index: usize, freq: u32) {
        let node = &self.nodes[index];
        assert_eq!(
            self.client.get_node(&node.id).unwrap().revision,
            node.revision + 1
        );
        let reopened = sqlite_content(&mut self.client, &node.id);
        let resource = reopened.model.unwrap().resource;
        let xml = resource.edited_xml(&[]).unwrap();
        let dial = xml
            .split_once(FREQ)
            .unwrap()
            .1
            .split_once("</bsbObject>")
            .unwrap()
            .0;
        assert!(dial.contains(&format!("<value>{freq}</value>")));
        let parameter = xml
            .split("<parameter ")
            .find(|p| p.starts_with("uniqueId=\"library-instrument-3-parameter-0\""))
            .unwrap()
            .split_once('>')
            .unwrap()
            .0;
        assert!(parameter.contains(&format!("value=\"{freq}.0\"")));
        assert!(xml.contains("<setting name=\"freq\">ver2:440</setting>"));
    }
}

fn replace(view: &mut VisualTestContext, selector: &'static str, value: &str) {
    click(view, selector);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input(value);
    view.run_until_parked();
}

#[gpui::test]
fn nested_interface_history_and_hidden_text_publish_as_one_library_revision(
    cx: &mut TestAppContext,
) {
    let mut s = Session::open(cx);
    let before = s.client.get_snapshot().unwrap();
    let other = s.client.get_item_payload(&s.nodes[1].id).unwrap();
    click(&mut s.view, "library-item-tab-comments");
    replace(&mut s.view, "library-editor-comments", "Voice notes");
    click(&mut s.view, "library-item-tab-udo");
    replace(&mut s.view, "library-private-code", CODE);
    click(&mut s.view, "library-item-tab-interface");

    let center = s.view.debug_bounds(DIAL).unwrap().center();
    let top = center - point(px(0.), px(12.));
    let mods = gpui::Modifiers::default();
    s.view.simulate_mouse_move(center, None, mods);
    s.view.simulate_mouse_down(center, Left, mods);
    s.view.simulate_mouse_move(top, Left, mods);
    s.check(None, true);
    s.view.simulate_mouse_up(top, Left, mods);
    s.view.run_until_parked();
    s.check(Some(600.), true);
    s.view.simulate_keystrokes("end");
    s.view.run_until_parked();
    s.check(Some(1000.), true);
    for expected in [Some(600.), None, None] {
        s.view.dispatch_action(crate::UndoProject);
        s.view.run_until_parked();
        s.check(expected, true);
    }
    s.view.dispatch_action(crate::RedoProject);
    s.view.run_until_parked();
    s.check(Some(600.), true);
    s.set(660.);
    s.view.dispatch_action(crate::RedoProject);
    s.view.run_until_parked();
    s.check(Some(660.), true);
    assert_eq!(s.client.get_snapshot().unwrap(), before);

    click(&mut s.view, "library-save");
    s.check(None, false);
    assert_eq!(
        s.client.get_snapshot().unwrap().content_revision,
        before.content_revision + 1
    );
    s.check_saved(0, 660);
    let saved = sqlite_content(&mut s.client, &s.nodes[0].id)
        .model
        .unwrap()
        .resource;
    assert!(
        saved
            .editor_fields()
            .iter()
            .any(|f| f.key == ResourceFieldKey::Comments && f.value == "Voice notes")
    );
    assert_eq!(saved.bsb_opcodes().unwrap()[0].definition().code, CODE);
    assert_eq!(s.client.get_item_payload(&s.nodes[1].id).unwrap(), other);
}

#[gpui::test]
fn parked_knob_only_drafts_ignore_retired_surface_and_save_all_once(cx: &mut TestAppContext) {
    let mut s = Session::open(cx);
    let before = s.client.get_snapshot().unwrap();
    let retired = s.view.read(|cx| s.item.read(cx).knob_editor().unwrap());
    s.set(660.);
    s.show(1);
    s.check(None, false);
    s.set(550.);
    for value in [550., 660.] {
        if value == 660. {
            click(&mut s.view, "library-next-draft");
        }
        s.view.update(|_, cx| {
            assert_ne!(retired, s.item.read(cx).knob_editor().unwrap());
            retired.update(cx, |_, cx| {
                cx.emit(KnobRequest {
                    generation: 1,
                    action: KnobAction::Set {
                        widget: FREQ.into(),
                        value: 880.,
                    },
                })
            });
        });
        s.view.run_until_parked();
        s.check(Some(value), true);
    }
    for answer in ["Cancel", "Save All"] {
        s.view.dispatch_action(crate::CloseProject);
        s.view.run_until_parked();
        assert_eq!(
            cx.pending_prompt().unwrap().0,
            "2 Library editors have unsaved changes."
        );
        assert_eq!(s.client.get_snapshot().unwrap(), before);
        cx.simulate_prompt_answer(answer);
        s.view.run_until_parked();
        assert_eq!(cx.read(|cx| s.shell.read(cx).retired), answer == "Save All");
    }
    assert_eq!(
        s.client.get_snapshot().unwrap().content_revision,
        before.content_revision + 2
    );
    s.check_saved(0, 660);
    s.check_saved(1, 550);
}

#[gpui::test]
fn stale_knob_save_keeps_local_value_until_explicit_reload(cx: &mut TestAppContext) {
    let mut s = Session::open(cx);
    let node = s.nodes[0].clone();
    s.set(660.);
    let xml = s.client.get_item_payload(&node.id).unwrap().payload_xml;
    let peer = s
        .client
        .update_item(
            &node.id,
            node.revision,
            &node.display_name,
            &xml.replace("Structured library fixture", "Peer notes"),
        )
        .unwrap();
    let before = s.client.get_snapshot().unwrap();
    click(&mut s.view, "library-save");
    click(&mut s.view, "library-item-conflict-cancel");
    s.check(Some(660.), true);
    click(&mut s.view, "library-resolve-conflict");
    click(&mut s.view, "library-item-conflict-reload");
    s.check(None, false);
    assert_eq!(s.client.get_node(&node.id).unwrap().revision, peer.revision);
    assert_eq!(s.client.get_snapshot().unwrap(), before);
    s.set(550.);
    click(&mut s.view, "library-revert");
    s.check(None, false);
    assert_eq!(s.client.get_snapshot().unwrap(), before);
}

#[gpui::test]
fn stale_same_mount_cannot_change_history_after_return_to_original(cx: &mut TestAppContext) {
    let mut s = Session::open(cx);
    let editor = s.view.read(|cx| s.item.read(cx).knob_editor().unwrap());
    let send = |s: &mut Session, generation, action| {
        s.view.update(|_, cx| {
            assert_eq!(s.item.read(cx).knob_editor().unwrap(), editor);
            editor.update(cx, |_, cx| cx.emit(KnobRequest { generation, action }));
        });
        s.view.run_until_parked();
    };
    s.set(660.);
    send(&mut s, 0, KnobAction::Undo);
    s.check(Some(660.), true);
    send(&mut s, 1, KnobAction::Undo);
    s.check(None, false);
    send(
        &mut s,
        0,
        KnobAction::Set {
            widget: FREQ.into(),
            value: 880.,
        },
    );
    send(&mut s, 1, KnobAction::Redo);
    s.check(None, false);
    send(&mut s, 2, KnobAction::Redo);
    s.check(Some(660.), true);
}

#[gpui::test]
fn save_shortcut_cancels_knob_preview_before_any_library_write(cx: &mut TestAppContext) {
    let mut s = Session::open(cx);
    let before = s.client.get_snapshot().unwrap();
    for pending in [None, Some(660.)] {
        if let Some(value) = pending {
            s.set(value);
        }
        let center = s.view.debug_bounds(DIAL).unwrap().center();
        let top = center - point(px(0.), px(12.));
        let mods = gpui::Modifiers::default();
        s.view.simulate_mouse_move(center, None, mods);
        s.view.simulate_mouse_down(center, Left, mods);
        s.view.simulate_mouse_move(top, Left, mods);
        s.view.simulate_keystrokes(if cfg!(target_os = "macos") {
            "cmd-s"
        } else {
            "ctrl-s"
        });
        s.view.run_until_parked();
        s.view.simulate_mouse_up(top, Left, mods);
        s.view.run_until_parked();
        s.check(pending, pending.is_some());
        assert_eq!(s.client.get_snapshot().unwrap(), before);
    }
    s.view.dispatch_action(crate::UndoProject);
    s.view.run_until_parked();
    s.check(None, false);
}

fn shortcut(view: &mut VisualTestContext, key: &str) {
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    view.simulate_keystrokes(&format!("{modifier}-{key}"));
    view.run_until_parked();
}

fn float_item(s: &mut Session, cx: &mut TestAppContext) -> VisualTestContext {
    let panel = cx.read(|cx| s.shell.read(cx).library_panels().unwrap().item_id);
    s.view.update(|window, cx| {
        s.shell
            .update(cx, |owner, cx| owner.float_panels(panel, false, window, cx))
    });
    s.view.run_until_parked();
    let host = cx.read(|cx| s.shell.read(cx).frames.host(panel).unwrap().0);
    let mut child = VisualTestContext::from_window(host, cx);
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    child
}

#[gpui::test]
fn returning_to_interface_routes_keys_to_the_library_in_both_frames(cx: &mut TestAppContext) {
    use crate::project::Command;
    use blue_data::project::ProjectOperation;

    let mut s = Session::open(cx);
    let project = cx.read(|cx| s.item.read(cx).project.clone());
    s.view.update(|window, cx| {
        project.update(cx, |project, cx| {
            for start in [1., 2.] {
                let mut patch = project.transport().unwrap().patch.clone();
                patch.range.start = start;
                patch.range.end = -1.;
                assert!(project.command(
                    ProjectOperation::Transport(patch).into(),
                    |_| {},
                    window,
                    cx
                ));
            }
            assert!(project.command(Command::Undo, |_| {}, window, cx));
        });
    });
    s.view.run_until_parked();
    let revision = cx.read(|cx| project.read(cx).history().unwrap().document().revision());
    let item = s.item.clone();
    let exercise = |view: &mut VisualTestContext| {
        click(view, "library-item-tab-comments");
        click(view, "library-editor-comments");
        click(view, "library-item-tab-interface");
        // No click on the canvas. Even an exhausted stack must stay local.
        for (key, dirty) in [
            ("end", true),
            ("z", false),
            ("z", false),
            ("shift-z", true),
            ("shift-z", true),
        ] {
            if key == "end" {
                view.simulate_keystrokes(key);
                view.run_until_parked();
            } else {
                shortcut(view, key);
            }
            view.read(|cx| {
                assert_eq!(item.read(cx).dirty(cx), dirty, "{key}");
                assert_eq!(
                    project.read(cx).history().unwrap().document().revision(),
                    revision
                );
            });
        }
    };
    exercise(&mut s.view);
    shortcut(&mut s.view, "z");
    let mut child = float_item(&mut s, cx);
    exercise(&mut child);
    shortcut(&mut child, "s");
    s.check_saved(0, 1000);
    child.read(|cx| {
        assert!(!item.read(cx).dirty(cx));
        let history = project.read(cx).history().unwrap();
        assert_eq!(history.document().revision(), revision);
        assert!(history.undo_label().is_some() && history.redo_label().is_some());
        assert!(history.dirty());
    });
}

#[gpui::test]
fn organization_finishing_after_float_unlocks_the_rebound_interface(cx: &mut TestAppContext) {
    let mut s = Session::open(cx);
    s.set(660.);
    // Reproduce the organization worker's start and completion transitions.
    // It only clears busy and notifies, without a publication remount.
    let busy = |view: &mut VisualTestContext, item: &Entity<Item>, value| {
        view.update(|_, cx| {
            item.update(cx, |current, cx| {
                current.busy = value;
                cx.notify();
            })
        });
        view.run_until_parked();
    };
    busy(&mut s.view, &s.item, true);
    let mut child = float_item(&mut s, cx);
    assert!(child.debug_bounds(DIAL).is_none());
    busy(&mut child, &s.item, false);
    assert!(child.debug_bounds(DIAL).is_some());
    s.check(Some(660.), true);
    shortcut(&mut child, "z");
    s.check(None, false);
    child.simulate_keystrokes("end");
    child.run_until_parked();
    s.check(Some(1000.), true);
    shortcut(&mut child, "s");
    s.check_saved(0, 1000);
}

#[gpui::test]
fn interface_without_manual_knobs_or_private_opcodes_keeps_save_local(cx: &mut TestAppContext) {
    let mut s = Session::open(cx);
    let mut xml = s
        .client
        .get_item_payload(&s.nodes[0].id)
        .unwrap()
        .payload_xml
        .replace("automationEnabled=\"false\"", "automationEnabled=\"true\"");
    let start = xml.find("<opcodeList>").unwrap();
    let end = xml.find("</opcodeList>").unwrap() + "</opcodeList>".len();
    xml.replace_range(start..end, "<opcodeList/>");
    let kind = LibraryType::Instrument;
    let root = s.client.get_root(kind).unwrap();
    let node = s
        .client
        .create_item(kind, &root.id, "Automated", &xml)
        .unwrap();
    let content = sqlite_content(&mut s.client, &node.id);
    s.view.update(|window, cx| {
        s.shell.update(cx, |owner, cx| {
            assert!(owner.present_item(content, window, cx))
        });
    });
    s.view.run_until_parked();
    assert!(s.view.debug_bounds("library-bsb-interface").is_some());
    assert!(s.view.debug_bounds(DIAL).is_none());
    click(&mut s.view, "library-item-tab-comments");
    replace(
        &mut s.view,
        "library-editor-comments",
        "Automated instrument",
    );
    click(&mut s.view, "library-item-tab-interface");
    s.view
        .update(|window, cx| assert!(s.item.read(cx).focus.is_focused(window)));
    shortcut(&mut s.view, "s");
    s.check(None, false);
    assert!(
        s.client
            .get_item_payload(&node.id)
            .unwrap()
            .payload_xml
            .contains("Automated instrument")
    );
}

#[gpui::test]
fn saving_the_second_knob_preserves_its_keyboard_target(cx: &mut TestAppContext) {
    let mut s = Session::open(cx);
    const AMP: &str = "library-instrument-3-4";
    click(&mut s.view, "library-knob-library-instrument-3-4");
    let focused = |view: &mut VisualTestContext| {
        view.update(|window, cx| {
            let editor = s.item.read(cx).knob_editor().unwrap();
            assert_eq!(editor.read(cx).focused_widget(window), Some(AMP));
        });
    };
    focused(&mut s.view);
    s.view.simulate_keystrokes("home");
    s.view.run_until_parked();
    shortcut(&mut s.view, "s");
    s.check(None, false);
    focused(&mut s.view);
    s.view.simulate_keystrokes("end");
    s.view.run_until_parked();
    s.view.read(|cx| {
        let draft = s.item.read(cx).draft.as_ref().unwrap();
        let changed = draft.knobs.as_ref().unwrap().edits();
        assert_eq!(changed.len(), 1);
        assert_eq!((changed[0].widget(), changed[0].value()), (AMP, 0.5));
    });
}
