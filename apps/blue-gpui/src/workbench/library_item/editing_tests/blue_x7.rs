//! Seed two identically named voices through a real, isolated library.
use super::{Item, blue_x7_xml, click, comments, sqlite_content};
use crate::{test_support, workbench::Workbench};
use blue_data::project::ResourceFieldKey::{
    BlueX7Algorithm, BlueX7Feedback, BlueX7Transpose, Comments,
};
use blue_host::libraries::{Client, LibraryType, Node, Profile};
use gpui_kit::{
    self as gpui, Entity, EntityInputHandler as _, Focusable as _, Modifiers, ScrollDelta,
    ScrollEvent, TestAppContext, TouchPhase, VisualTestContext, point, px, size,
};
use std::sync::Arc;

const ALGORITHM: &str = "library-editor-blue-x7-algorithm";
const FEEDBACK: &str = "library-editor-blue-x7-feedback";
const TRANSPOSE: &str = "library-editor-blue-x7-transpose";

struct Studio {
    view: VisualTestContext,
    shell: Entity<Workbench>,
    item: Entity<Item>,
    client: Client,
    nodes: [Node; 2],
    _dir: tempfile::TempDir,
}

impl Studio {
    fn open(cx: &mut TestAppContext, xml: &str) -> Self {
        let (dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
        let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
        let (mut client, _) = Client::open(&profile, Arc::default()).unwrap();
        let kind = LibraryType::Instrument;
        let root = client.get_root(kind).unwrap();
        let nodes =
            std::array::from_fn(|_| client.create_item(kind, &root.id, "Same", xml).unwrap());
        let item = view.update(|_, cx| {
            let panels = shell.read(cx).library_panels().unwrap();
            let item = panels.item.clone();
            panels
                .user
                .clone()
                .update(cx, |user, _| user.use_disposable(profile));
            item
        });
        let mut s = Self {
            view,
            shell,
            item,
            client,
            nodes,
            _dir: dir,
        };
        s.show(0);
        s
    }

    fn show(&mut self, index: usize) {
        let next = sqlite_content(&mut self.client, &self.nodes[index].id);
        self.view.update(|window, cx| {
            window.activate_window();
            self.shell.update(cx, |owner, cx| {
                assert!(owner.present_item(next, window, cx))
            });
        });
        self.view.run_until_parked();
    }

    fn check(&self, dirty: bool, expected: [&str; 3]) {
        self.view.read(|cx| {
            let item = self.item.read(cx);
            assert!(!item.busy);
            assert_eq!(item.dirty(cx), dirty, "{:?}", item.notice);
            let draft = item.draft.as_ref().unwrap();
            assert_eq!(
                [BlueX7Algorithm, BlueX7Transpose, BlueX7Feedback]
                    .map(|key| draft.short_value(key, cx).unwrap()),
                expected
            );
            let history = item.project.read(cx).history().unwrap();
            assert!(!history.dirty());
            assert_eq!(history.document().revision(), 0);
        });
    }

    fn scroll(&mut self, at: gpui::Point<gpui::Pixels>, delta: gpui::Point<gpui::Pixels>) {
        self.view
            .simulate_mouse_move(at, None, Modifiers::default());
        self.view.simulate_event(ScrollEvent {
            position: at,
            delta: ScrollDelta::Pixels(delta),
            touch_phase: TouchPhase::Started,
            ..Default::default()
        });
        self.view.run_until_parked();
    }

    fn choose_five(&mut self) {
        click(&mut self.view, ALGORITHM);
        // The menu scrolls to the current algorithm (19), leaving earlier
        // choices mounted but outside its clipped viewport.
        let selected = self
            .view
            .debug_bounds("library-blue-x7-algorithm-19")
            .unwrap()
            .center();
        self.scroll(selected, point(px(0.), px(1800.)));
        click(&mut self.view, "library-blue-x7-algorithm-5");
    }

    fn shortcut(&mut self, key: &str) {
        let modifier = if cfg!(target_os = "macos") {
            "cmd"
        } else {
            "ctrl"
        };
        self.view.simulate_keystrokes(&format!("{modifier}-{key}"));
        self.view.run_until_parked();
    }

    fn enter(&mut self, selector: &'static str, text: &str) {
        click(&mut self.view, selector);
        let modifier = if cfg!(target_os = "macos") {
            "cmd"
        } else {
            "ctrl"
        };
        self.view.simulate_keystrokes(&format!("{modifier}-a"));
        self.view
            .update(|_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.into())));
        self.view.simulate_keystrokes(&format!("{modifier}-v"));
        self.view.run_until_parked();
    }
}

