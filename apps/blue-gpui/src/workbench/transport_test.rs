use super::{
    Command, Playback, ProjectEditor, Workbench,
    transport::format::{PlayheadClock, clock, playhead},
};
use crate::Input;
use crate::test_support::{init, open};
use gpui_kit::{self as gpui, App, Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use std::sync::atomic::Ordering;

use crate::test_support::UNTITLED as XML;

fn setup(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| crate::settings::install_at(dir.path().join("settings.json"), cx));
    let path = dir.path().join("cues.blue");
    let xml = XML.replacen("<score>", r#"<markersList><marker name="A" time="1"/><marker name="B" time="3"/></markersList>
    <score><timeContext><tempoMap><enabled>true</enabled><beatTempoPair beat="0" tempo="120"/></tempoMap></timeContext>"#,1);
    std::fs::write(&path, xml).unwrap();
    let (shell, view) = open(cx, Input::from(ProjectEditor::open(path, true)));
    view.run_until_parked();
    let p = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!()
        };
        assert!(p.read(cx).csd().is_some(), "{:?}", p.read(cx).diagnostics());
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
    let patch = |cx: &App| project.read(cx).transport().unwrap().patch.clone();
    let dirty = |cx: &App| project.read(cx).history().unwrap().dirty();
    let start = cx.read(patch);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let (editor, csd) = cx.read(|cx| {
        let p = project.read(cx);
        (p.draft.as_ref().unwrap().score.clone(), p.csd())
    });
    assert_eq!(start.range.start, 0.);
    click(&mut view, "blue-follow");
    assert!(!cx.read(|cx| shell.read(cx).follow(cx)));
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-shift-f"
    } else {
        "ctrl-shift-f"
    });
    view.run_until_parked();
    assert!(cx.read(|cx| shell.read(cx).follow(cx)));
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
            playhead(
                p.transport().unwrap(),
                one.range.start,
                PlayheadClock::Elapsed(0.75)
            ),
            ["2.50", "0:01.250"]
        );
        assert_eq!(
            p.history().unwrap().undo_label(),
            Some("Move to next marker")
        );
        assert_ne!(p.csd(), csd);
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
    let saved = ProjectEditor::open(dir.path().join("cues.blue"), false);
    assert_eq!(saved.transport().unwrap().patch.range, cx.read(patch).range);
    assert_eq!(saved.csd(), cx.read(|cx| project.read(cx).csd()));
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
    assert_eq!(cx.read(|cx| project.read(cx).csd()), csd);
}

#[gpui::test]
fn score_marker_and_loop_shortcuts_keep_character_input_local(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    let range = |cx: &App| project.read(cx).transport().unwrap().patch.range;
    view.update(|window, cx| {
        shell
            .read(cx)
            .timeline
            .as_ref()
            .unwrap()
            .read(cx)
            .surface_focus()
            .focus(window, cx);
    });
    view.run_until_parked();
    view.simulate_keystrokes("]");
    assert_eq!(cx.read(range).start, 1.);
    view.simulate_keystrokes("]");
    assert_eq!(cx.read(range).start, 3.);
    view.simulate_keystrokes("[");
    assert_eq!(cx.read(range).start, 1.);
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-l"
    } else {
        "ctrl-l"
    });
    assert!(cx.read(range).looping);

    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    let draft = view.update(|window, cx| {
        let draft = project.read(cx).draft.as_ref().unwrap().score.clone();
        draft.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.focus(window, cx);
        });
        draft
    });
    view.run_until_parked();
    let before = cx.read(range);
    view.simulate_keystrokes("[ ]");
    assert_eq!(cx.read(|cx| draft.read(cx).value().to_string()), "[]");
    assert_eq!(cx.read(range), before);
}

