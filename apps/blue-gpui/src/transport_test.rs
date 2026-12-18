use super::{
    Command, Playback, Preview, Workbench,
    transport::{clock, position},
    zoom_test::{init, open},
};
use crate::Input;
use gpui_kit::{self as gpui, App, Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use std::sync::atomic::Ordering;

const XML: &str = include_str!("../samples/Untitled.blue");

fn setup(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<Preview>,
    VisualTestContext,
) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cues.blue");
    let xml = XML.replacen("<score>", r#"<markersList><marker name="A" time="1"/><marker name="B" time="3"/></markersList>
    <score><timeContext><tempoMap><enabled>true</enabled><beatTempoPair beat="0" tempo="120"/></tempoMap></timeContext>"#,1);
    std::fs::write(&path, xml).unwrap();
    let (shell, view) = open(cx, Input::from(Preview::open(path, true)));
    view.run_until_parked();
    let p = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        assert!(p.read(cx).csd.is_some(), "{:?}", p.read(cx).diagnostics);
        p.clone()
    });
    (dir, shell, p, view)
}

fn click(view: &mut VisualTestContext, id: &'static str) {
    let b = view.debug_bounds(id).unwrap_or_else(|| panic!("{id}"));
    view.simulate_click(b.center(), Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn cues_undo_save_and_follow_share_one_document(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx);
    let patch = |cx: &App| project.read(cx).transport.as_ref().unwrap().patch.clone();
    let dirty = |cx: &App| project.read(cx).history.as_ref().unwrap().dirty();
    let start = cx.read(patch);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let (editor, csd) = cx.read(|cx| {
        let p = project.read(cx);
        (p.draft.as_ref().unwrap().score.clone(), p.csd.clone())
    });
    assert_eq!(start.range.start, 0.);
    click(&mut view, "blue-follow");
    assert!(!cx.read(|cx| project.read(cx).follow));
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-shift-f"
    } else {
        "ctrl-shift-f"
    });
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).follow));
    assert!(!cx.read(dirty));
    let prepare = |v: &mut VisualTestContext| {
        v.update(|_, cx| {
            player.update(cx, |p, cx| {
                cx.notify();
                p.prepare()
            })
        })
    };
    let token = prepare(&mut view);
    click(&mut view, "blue-next");
    assert!(token.load(Ordering::Acquire));
    let one = cx.read(patch);
    assert_eq!(one.range.start, 1.);
    cx.read(|cx| {
        let p = project.read(cx);
        assert_eq!(
            position(p.transport.as_ref().unwrap(), Some(0.75)),
            ("2.50".into(), "0:01.250".into())
        );
        assert_eq!(
            p.history.as_ref().unwrap().undo_label(),
            Some("Move to next marker")
        );
        assert_ne!(p.csd, csd);
        assert_eq!(p.draft.as_ref().unwrap().score, editor);
    });
    click(&mut view, "blue-next");
    assert_eq!(cx.read(patch).range.start, 3.);
    click(&mut view, "blue-previous");
    assert_eq!(cx.read(patch).range.start, 1.);
    click(&mut view, "blue-loop");
    assert!(cx.read(patch).range.looping);
    view.dispatch_action(crate::SaveProject);
    view.run_until_parked();
    assert!(!cx.read(dirty));
    let saved = Preview::open(dir.path().join("cues.blue"), false);
    assert_eq!(saved.transport.unwrap().patch.range, cx.read(patch).range);
    assert_eq!(saved.csd, cx.read(|cx| project.read(cx).csd.clone()));
    let undo = prepare(&mut view);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert!(undo.load(Ordering::Acquire));
    assert_eq!(cx.read(patch).range, one.range);
    assert!(cx.read(dirty));
    let redo = prepare(&mut view);
    view.dispatch_action(crate::RedoProject);
    view.run_until_parked();
    assert!(redo.load(Ordering::Acquire));
    assert!(!cx.read(dirty));
    click(&mut view, "blue-rewind");
    let rewound = cx.read(patch);
    assert_eq!(rewound.range.start, 0.);
    assert_eq!(rewound.range.end, -1.);
    assert!(rewound.range.looping);
    assert_eq!(rewound.document, start.document);
    assert_eq!(cx.read(|cx| project.read(cx).csd.clone()), csd);
}