#[gpui::test]
fn voice_choice_signed_pitch_and_feedback_publish_with_comments_once(cx: &mut TestAppContext) {
    let mut s = Studio::open(cx, &blue_x7_xml());
    let [first, other] = s.nodes.clone();
    let untouched = s.client.get_item_payload(&other.id).unwrap();
    let original = s.client.get_item_payload(&first.id).unwrap();
    let playback = s.view.update(|_, cx| {
        let player = s.shell.read(cx).player.clone();
        player.update(cx, |player, _| player.watch_edits())
    });
    let before = s.client.get_snapshot().unwrap();
    s.check(false, ["19", "0", "6"]);
    s.choose_five();
    s.check(true, ["5", "0", "6"]);
    s.enter(TRANSPOSE, "+12");
    s.enter(FEEDBACK, "8");
    comments(&s.item, &mut s.view, "Library voice notes");
    click(&mut s.view, "library-save");
    s.check(true, ["5", "+12", "8"]);
    assert!(s.view.read(|cx| {
        s.item
            .read(cx)
            .notice
            .as_ref()
            .unwrap()
            .contains("Feedback")
    }));
    assert_eq!(s.client.get_snapshot().unwrap(), before);
    let old = s.view.read(|cx| s.item.read(cx).request);
    s.show(1);
    s.view.update(|window, cx| {
        s.item
            .update(cx, |item, cx| item.choose_algorithm(old, 7, window, cx))
    });
    s.check(false, ["19", "0", "6"]);
    click(&mut s.view, "library-next-draft");
    s.check(true, ["5", "+12", "8"]);
    s.enter(FEEDBACK, "2");
    s.view.dispatch_action(crate::SaveProject);
    s.view.run_until_parked();
    s.check(false, ["5", "12", "2"]);
    s.view.update(|window, cx| {
        let draft = s.item.read(cx).draft.as_ref().unwrap();
        assert!(
            draft
                .short
                .iter()
                .any(|(k, e)| *k == BlueX7Feedback && e.focus_handle(cx).is_focused(window))
        );
    });
    let saved = s.client.get_snapshot().unwrap();
    assert_eq!(saved.content_revision, before.content_revision + 1);
    assert_eq!(
        s.client.get_node(&first.id).unwrap().revision,
        first.revision + 1
    );
    let reopened = sqlite_content(&mut s.client, &first.id);
    let resource = reopened.model.unwrap().resource;
    let voice = resource.blue_x7().unwrap();
    for (key, expected) in [
        ("common.algorithm", 5),
        ("common.transpose", 36),
        ("common.feedback", 2),
    ] {
        assert_eq!(
            voice.controls.iter().find(|c| c.key == key).unwrap().value,
            expected
        );
    }
    assert!(
        resource
            .editor_fields()
            .iter()
            .any(|f| f.key == Comments && f.value == "Library voice notes")
    );
    assert_eq!(s.client.get_item_payload(&other.id).unwrap(), untouched);
    let published = s.client.get_item_payload(&first.id).unwrap();
    check_transferred_voices(&original.payload_xml, &published.payload_xml);
    s.enter(TRANSPOSE, "+12");
    click(&mut s.view, "library-save");
    s.check(false, ["5", "12", "2"]);
    assert_eq!(s.client.get_snapshot().unwrap(), saved);
    assert_eq!(s.client.get_item_payload(&first.id).unwrap(), published);
    assert!(!playback.load(std::sync::atomic::Ordering::Acquire));
}