#[gpui::test]
fn f9_keeps_pending_preparation_and_shift_f9_distinct(cx: &mut TestAppContext) {
    let (_dir, shell, _project, mut view) = setup(cx);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    let token = view.update(|window, cx| {
        for (action, shift) in [
            (&crate::RenderStopProject as &dyn gpui::Action, false),
            (&crate::RenderAndPlay, true),
        ] {
            assert!(window.bindings_for_action(action).iter().any(|binding| {
                let keys = binding.keystrokes();
                keys.len() == 1 && keys[0].key() == "f9" && keys[0].modifiers().shift == shift
            }));
        }
        player.update(cx, |p, cx| {
            cx.notify();
            p.prepare()
        })
    });
    view.run_until_parked();
    view.simulate_keystrokes("f9");
    assert!(!token.load(Ordering::Acquire));
    assert!(cx.read(|cx| player.read(cx).preparing()));
}

#[gpui::test]
fn cancelled_save_as_restores_loop_after_redraw(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    let looping = |cx: &App| project.read(cx).transport().unwrap().patch.range.looping;
    assert!(!cx.read(looping));

    view.dispatch_action(crate::SaveAsProject);
    view.run_until_parked();
    assert!(cx.did_prompt_for_new_path());
    view.simulate_resize(size(px(1100.), px(800.)));
    view.run_until_parked();
    click(&mut view, "blue-loop");
    assert!(!cx.read(looping));

    cx.simulate_new_path_selection(|_| None);
    view.run_until_parked();
    click(&mut view, "blue-loop");
    assert!(cx.read(looping));
}