#[gpui::test]
fn draft_and_stale_range_cannot_stop_a_run_or_replace_text(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    let patch = |cx: &App| project.read(cx).transport.as_ref().unwrap().patch.clone();
    let old = cx.read(patch);
    click(&mut view, "blue-next");
    let current = cx.read(patch);
    let token = view.update(|window, cx| {
        let token = shell.read(cx).player.clone().update(cx, |p, cx| {
            cx.notify();
            p.prepare()
        });
        shell.update(cx, |s, cx| {
            s.project_command(Command::Transport(&old, "Stale"), window, cx)
        });
        assert_eq!(patch(cx), current);
        let editor = project.read(cx).draft.as_ref().unwrap().score.clone();
        editor.update(cx, |e, cx| {
            e.set_value("i1 0 1 220\ni1 1 1 660", window, cx)
        });
        token
    });
    view.run_until_parked();
    click(&mut view, "blue-loop");
    click(&mut view, "blue-rewind");
    click(&mut view, "timeline-tick-2");
    assert_eq!(cx.read(patch), current);
    assert!(!token.load(Ordering::Acquire));
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
    click(&mut view, "blue-stop");
    assert!(token.load(Ordering::Acquire));
    view.dispatch_action(crate::ApplyProject);
    view.run_until_parked();
    cx.read(|cx| {
        let preview = project.read(cx);
        let csd = preview.csd.as_ref().unwrap();
        assert!(csd.contains("660"));
        assert!(!csd.contains("i1 0 1 220"));
        assert!(
            preview.history.as_ref().unwrap().document().score_targets()[0]
                .text
                .contains("220")
        );
    });
    view.dispatch_action(crate::UndoProject);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(patch).range, old.range);
    assert!(!cx.read(|cx| project.read(cx).history.as_ref().unwrap().dirty()));
}

#[gpui::test]
fn toolbar_adapts_without_overlapping_the_clock_or_view_menu(cx: &mut TestAppContext) {
    let (_dir, _shell, _project, mut view) = setup(cx);
    for rem in [
        14, 16, 18, 21, 23, 24, 27, 32, 38, 41, 52, 64, 69, 73, 74, 77, 90,
    ] {
        view.simulate_resize(size(px(rem as f32 * 16.), px(780.)));
        view.run_until_parked();
        let mut right = px(0.);
        for item in [
            "blue-file",
            "blue-previous",
            "blue-next",
            "blue-rewind",
            "blue-play",
            "blue-stop",
            "blue-follow",
            "blue-loop",
            "blue-time",
            "blue-view",
            "blue-more",
            "blue-reset-layout",
        ] {
            if let Some(b) = view.debug_bounds(item) {
                assert!(
                    b.left() >= right && b.right() <= px(rem as f32 * 16.),
                    "{rem}rem {item} {b:?} previous {right:?}"
                );
                right = b.right();
            }
        }
        assert_eq!(view.debug_bounds("blue-time").is_some(), rem >= 21);
        assert_eq!(view.debug_bounds("blue-range").is_some(), rem >= 52);
        assert_eq!(view.debug_bounds("blue-stop").is_some(), rem >= 16);
    }
}

#[test]
fn clock_carries_milliseconds_across_minutes() {
    assert_eq!(clock(59.9997), "1:00.000");
    assert_eq!(clock(3600.012), "60:00.012");
    assert_eq!(clock(f64::INFINITY), "—");
}

#[test]
fn details_preserve_large_coordinates_and_display_the_effective_clock() {
    let mut t = Preview::untitled().transport.unwrap();
    t.patch.range.start = 100_000.;
    t.patch.range.end = 100_001.;
    let lines = super::transport::details(&t, Some(0.25));
    assert_eq!(
        lines,
        [
            "Beat 100000.25",
            "1666:40.250",
            "START  100000",
            "END  100001",
            "LENGTH  1"
        ]
    );
    t.patch.range.end = t.patch.range.start;
    assert_eq!(
        &super::transport::details(&t, None)[3..],
        ["END  —", "LENGTH  —"]
    );
}