#[gpui::test]
fn composition_revert_and_revision_conflict_never_target_a_peer(cx: &mut TestAppContext) {
    let xml = blue_x7_xml();
    let mut s = Studio::open(cx, &xml);
    let [first, other] = s.nodes.clone();
    let next = sqlite_content(&mut s.client, &other.id);
    s.view.update(|window, cx| {
        let field = s
            .item
            .read(cx)
            .draft
            .as_ref()
            .unwrap()
            .short
            .iter()
            .find(|(key, _)| *key == BlueX7Transpose)
            .unwrap()
            .1
            .clone();
        field.update(cx, |state, cx| {
            state.replace_and_mark_text_in_range(None, "五", None, window, cx)
        });
        s.shell.update(cx, |owner, cx| {
            assert!(!owner.present_item(next, window, cx))
        });
        s.item.update(cx, |item, cx| {
            item.choose_algorithm(item.request, 1, window, cx);
            assert!(item.start_publish(false, window, cx).is_none());
            item.revert(window, cx);
            assert!(item.draft.as_ref().unwrap().composing(cx));
        });
        field.update(cx, |state, cx| state.unmark_text(window, cx));
    });
    s.view.run_until_parked();
    click(&mut s.view, "library-revert");
    s.check(false, ["19", "0", "6"]);
    s.enter(TRANSPOSE, "-24");
    let peer = s
        .client
        .update_item(&first.id, first.revision, "Peer", &xml)
        .unwrap();
    click(&mut s.view, "library-save");
    click(&mut s.view, "library-item-conflict-cancel");
    s.check(true, ["19", "-24", "6"]);
    assert_eq!(s.client.get_node(&first.id).unwrap(), peer);
    click(&mut s.view, "library-resolve-conflict");
    click(&mut s.view, "library-item-conflict-reload");
    s.check(false, ["19", "0", "6"]);
}

#[gpui::test]
fn automated_voice_controls_remain_read_only_during_metadata_edits(cx: &mut TestAppContext) {
    let xml = blue_x7_xml().replace("automationEnabled=\"false\"", "automationEnabled=\"true\"");
    let mut s = Studio::open(cx, &xml);
    click(&mut s.view, ALGORITHM);
    assert!(s.view.debug_bounds("library-blue-x7-algorithm-5").is_none());
    s.enter(TRANSPOSE, "4");
    s.enter(FEEDBACK, "1");
    s.check(false, ["19", "0", "6"]);
    comments(&s.item, &mut s.view, "Automated");
    click(&mut s.view, "library-save");
    s.check(false, ["19", "0", "6"]);
    assert_eq!(
        s.client.get_node(&s.nodes[0].id).unwrap().revision,
        s.nodes[0].revision + 1
    );
}

// Use the exact two SQLite payloads, including the name assigned by the
// store. Exercise the same typed clipboard and history as Orchestra Paste.
fn check_transferred_voices(original: &str, saved: &str) {
    use blue_data::project::{
        ArrangementEdit, InstrumentClipboard, ProjectDocument, ProjectOperation,
    };
    let load = |xml: &str| {
        let mut doc = ProjectDocument::default();
        assert!(doc.load_xml(xml, "Library voices", "voices").ok);
        doc
    };
    let paste = |doc: &mut ProjectDocument, xml: &str| {
        let patch = doc.arrangement_patch(ArrangementEdit::Paste {
            insert_after: Some(doc.instrument_targets().last().unwrap().id.clone()),
            clipboard: InstrumentClipboard::from_library_xml(xml).unwrap(),
        });
        doc.submit(ProjectOperation::Arrangement(patch))
            .unwrap()
            .unwrap()
    };
    let mut doc = load(&test_support::SINE.replace(
        "<score>i1 0 2 440 0.2</score>",
        "<score>i2 0 0.5 440 90\ni3 1 0.5 440 90</score>",
    ));
    paste(&mut doc, original);
    let clean = doc.history_state();
    let first = doc.instrument_targets()[1].id.clone();
    let old = doc.blue_x7(&first).unwrap();
    let second = paste(&mut doc, saved);
    let key = doc.instrument_targets()[2].id.clone();
    let new = doc.blue_x7(&key).unwrap();
    let xml = doc.project().unwrap().checked_save_xml().unwrap();
    let redo = doc.replay(&second.inverse).unwrap();
    assert_eq!(doc.history_state(), clean);
    assert_eq!(doc.blue_x7(&first).unwrap(), old);
    assert_eq!(doc.instrument_targets().len(), 2);
    doc.replay(&redo.inverse).unwrap();
    assert_eq!(doc.instrument_targets()[2].id, key);
    for project in [&doc, &load(&xml)] {
        let ids = project.instrument_targets();
        assert_eq!(project.blue_x7(&ids[1].id).unwrap(), old);
        assert_eq!(project.blue_x7(&ids[2].id).unwrap(), new);
        assert_eq!(project.project().unwrap().checked_save_xml().unwrap(), xml);
        for csd in [
            project.to_realtime_playback_csd().unwrap().csd_text,
            project.to_disk_csd().unwrap(),
        ] {
            for (num, algorithm) in [(2, 19), (3, 5)] {
                let voice = csd
                    .split_once(&format!("instr {num}\t;"))
                    .unwrap()
                    .1
                    .split_once("endin")
                    .unwrap()
                    .0;
                assert!(voice.contains(&format!("if iAlgo == {} then", algorithm - 1)));
                assert!(voice.contains(&format!("aOut = dx7_algo_{algorithm:02}(")));
            }
        }
    }
}