#[gpui::test]
fn draft_and_stale_range_cannot_stop_a_run_or_replace_text(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    let patch = |cx: &App| project.read(cx).transport().unwrap().patch.clone();
    let old = cx.read(patch);
    click(&mut view, "blue-next");
    let current = cx.read(patch);
    let token = view.update(|window, cx| {
        let token = shell.read(cx).player.clone().update(cx, |p, cx| {
            cx.notify();
            p.prepare()
        });
        shell.update(cx, |s, cx| {
            s.project_command(
                Command::Operation(
                    Box::new(blue_data::project::ProjectOperation::Transport(old.clone())),
                    "Stale",
                ),
                window,
                cx,
            )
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
        let csd = preview.csd().unwrap();
        assert!(csd.contains("660"));
        assert!(!csd.contains("i1 0 1 220"));
        assert!(
            preview.history().unwrap().document().score_targets()[0]
                .text
                .contains("220")
        );
    });
    view.dispatch_action(crate::UndoProject);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(patch).range, old.range);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn transport_matches_electron_geometry_and_reflows(cx: &mut TestAppContext) {
    let (_dir, _shell, _project, mut view) = setup(cx);
    for width in [
        160, 186, 312, 354, 418, 420, 699, 700, 1100, 1189, 1190, 1200, 1359, 1360, 1440,
    ] {
        let width = width as f32;
        view.simulate_resize(size(px(width), px(780.)));
        view.run_until_parked();
        let mut bounds = |id| {
            view.debug_bounds(id)
                .unwrap_or_else(|| panic!("{width} {id}"))
        };
        let bar = bounds("blue-toolbar");
        let playhead = bounds("blue-time");
        let play = bounds("blue-play");
        let stop = bounds("blue-stop");
        assert_eq!(play.size, size(px(36.), px(36.)), "width {width}");
        assert_eq!(play.right() + px(6.), stop.left());
        assert!(stop.right() <= px(width));
        assert!(playhead.left() >= px(0.) && playhead.right() <= px(width));
        if width >= 354. {
            for (i, id) in [
                "blue-previous",
                "blue-next",
                "blue-rewind",
                "blue-play",
                "blue-stop",
                "blue-follow",
                "blue-loop",
                "blue-audio",
            ]
            .into_iter()
            .enumerate()
            {
                assert_eq!(bounds(id).left(), px(12. + i as f32 * 42.), "{width} {id}");
                assert_eq!(bounds(id).size, play.size);
            }
            let selection = bounds("blue-range");
            assert_eq!(playhead.right() + px(12.), selection.left());
            assert!((playhead.left() + selection.right() - px(width)).abs() <= px(1.));
            assert_eq!(playhead.top(), selection.top());
            assert_eq!(playhead.size.height, selection.size.height);
            if width >= 420. {
                assert_eq!(
                    playhead.size.width,
                    px(if width >= 1360. { 236. } else { 192. })
                );
                assert_eq!(
                    selection.size.width,
                    px(if width >= 1360. { 256. } else { 192. })
                );
                let live = bounds("blue-notes-off");
                assert_eq!(live.right(), px(width - 12.));
                assert!(live.bottom() <= bar.bottom());
                assert_eq!(live.top() >= play.bottom(), width < 700.);
            }
        }
        if width >= 1190. {
            assert_eq!(playhead.top(), bar.top() + px(10.));
            assert_eq!(play.top(), bar.top() + px(15.));
            assert_eq!(bar.size.height, px(67.));
            assert!(bounds("blue-audio").right() < playhead.left());
            assert!(bounds("blue-range").right() < bounds("blue-notes-off").left());
        } else {
            assert!(playhead.bottom() < play.top());
        }
        for id in ["blue-more", "blue-reset-layout"] {
            assert!(view.debug_bounds(id).is_none());
        }
        for id in ["blue-file", "blue-view"] {
            if let Some(menu) = view.debug_bounds(id) {
                assert!(!cfg!(target_os = "macos") && menu.bottom() <= bar.top());
            }
        }
    }
}

#[test]
fn clock_carries_milliseconds_across_minutes() {
    assert_eq!(clock(59.9997), "1:00.000");
    assert_eq!(clock(3600.012), "1:00:00.012");
    assert_eq!(clock(f64::INFINITY), "—");
}

#[test]
fn details_preserve_large_coordinates_and_display_the_effective_clock() {
    let mut t = ProjectEditor::untitled().transport().unwrap().clone();
    t.patch.range.start = 100_000.;
    t.patch.range.end = 100_001.;
    let lines = super::transport::details(&t, t.patch.range, PlayheadClock::Elapsed(0.25));
    assert_eq!(
        lines,
        [
            "Beat 100000.25",
            "27:46:40.250",
            "START  100000",
            "END  100001",
            "LENGTH  1"
        ]
    );
    t.patch.range.end = t.patch.range.start;
    assert_eq!(
        &super::transport::details(&t, t.patch.range, PlayheadClock::Idle)[3..],
        ["END  —", "LENGTH  —"]
    );
}

#[test]
fn shared_playhead_and_details_follow_join_and_rewind_before_render_start() {
    let mut t = ProjectEditor::untitled().transport().unwrap().clone();
    t.patch.range.start = 4.;
    t.patch.range.end = 6.;
    for (beat, beat_label, time_label) in [(1., "1.00", "0:01.000"), (0., "0.00", "0:00.000")] {
        let clock = PlayheadClock::SharedBeat(beat);
        assert_eq!(
            playhead(&t, t.patch.range.start, clock),
            [beat_label, time_label]
        );
        let details = super::transport::details(&t, t.patch.range, clock);
        assert_eq!(details[0], format!("Beat {beat}"));
        assert_eq!(details[1], time_label);
        assert_eq!(&details[2..], ["START  4", "END  6", "LENGTH  2"]);
    }
}

fn menu(view: &mut VisualTestContext, group: &str, label: &str) {
    view.update(|window, cx| {
        let (group, submenu) = group
            .split_once('/')
            .map_or((group, None), |(g, s)| (g, Some(s)));
        let action = cx
            .get_menus()
            .unwrap()
            .iter()
            .find(|menu| menu.name.as_ref() == group)
            .and_then(|menu| match submenu {
                Some(sub) => menu.items.iter().find_map(|item| match item {
                    gpui::OwnedMenuItem::Submenu(group) if group.name.as_ref() == sub => {
                        Some(group)
                    }
                    _ => None,
                }),
                None => Some(menu),
            })
            .and_then(|menu| {
                menu.items.iter().find_map(|item| match item {
                    gpui::OwnedMenuItem::Action { name, action, .. } if name == label => {
                        Some(action.boxed_clone())
                    }
                    _ => None,
                })
            })
            .unwrap_or_else(|| panic!("missing {group} > {label}"));
        window.dispatch_action(action, cx);
    });
    view.run_until_parked();
}

#[gpui::test]
fn compact_playback_menu_respects_no_ops_and_drafts(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    view.simulate_resize(size(px(160.), px(780.)));
    view.run_until_parked();
    for id in ["blue-previous", "blue-next", "blue-rewind"] {
        assert!(view.debug_bounds(id).is_none());
    }
    let patch = |cx: &App| project.read(cx).transport().unwrap().patch.clone();
    let initial = cx.read(patch);
    let token = view.update(|_, cx| {
        shell.read(cx).player.clone().update(cx, |p, cx| {
            cx.notify();
            p.prepare()
        })
    });
    for label in ["Navigate to Previous Marker", "Rewind to Start"] {
        menu(&mut view, "Project", label);
        assert_eq!(cx.read(patch), initial);
        assert!(!token.load(Ordering::Acquire));
    }
    view.update(|window, cx| {
        let editor = project.read(cx).draft.as_ref().unwrap().score.clone();
        editor.update(cx, |e, cx| e.set_value("i1 0 1 222", window, cx));
    });
    view.run_until_parked();
    for label in ["Navigate to Next Marker", "Toggle Loop Rendering"] {
        menu(&mut view, "Project", label);
        assert_eq!(cx.read(patch), initial);
        assert!(cx.read(|cx| project.read(cx).pending(cx)));
        assert!(!token.load(Ordering::Acquire));
    }
    menu(&mut view, "Edit", "Discard Draft");
    assert!(!cx.read(|cx| project.read(cx).pending(cx)));
    assert!(!token.load(Ordering::Acquire));
    menu(&mut view, "Project", "Navigate to Next Marker");
    assert_eq!(cx.read(patch).range.start, 1.);
    assert!(token.load(Ordering::Acquire));
    menu(&mut view, "Project", "Rewind to Start");
    assert_eq!(cx.read(patch).range, initial.range);
}

#[gpui::test]
fn add_marker_uses_the_render_start_or_displayed_clock(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    menu(&mut view, "Project", "Navigate to Next Marker");
    menu(&mut view, "Project", "Add Marker");
    let last = || {
        cx.read(|cx| {
            project
                .read(cx)
                .marker_state()
                .unwrap()
                .markers
                .last()
                .unwrap()
                .beat
        })
    };
    assert_eq!(last(), Some(1.));
    view.update(|_, cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |p, _| p.set_test_elapsed(Some(0.5)))
    });
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-m"
    } else {
        "ctrl-m"
    });
    view.run_until_parked();
    assert_eq!(last(), Some(2.));
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(last(), Some(1.));
}

