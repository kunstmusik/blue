//! Run via BLUE_SHARE_GPUI_TEST=1 node --test rust/libraries/share.test.mjs.
//! The fixture builds a loopback-only helper. Never discover a production helper here.
use super::super::Session;
use crate::{test_support, workbench::Playback};
use blue_host::libraries::{Client, LibraryType, Profile, Runtime};
use gpui_kit::{self as gpui, TestAppContext};
use std::{sync::Arc, time::Duration};

#[gpui::test]
#[ignore = "requires the disposable Blue Share catalog in the Node fixture"]
fn share_catalog_into_sqlite_leaves_project_untouched(cx: &mut TestAppContext) {
    let runtime = Runtime {
        node: std::env::var_os("BLUE_SHARE_TEST_NODE").unwrap().into(),
        helper: std::env::var_os("BLUE_SHARE_TEST_HELPER").unwrap().into(),
    };
    let (dir, shell, mut view) = test_support::open_score(cx, test_support::SINE, true);
    let profile = Profile::at(&dir.path().join("profile"), &dir.path().join("legacy")).unwrap();
    let project = view.update(|_, cx| {
        let owner = shell.read(cx);
        let Playback::Project(project) = &owner.playback else {
            panic!()
        };
        let project = project.clone();
        let library = owner.library_panels().unwrap().user.clone();
        library.update(cx, |lib, _| {
            lib.use_disposable(runtime.clone(), profile.clone())
        });
        project
    });
    let state = |cx: &gpui::App| {
        let h = project.read(cx).history().unwrap();
        (
            h.document().revision(),
            h.state(),
            h.undo_label(),
            h.redo_label(),
            h.dirty(),
        )
    };
    let before = cx.read(state);
    view.update(|window, _| window.refresh());
    view.run_until_parked();
    view.dispatch_action(crate::OpenBlueShare);
    view.run_until_parked();
    let dialog = cx.read(|cx| cx.global::<Session>().dialog.upgrade().unwrap());
    let key = cx.read(|cx| {
        let d = dialog.read(cx);
        assert_eq!(
            d.public.items.len(),
            1,
            "{:?} {:?}",
            d.open_error,
            d.public.problem
        );
        d.public.items[0].key()
    });
    view.update(|_, cx| dialog.update(cx, |d, cx| d.load_detail(key, cx)));
    view.run_until_parked();
    view.update(|_, cx| {
        dialog.update(cx, |d, cx| {
            assert_eq!(d.detail.as_ref().unwrap().author.name, "Fixture Author");
            d.import(cx);
            d.import(cx);
        })
    });
    view.run_until_parked();
    cx.read(|cx| {
        assert!(
            matches!(dialog.read(cx).import_feedback, Some((true, _))),
            "{:?}",
            dialog.read(cx).import_feedback
        )
    });
    assert_eq!(before, cx.read(state));
    let (mut peer, _) =
        Client::open(&runtime, &profile, Duration::from_secs(15), Arc::default()).unwrap();
    let root = peer.get_root(LibraryType::Instrument).unwrap();
    let folders = peer.list_children(&root.id).unwrap();
    let imported = folders
        .iter()
        .find(|n| n.display_name == "Imported Instruments")
        .unwrap();
    let items = peer.list_children(&imported.id).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].display_name, "Local Tone");
}
