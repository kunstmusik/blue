//! Opt-in headless timing probe for the effect sharing experiment.
use super::{PRE_GAIN, assert_history, click, menu, mixer, project_key, setup_with_xml};
use crate::project::ProjectEditor;
use blue_data::project::EffectSnapshot;
use gpui_kit::{
    self as gpui, AnyWindowHandle, ClipboardItem, Entity, Modifiers, TestAppContext,
    VisualTestContext, component::input::Paste,
};
use serde_json::json;
use std::{
    cell::{Cell, RefCell},
    hint::black_box,
    path::PathBuf,
    time::{Duration, Instant},
};

const INPUTS: [&str; 2] = ["study.blue", "nested.blue"];
const FIELDS: &str = "effect-definition-fields";
const NAME: &str = "effect-definition-name";
const EDITED: &str = "Probe Gain";
const WARMUPS: usize = 4;
const SAMPLES: usize = 12;

thread_local! {
    static DRAFT: Cell<Option<Duration>> = const { Cell::new(None) };
    static MEASURE_DRAFT: Cell<bool> = const { Cell::new(false) };
    static PAINT: RefCell<Option<Paint>> = const { RefCell::new(None) };
}

struct Paint {
    window: AnyWindowHandle,
    key: String,
    revision: u32,
    started: Instant,
    first_match: Option<Duration>,
    row_draws: usize,
}

pub(in crate::workbench) fn start_draft() -> Option<Instant> {
    MEASURE_DRAFT.get().then(Instant::now)
}

pub(in crate::workbench) fn finish_draft(started: Option<Instant>) {
    if let Some(started) = started {
        DRAFT.set(Some(started.elapsed()));
    }
}

pub(in crate::workbench) fn tracks_row(key: &str) -> bool {
    PAINT.with_borrow(|paint| paint.as_ref().is_some_and(|paint| paint.key == key))
}

pub(in crate::workbench) fn row_painted(
    window: AnyWindowHandle,
    key: &str,
    revision: u32,
    name: &str,
) {
    PAINT.with_borrow_mut(|paint| {
        let Some(paint) = paint else { return };
        if paint.window == window && paint.key == key {
            paint.row_draws += 1;
            if paint.first_match.is_none() && paint.revision == revision && name == EDITED {
                paint.first_match = Some(paint.started.elapsed());
            }
        }
    });
}

fn revision(cx: &TestAppContext, project: &Entity<ProjectEditor>) -> u32 {
    cx.read(|cx| project.read(cx).history().unwrap().document().revision())
}

fn snapshot(cx: &TestAppContext, project: &Entity<ProjectEditor>, key: &str) -> EffectSnapshot {
    cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .effect_snapshot(key)
            .unwrap()
    })
}

fn open_draft(view: &mut VisualTestContext) -> (Duration, Duration) {
    menu(view, PRE_GAIN);
    let at = view.debug_bounds("mixer-edit-effect").unwrap().center();
    MEASURE_DRAFT.set(true);
    let started = Instant::now();
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
    let settled = started.elapsed();
    MEASURE_DRAFT.set(false);
    let created = DRAFT.take().expect("existing effect draft must be created");
    assert!(view.debug_bounds(FIELDS).is_some());
    (created, settled)
}

fn accept(view: &mut VisualTestContext, key: &str, revision: u32) -> (Duration, Duration, usize) {
    let at = view.debug_bounds("effect-definition-ok").unwrap().center();
    let window = view.update(|window, _| window.window_handle());
    PAINT.set(Some(Paint {
        window,
        key: key.to_owned(),
        revision,
        started: Instant::now(),
        first_match: None,
        row_draws: 0,
    }));
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
    let paint = PAINT.take().unwrap();
    let settled = paint.started.elapsed();
    assert!(view.debug_bounds(FIELDS).is_none());
    (
        paint
            .first_match
            .expect("Mixer row must paint the accepted revision and name"),
        settled,
        paint.row_draws,
    )
}

#[gpui::test]
#[ignore = "opt-in scheduling probe, requires BLUE_EFFECT_GPUI_INPUTS from effect_sharing prepare"]
fn effect_definition_paint_probe(cx: &mut TestAppContext) {
    let inputs = PathBuf::from(
        std::env::var_os("BLUE_EFFECT_GPUI_INPUTS").expect("set BLUE_EFFECT_GPUI_INPUTS"),
    );
    for input in INPUTS {
        let path = inputs.join(input);
        let xml = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let (_dir, _shell, project, mut view) = setup_with_xml(cx, &xml);
        let master = &mixer(cx, &project).channels[2];
        let pre = &master.pre[0].id;
        let post = &master.post[0].id;
        let before = snapshot(cx, &project, pre);
        let other = snapshot(cx, &project, post);
        assert_ne!(pre, post);
        assert_eq!(before.name, other.name);
        let mut after = before.clone();
        after.name = EDITED.into();

        for sample in 0..WARMUPS + SAMPLES {
            let initial_revision = revision(cx, &project);
            let clone_cost = cx.read(|cx| {
                let document = project.read(cx).history().unwrap().document();
                let started = Instant::now();
                let copy = black_box(document.clone());
                let elapsed = started.elapsed();
                assert_eq!(copy.revision(), initial_revision);
                elapsed
            });
            let (draft_create, open_settled) = open_draft(&mut view);
            click(&mut view, NAME);
            project_key(&mut view, "a");
            view.update(|_, cx| cx.write_to_clipboard(ClipboardItem::new_string(EDITED.into())));
            view.dispatch_action(Paste);
            view.run_until_parked();
            assert_eq!(revision(cx, &project), initial_revision);

            let expected = initial_revision + 1;
            let (first_paint, accept_settled, row_draws) = accept(&mut view, pre, expected);
            assert_eq!(revision(cx, &project), expected);
            assert_eq!(snapshot(cx, &project, pre), after);
            assert_eq!(snapshot(cx, &project, post), other);
            assert_history(cx, &project, true, Some("Edit Project Effect"));

            project_key(&mut view, "alt-z");
            assert_eq!(snapshot(cx, &project, pre), before);
            assert_history(cx, &project, false, None);
            if sample >= WARMUPS {
                eprintln!(
                    "{}",
                    json!({
                        "input": input,
                        "xml_bytes": xml.len(),
                        "sample": sample - WARMUPS + 1,
                        "document_clone_ns": clone_cost.as_nanos(),
                        "draft_create_ns": draft_create.as_nanos(),
                        "open_until_parked_ns": open_settled.as_nanos(),
                        "accept_to_matching_row_paint_ns": first_paint.as_nanos(),
                        "accept_until_parked_ns": accept_settled.as_nanos(),
                        "accept_row_draws": row_draws,
                        "accepted_revision": expected,
                    }),
                );
            }
        }
    }
}