#[gpui::test]
fn view_menu_restores_docks_and_failure_reveals_output_once(cx: &mut TestAppContext) {
    use gpui::component::dock::DockPlacement::{Bottom, Right};
    let (_dir, shell, project, mut view) = setup(cx);
    let open = |place| cx.read(|cx| shell.read(cx).area.read(cx).is_dock_open(place));
    assert!(!open(Right));
    view.dispatch_action(crate::ShowProperties);
    view.run_until_parked();
    assert!(open(Right));
    menu(&mut view, "View", "Toggle Right Dock");
    menu(&mut view, "View", "Toggle Bottom Dock");
    assert!(!open(Right) && !open(Bottom));
    menu(&mut view, "Window/Output", "Output");
    assert!(open(Bottom) && !open(Right));
    assert!(view.debug_bounds("output-status").is_some());
    menu(&mut view, "View", "Toggle Bottom Dock");
    menu(&mut view, "Window", "Reset Windows");
    assert!(!open(Right) && open(Bottom));
    menu(&mut view, "View", "Toggle Bottom Dock");
    assert!(!open(Bottom));
    view.update(|_, cx| {
        shell.read(cx).player.clone().update(cx, |p, cx| {
            let token = p.prepare();
            assert!(p.finish_preparation(&token, &Err::<(), _>("Preparation failed".into())));
            cx.notify();
        });
    });
    view.run_until_parked();
    assert!(open(Bottom));
    assert!(view.debug_bounds("output-status").is_some());
    menu(&mut view, "View", "Toggle Bottom Dock");
    assert!(!open(Bottom));
    menu(&mut view, "Project", "Navigate to Next Marker");
    assert_eq!(
        cx.read(|cx| project.read(cx).transport().unwrap().patch.range.start),
        1.
    );
    assert!(!open(Bottom));
}
