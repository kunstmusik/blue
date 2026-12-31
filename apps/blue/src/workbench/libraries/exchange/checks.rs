//! Drive the exchange reviews with synthesized picker and worker results.
use super::{Action, ExportPreview, Libraries, Operation, Outcome, Picked, Stage, Worker};
use blue_host::libraries::{ExportOutput, LibraryType, Profile};
use gpui_kit::{
    self as gpui, AppContext, Context, Entity, Modifiers, TestAppContext, VisualTestContext,
    Window, component::Root, px, size,
};
use std::{fs, path::Path};
use tempfile::TempDir;

const REVISION: u64 = 7;
const DESTINATION_BYTES: &[u8] = b"existing exported XML";
const FAILED_STORE_BYTES: &[u8] = b"existing damaged database";

fn setup(cx: &mut TestAppContext) -> (TempDir, Entity<Libraries>, VisualTestContext) {
    crate::test_support::init(cx);
    let directory = tempfile::tempdir().unwrap();
    let mut content = None;
    let window = cx.open_window(size(px(700.), px(525.)), |window, cx| {
        let panel = cx.new(|cx| {
            let mut panel = Libraries::new(window, cx);
            let path = directory.path();
            panel.use_disposable(Profile::at(path, path).unwrap());
            panel.revision = Some(REVISION);
            panel
        });
        content = Some(panel.clone());
        Root::new(panel, window, cx)
    });
    let view = VisualTestContext::from_window(window.into(), cx);
    view.run_until_parked();
    (directory, content.unwrap(), view)
}

fn arm(this: &mut Libraries, stage: Stage, window: &Window, cx: &mut Context<Libraries>) -> u64 {
    assert!(!this.exchange_pending());
    this.exchange.serial += 1;
    let serial = this.exchange.serial;
    this.exchange.current = Some(Operation {
        serial,
        window: window.window_handle(),
        revision: this.revision,
        worker: Worker::new(this.source().unwrap(), cx.background_executor().clone()),
        stage,
    });
    serial
}