#[gpui::test]
fn choosing_only_an_algorithm_from_tree_preview_routes_save_to_the_library(
    cx: &mut TestAppContext,
) {
    let mut s = Studio::open(cx, &blue_x7_xml());
    let before = s.client.get_snapshot().unwrap();
    let root = s.client.get_root(LibraryType::Instrument).unwrap();
    s.view.dispatch_action(crate::ShowLibraries);
    s.view.run_until_parked();
    for id in [&root.id, &s.nodes[0].id] {
        click(&mut s.view, format!("library-row-{id}").leak());
    }
    s.view.update(|window, cx| {
        let tree = &s.shell.read(cx).library_panels().unwrap().user;
        assert!(tree.focus_handle(cx).is_focused(window));
    });
    s.choose_five();
    s.check(true, ["5", "0", "6"]);
    s.view
        .update(|window, cx| assert!(s.item.read(cx).focus.is_focused(window)));
    s.shortcut("s");
    s.check(false, ["5", "0", "6"]);
    assert_eq!(
        s.client.get_snapshot().unwrap().content_revision,
        before.content_revision + 1
    );
}

#[gpui::test]
fn scrolled_feedback_stays_visible_during_correction_and_save(cx: &mut TestAppContext) {
    let mut s = Studio::open(cx, &blue_x7_xml());
    s.view.simulate_resize(size(px(900.), px(650.)));
    for _ in 0..20 {
        s.view.dispatch_action(crate::zoom::ZoomIn);
    }
    s.view.run_until_parked();
    assert_eq!(cx.read(crate::zoom::percent), 300);
    let port = s.view.debug_bounds("library-editor-viewport").unwrap();
    for vertical in [true, false] {
        let field = s.view.debug_bounds(FEEDBACK).unwrap();
        let offset = port.center() - field.center();
        s.scroll(
            port.center(),
            if vertical {
                point(px(0.), offset.y)
            } else {
                point(offset.x, px(0.))
            },
        );
    }
    let check_view = |s: &mut Studio| {
        let field = s.view.debug_bounds(FEEDBACK).unwrap();
        let port = s.view.debug_bounds("library-editor-viewport").unwrap();
        assert!(
            port.contains(&field.center()),
            "Feedback {field:?} outside {port:?}, message {:?}",
            s.view.read(|cx| s.item.read(cx).notice.clone())
        );
    };
    check_view(&mut s);
    for (value, dirty) in [("8", true), ("2", false)] {
        s.enter(FEEDBACK, value);
        s.shortcut("s");
        s.check(dirty, ["19", "0", value]);
        check_view(&mut s);
        s.view.update(|window, cx| {
            let draft = s.item.read(cx).draft.as_ref().unwrap();
            assert!(
                draft
                    .short
                    .iter()
                    .any(|(k, e)| *k == BlueX7Feedback && e.focus_handle(cx).is_focused(window))
            );
        });
    }
}
