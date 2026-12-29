//! Hold real SQLite replies at the UI boundary and advance only the fake clock.
use super::{
    Outcome,
    drag::{gate_next, source},
    organization_fixture,
};
use gpui_kit::{self as gpui, Focusable, Modifiers, TestAppContext};
use std::time::Duration;

#[gpui::test]
fn rapid_search_keeps_the_last_page_inert_until_the_latest_reply(cx: &mut TestAppContext) {
    let (_dir, panel, mut view, [a, b]) = source(cx);
    let a_row: &'static str = format!("library-row-{}", a.id).leak();
    let b_row: &'static str = format!("library-row-{}", b.id).leak();
    let previous = view.debug_bounds(b_row).unwrap();
    let first = gate_next(&mut view, &panel);
    let input = view.update(|window, cx| {
        let input = panel.read(cx).search.state.clone();
        window.focus(&input.focus_handle(cx), cx);
        input.update(cx, |field, cx| field.replace_all("Voice A", window, cx));
        input
    });
    view.run_until_parked();
    assert_eq!(view.debug_bounds(b_row), Some(previous));
    assert!(view.debug_bounds("library-search-busy").is_none());
    view.simulate_click(previous.center(), Modifiers::default());
    view.run_until_parked();
    view.update(|window, cx| {
        let library = panel.read(cx);
        assert_eq!(library.selected.as_ref(), Some(&a.id));
        assert!(library.rows.is_empty() && library.pending_preview.is_none());
        assert!(input.focus_handle(cx).is_focused(window));
        input.update(cx, |field, cx| field.replace_all("Voice B", window, cx));
    });
    view.run_until_parked();
    let latest = gate_next(&mut view, &panel);
    first.release();
    view.run_until_parked();
    assert_eq!(view.debug_bounds(b_row), Some(previous));
    view.executor().advance_clock(Duration::from_millis(250));
    view.run_until_parked();
    assert!(view.debug_bounds("library-search-busy").is_some());
    assert_eq!(view.debug_bounds(b_row), Some(previous));
    latest.release();
    view.run_until_parked();
    assert!(view.debug_bounds("library-search-busy").is_none());
    assert!(view.debug_bounds(a_row).is_none());
    assert!(view.debug_bounds(b_row).is_some());
    view.update(|window, cx| {
        let library = panel.read(cx);
        assert!(library.retained.is_none());
        assert_eq!(library.rows.len(), 1);
        assert_eq!(library.rows[0].id(), b.id);
        assert!(library.selected_index().is_none());
        assert!(input.focus_handle(cx).is_focused(window));
    });
}

#[gpui::test]
fn clearing_restores_the_tree_and_only_a_current_error_replaces_it(cx: &mut TestAppContext) {
    let (panel, mut view, requests) = organization_fixture(cx);
    let folder = view.debug_bounds("library-row-Studies").unwrap();
    let (old, job) = view.update(|_, cx| {
        panel.update(cx, |this, cx| {
            this.set_query("S".into(), cx);
            (this.generation, this.next_job().unwrap())
        })
    });
    view.run_until_parked();
    assert_eq!(view.debug_bounds("library-row-Studies"), Some(folder));
    super::click_organization(&mut view, "library-row-root");
    view.update(|_, cx| {
        panel.update(cx, |this, cx| {
            this.set_query(String::new(), cx);
            this.completed(old, job, Outcome::Failed("obsolete".into()), cx);
            assert!(this.retained.is_none() && this.failure.is_none());
            assert!(this.expanded.contains("root"));
        });
    });
    view.executor().advance_clock(Duration::from_secs(1));
    view.run_until_parked();
    assert!(view.debug_bounds("library-search-busy").is_none());
    assert_eq!(view.debug_bounds("library-row-Studies"), Some(folder));
    view.update(|_, cx| {
        panel.update(cx, |this, cx| {
            this.set_query("Study".into(), cx);
            let job = this.next_job().unwrap();
            this.completed(
                this.generation,
                job,
                Outcome::Failed("unavailable".into()),
                cx,
            );
            assert!(this.retained.is_none());
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds("library-browse-failure").is_some());
    assert!(view.debug_bounds("library-row-Studies").is_none());
    assert!(requests.borrow().is_empty());
}

#[gpui::test]
fn search_retires_an_unsubmitted_inline_rename(cx: &mut TestAppContext) {
    search_during_rename(cx, false);
}

#[gpui::test]
fn search_during_a_rejected_rename_releases_the_editor_after_the_reply(cx: &mut TestAppContext) {
    search_during_rename(cx, true);
}

fn search_during_rename(cx: &mut TestAppContext, submit: bool) {
    let (panel, mut view, requests) = organization_fixture(cx);
    view.update(|window, cx| {
        panel.update(cx, |this, cx| {
            let index = this
                .rows
                .iter()
                .position(|row| row.id() == "Studies")
                .unwrap();
            this.select(index);
            window.focus(&this.focus, cx);
            cx.notify();
        });
    });
    view.run_until_parked();
    view.simulate_keystrokes("f2");
    view.run_until_parked();
    assert!(view.debug_bounds("library-inline-rename").is_some());
    view.simulate_input("New name");
    if submit {
        view.simulate_keystrokes("enter");
        view.run_until_parked();
    }
    view.update(|window, cx| {
        let input = panel.read(cx).search.state.clone();
        window.focus(&input.focus_handle(cx), cx);
        input.update(cx, |field, cx| field.replace_all("Voice", window, cx));
    });
    view.run_until_parked();
    view.update(|window, cx| {
        panel.update(cx, |this, cx| {
            assert_eq!(this.query, "Voice");
            this.set_query(String::new(), cx);
            if submit {
                assert!(this.organization_busy());
                this.organization_completed(
                    requests.borrow()[0].ticket,
                    Err(blue_host::libraries::Error::Rejected("conflict".into())),
                    window,
                    cx,
                );
            }
            assert!(!this.organization_busy());
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds("library-inline-rename").is_none());
    assert_eq!(requests.borrow().len(), usize::from(submit));
}