fn existing_export(path: &Path, revision: u64) -> ExportPreview {
    ExportPreview {
        preview_token: "scope-owned-preview".into(),
        content_revision: revision,
        outputs: vec![ExportOutput {
            library_type: LibraryType::Udo,
            target_path: path.to_owned(),
            item_count: 2,
            unsupported_preserved_count: 0,
            overwrites_existing: true,
        }],
        unrepresentable_count: 0,
    }
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let at = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"))
        .center();
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn cancelling_an_export_review_leaves_existing_destination_bytes(cx: &mut TestAppContext) {
    let (directory, panel, mut view) = setup(cx);
    let target = directory.path().join("udoLibrary.xml");
    fs::write(&target, DESTINATION_BYTES).unwrap();
    view.update(|window, cx| {
        panel.update(cx, |this, cx| {
            let serial = arm(this, Stage::Preparing, window, cx);
            this.finish_exchange(
                Ok(Outcome::ExportReview(existing_export(&target, REVISION))),
                window,
                cx,
            );
            assert!(this.exchange_current(serial, window));
            assert!(this.exchange_pending());
            assert!(!this.exchange_writing());
        });
    });
    view.run_until_parked();
    crate::style::probe::Probe::assert_named_dialog(&mut view, "Review Library Export");
    click(&mut view, "library-exchange-cancel");
    view.update(|_, cx| assert!(!panel.read(cx).exchange_pending()));
    assert!(view.debug_bounds("library-exchange-dialog").is_none());
    assert_eq!(fs::read(&target).unwrap(), DESTINATION_BYTES);
}

#[gpui::test]
fn confirming_recovery_retires_review_and_reports_worker_failure(cx: &mut TestAppContext) {
    let (directory, panel, mut view) = setup(cx);
    let database = directory.path().join("blue_libraries.sqlite");
    fs::write(&database, FAILED_STORE_BYTES).unwrap();
    // Block the lease companion path with a directory so native recovery fails
    // before touching the damaged database.
    let lease_path = directory.path().join("blue_libraries.sqlite.lease.sqlite");
    fs::create_dir_all(&lease_path).unwrap();

    for button in ["library-exchange-cancel", "library-exchange-confirm"] {
        view.update(|window, cx| {
            panel.update(cx, |this, cx| {
                this.revision = None;
                this.failure = Some("Damaged test database".into());
                this.begin_exchange(Action::Fresh, window, cx);
                assert!(this.exchange_pending());
                assert!(!this.exchange_writing());
            });
        });
        view.run_until_parked();
        crate::style::probe::Probe::assert_named_dialog(&mut view, "Create a Fresh Library?");
        click(&mut view, button);
        view.update(|_, cx| {
            let this = panel.read(cx);
            assert!(!this.exchange_pending());
            let failure = this.failure.as_deref().expect("recovery is still needed");
            if button == "library-exchange-cancel" {
                assert_eq!(failure, "Damaged test database");
            } else {
                // Recovery hits the real native worker and fails before writing.
                assert_ne!(failure, "Damaged test database");
            }
        });
        assert!(view.debug_bounds("library-exchange-dialog").is_none());
        assert_eq!(fs::read(&database).unwrap(), FAILED_STORE_BYTES);
    }
}

#[gpui::test]
fn stale_exchange_reviews_and_old_picker_results_do_not_replace_current_state(
    cx: &mut TestAppContext,
) {
    let (directory, panel, mut view) = setup(cx);
    let target = directory.path().join("udoLibrary.xml");
    fs::write(&target, DESTINATION_BYTES).unwrap();

    view.update(|window, cx| {
        panel.update(cx, |this, cx| {
            let old = arm(this, Stage::Picking, window, cx);
            this.cancel_exchange(cx);
            let current = arm(this, Stage::Preparing, window, cx);
            this.exchange_picked(old, Ok(None::<Picked>), window, cx);
            assert!(this.exchange_current(current, window));
            this.finish_exchange(
                Ok(Outcome::ExportReview(existing_export(
                    &target,
                    REVISION - 1,
                ))),
                window,
                cx,
            );
            assert!(!this.exchange_pending());
            assert!(
                this.exchange_status()
                    .is_some_and(|status| status.contains("Libraries changed"))
            );
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds("library-exchange-dialog").is_none());
    assert_eq!(fs::read(&target).unwrap(), DESTINATION_BYTES);
}

#[gpui::test]
fn cancelling_the_pane_does_not_retire_a_publishing_exchange(cx: &mut TestAppContext) {
    let (_directory, panel, mut view) = setup(cx);
    view.update(|window, cx| {
        panel.update(cx, |this, cx| {
            let serial = arm(this, Stage::Publishing, window, cx);
            this.cancel_exchange(cx);
            assert!(this.exchange_writing());
            assert!(this.exchange_current(serial, window));

            this.finish_exchange(Ok(Outcome::Exported), window, cx);
            assert!(!this.exchange_writing());
            assert!(!this.exchange_pending());
            assert_eq!(this.exchange_status(), Some("Library export complete."));
        });
    });
}

#[gpui::test]
fn recovery_retiring_the_original_host_does_not_keep_its_selection(cx: &mut TestAppContext) {
    let (_directory, panel, mut view) = setup(cx);
    view.update(|window, cx| {
        panel.update(cx, |this, cx| {
            this.selected = Some("previous".into());
            this.expanded.insert("previous".into());
            arm(this, Stage::Publishing, window, cx);
            this.retire(cx);
            assert!(this.exchange_writing());
            this.finish_publication(Ok(Outcome::Recovered), cx);
            assert!(!this.exchange_pending());
            assert!(this.selected.is_none());
            assert!(this.expanded.is_empty());
        })
    });
}
