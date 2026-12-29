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
                p.watch_edits()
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
            p.watch_edits()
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
fn stale_range_is_ignored_and_fresh_cues_apply_text_before_preparation(cx: &mut TestAppContext) {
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
    assert_eq!(cx.read(patch), current);
    assert!(!token.load(Ordering::Acquire));
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
    click(&mut view, "blue-loop");
    // Editing does not stop the active pass.
    assert!(!token.load(Ordering::Acquire));
    assert!(!cx.read(|cx| project.read(cx).pending(cx)));
    click(&mut view, "blue-stop");
    assert!(token.load(Ordering::Acquire));
    assert!(cx.read(patch).range.looping);
    assert_eq!(cx.read(patch).revision, current.revision + 2);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(cx.read(patch).range, current.range);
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
            if width >= 484. {
                assert_eq!(
                    playhead.size.width,
                    px(if width >= 1360. { 236. } else { 192. })
                );
                assert_eq!(
                    selection.size.width,
                    px(if width >= 1360. { 268. } else { 256. })
                );
            } else if width >= 420. {
                assert!(playhead.right() < selection.left());
                assert!(selection.right() <= px(width));
            }
            if width >= 420. {
                let live = bounds("blue-notes-off");
                let midi = bounds("blue-midi");
                assert_eq!(midi.size, size(px(58.), px(36.)));
                assert_eq!(midi.top(), play.top());
                assert!(midi.right() <= px(width - 12.));
                if (1190. ..1360.).contains(&width) {
                    assert!(selection.right() < midi.left() && midi.right() < live.left());
                } else {
                    assert_eq!(midi.left(), bounds("blue-audio").right() + px(6.));
                    if width >= 1360. {
                        assert!(midi.right() < playhead.left());
                    }
                }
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
        if width < 420. {
            assert!(view.debug_bounds("blue-midi").is_none());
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

    // At 300% a 1800 × 1350 desktop with an in-window menu leaves
    // 600 × 418 design points. Exercise the tight third row on every host.
    let menu_height = crate::menus::ROW_REM * crate::style::BASE_REM;
    view.simulate_resize(size(px(600.), px(418. + menu_height)));
    view.run_until_parked();
    let bar = view.debug_bounds("blue-toolbar").unwrap();
    let play = view.debug_bounds("blue-play").unwrap();
    let off = view.debug_bounds("blue-notes-off").unwrap();
    assert!(bar.size.height * 3. <= px(418.));
    assert!(play.bottom() < off.top() && off.bottom() <= bar.bottom());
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

#[gpui::test]
fn selection_display_never_truncates_time_or_smpte_values(cx: &mut TestAppContext) {
    for (label, time_state, start, end, width, expect_wider_than_256) in [
        (
            "TIME 1200",
            "<timeState><timeDisplay>TIME</timeDisplay></timeState>",
            2.,
            8.,
            1200.,
            false,
        ),
        (
            "TIME hours 1200",
            "<timeState><timeDisplay>TIME</timeDisplay></timeState>",
            360000.,
            360012.,
            1200.,
            true,
        ),
        (
            "SMPTE 1200",
            "<timeState><timeDisplay>SMPTE</timeDisplay><smpteFrameRate>29.97</smpteFrameRate><smpteDropFrame>true</smpteDropFrame></timeState>",
            60.06,
            600.,
            1200.,
            true,
        ),
        (
            "SMPTE 1360",
            "<timeState><timeDisplay>SMPTE</timeDisplay><smpteFrameRate>29.97</smpteFrameRate><smpteDropFrame>true</smpteDropFrame></timeState>",
            60.06,
            600.,
            1360.,
            true,
        ),
    ] {
        let xml = XML.replacen("<score>", &format!("<score>{time_state}"), 1);
        let (_dir, shell, project, mut view) = setup_fixture(cx, &xml);
        view.update(|window, cx| {
            let mut patch = project.read(cx).transport().unwrap().patch.clone();
            patch.range.start = start;
            patch.range.end = end;
            shell.update(cx, |s, cx| {
                s.project_command(
                    Command::Operation(
                        Box::new(blue_data::project::ProjectOperation::Transport(patch)),
                        "Set selection range",
                    ),
                    window,
                    cx,
                )
            });
        });
        view.simulate_resize(size(px(width), px(780.)));
        view.run_until_parked();

        let expected = view.read(|cx| {
            let t = project.read(cx).transport().unwrap();
            super::transport::format::selection(t, t.patch.range)
        });
        let card = view.debug_bounds("blue-range").unwrap();
        let playhead = view.debug_bounds("blue-time").unwrap();
        let audio = view.debug_bounds("blue-audio").unwrap();
        let notes_off = view.debug_bounds("blue-notes-off").unwrap();
        let cells = [
            view.debug_bounds("blue-range-start").unwrap(),
            view.debug_bounds("blue-range-end").unwrap(),
            view.debug_bounds("blue-range-length").unwrap(),
        ];

        for (i, cell) in cells.iter().enumerate() {
            let min_text_width = px(expected[i].len() as f32 * 7.2);
            assert!(
                cell.size.width >= min_text_width,
                "{label}: cell {i} ({}) width {:?} < min {:?}",
                expected[i],
                cell.size.width,
                min_text_width
            );
            assert!(
                cell.left() >= card.left() && cell.right() <= card.right(),
                "{label}: cell {i} ({cell:?}) escapes card ({card:?})"
            );
        }
        assert!(
            cells[0].right() <= cells[1].left() && cells[1].right() <= cells[2].left(),
            "{label}: selection cells overlap ({cells:?})"
        );
        if expect_wider_than_256 {
            assert!(
                card.size.width > px(256.),
                "{label}: expected card to expand > 256px, got {:?}",
                card.size.width
            );
        }
        assert!(
            audio.right() < playhead.left() && card.right() < notes_off.left(),
            "{label}: toolbar controls overlap (audio={audio:?}, playhead={playhead:?}, selection={card:?}, notes_off={notes_off:?})"
        );
    }
}

#[gpui::test]
fn constrained_smpte_cards_and_values_stay_in_bounds_at_zoom(cx: &mut TestAppContext) {
    let xml = XML.replacen(
        "<score>",
        "<renderStartTime>60.06</renderStartTime><renderEndTime>600</renderEndTime>
         <score><timeState><timeDisplay>SMPTE</timeDisplay>
         <smpteFrameRate>29.97</smpteFrameRate><smpteDropFrame>true</smpteDropFrame></timeState>",
        1,
    );
    let (_dir, _shell, project, mut view) = setup_fixture(cx, &xml);
    view.read(|cx| {
        let t = project.read(cx).transport().unwrap();
        assert!(
            super::transport::format::selection(t, t.patch.range)
                .iter()
                .all(|value| value.contains(';'))
        );
    });
    for (width, zoom) in [
        (354., 100),
        (484., 100),
        (708., 200),
        (320., 200),
        (480., 300),
    ] {
        set_app_zoom(&mut view, zoom);
        view.simulate_resize(size(px(width), px(if zoom == 300 { 510. } else { 780. })));
        view.run_until_parked();
        let mut bounds = |id| view.debug_bounds(id).unwrap();
        let playhead = bounds("blue-time");
        let mut cards = vec![(
            playhead,
            vec![bounds("blue-time-primary"), bounds("blue-time-secondary")],
        )];
        if width / (f32::from(zoom) / 100.) < 354. {
            assert!(view.debug_bounds("blue-range").is_none());
        } else {
            let selection = bounds("blue-range");
            assert!(playhead.right() < selection.left());
            cards.push((
                selection,
                vec![
                    bounds("blue-range-start"),
                    bounds("blue-range-end"),
                    bounds("blue-range-length"),
                ],
            ));
        }
        for (card, cells) in cards {
            assert!(
                card.left() >= px(0.) && card.right() <= px(width),
                "{width}@{zoom}%: {card:?}"
            );
            let mut left = card.left();
            for cell in cells {
                assert!(
                    cell.left() >= left
                        && cell.right() <= card.right()
                        && cell.size.width >= px(16. * f32::from(zoom) / 100.),
                    "{width}@{zoom}%: {cell:?} after {left:?} in {card:?}"
                );
                left = cell.right();
            }
        }
    }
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
            p.watch_edits()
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
    menu(&mut view, "Project", "Navigate to Next Marker");
    assert!(!cx.read(|cx| project.read(cx).pending(cx)));
    // The marker starts after the note, so inspect the authored text.
    assert!(cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .score_targets()[0]
            .text
            .contains("222")
    }));
    assert_eq!(cx.read(patch).revision, initial.revision + 2);
    assert_eq!(cx.read(patch).range.start, 1.);
    assert!(token.load(Ordering::Acquire));
    menu(&mut view, "Project", "Rewind to Start");
    assert_eq!(cx.read(patch).range, initial.range);
}

#[gpui::test]
fn add_marker_uses_the_render_start_or_displayed_clock(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    menu(&mut view, "Project", "Navigate to Next Marker");
    view.update(|window, cx| {
        let editor = project.read(cx).draft.as_ref().unwrap().score.clone();
        editor.update(cx, |editor, cx| editor.set_value("i1 0 2 222", window, cx));
    });
    view.run_until_parked();
    menu(&mut view, "Project", "Add Marker");
    assert!(!cx.read(|cx| project.read(cx).pending(cx)));
    // A render starting at marker A can trim the first note from the CSD.
    assert_eq!(
        cx.read(|cx| project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .score_targets()[0]
            .text
            .clone()),
        "i1 0 2 222"
    );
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
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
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
    assert!(!open(Right) && !open(Bottom));
    assert!(view.debug_bounds("blue-rail-Output").is_some());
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

const SCHEDULED_PIANO_ROLL: &str =
    include_str!("../../../../rust/fixtures/scheduled-piano-roll.blue");

fn setup_fixture(
    cx: &mut TestAppContext,
    xml: &str,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| crate::settings::install_at(dir.path().join("settings.json"), cx));
    let path = dir.path().join("scheduled.blue");
    std::fs::write(&path, xml).unwrap();
    let (shell, view) = open(cx, Input::from(ProjectEditor::open(path, true)));
    view.run_until_parked();
    let project = cx.read(|cx| {
        let Playback::Project(p) = &shell.read(cx).playback else {
            panic!("expected project playback")
        };
        assert!(p.read(cx).csd().is_some(), "{:?}", p.read(cx).diagnostics());
        p.clone()
    });
    (dir, shell, project, view)
}

fn set_app_zoom(view: &mut VisualTestContext, percent: u16) {
    view.dispatch_action(crate::zoom::ActualSize);
    view.run_until_parked();
    assert_eq!(view.read(crate::zoom::percent), 100);
    for _ in 0..(percent - 100) / 10 {
        view.dispatch_action(crate::zoom::ZoomIn);
    }
    view.run_until_parked();
    assert_eq!(view.read(crate::zoom::percent), percent);
}

#[gpui::test]
fn score_layout_and_transport_reflow_at_matched_viewports(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_fixture(cx, SCHEDULED_PIANO_ROLL);
    let group_id = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()[0]
            .key
            .to_opaque_id()
    });
    let group_processor_id: &'static str =
        Box::leak(format!("group-note-processors-{group_id}").into_boxed_str());
    view.simulate_scale_factor_change(2.);

    for (width, height, zoom_percent) in [(1200., 768., 100), (900., 650., 120), (1200., 768., 150)]
    {
        set_app_zoom(&mut view, zoom_percent);
        view.simulate_resize(size(px(width), px(height)));
        view.run_until_parked();
        let scale = f32::from(zoom_percent) / 100.;
        let ctx = format!("{width}x{height}@{zoom_percent}%");

        assert!(
            view.debug_bounds("timeline-group-banner-0").is_none(),
            "{ctx}: default root Score banner should be suppressed without note processors"
        );
        assert!(view.debug_bounds(group_processor_id).is_some());
        let primary = view
            .debug_bounds("timeline-ruler")
            .unwrap_or_else(|| panic!("{ctx}: missing timeline-ruler"));
        let layer = view
            .debug_bounds("timeline-layer-0-0")
            .unwrap_or_else(|| panic!("{ctx}: missing timeline-layer-0-0"));
        let tick0 = view
            .debug_bounds("timeline-tick-0")
            .unwrap_or_else(|| panic!("{ctx}: missing timeline-tick-0"));
        let tick1 = view
            .debug_bounds("timeline-tick-1")
            .unwrap_or_else(|| panic!("{ctx}: missing timeline-tick-1"));

        let toolbar = view.debug_bounds("score-toolbar").unwrap();
        let tempo = view.debug_bounds("timeline-tempo-row").unwrap();
        assert!((toolbar.size.height - px(28. * scale)).abs() <= px(1.));
        assert!((tempo.top() - toolbar.bottom()).abs() <= px(1.));
        assert!((tempo.left() - primary.left()).abs() <= px(1.));
        let mut edge = toolbar.left();
        for id in [
            "score-mode-score",
            "score-mode-single-line",
            "score-mode-multi-line",
            "score-root-processors",
            "timeline-snap-toggle",
            "timeline-snap-menu",
            "timeline-ruler-menu",
        ] {
            let control = view
                .debug_bounds(id)
                .unwrap_or_else(|| panic!("{ctx}: missing {id}"));
            assert!(
                control.left() >= edge
                    && control.right() <= toolbar.right()
                    && control.top() >= toolbar.top()
                    && control.bottom() <= toolbar.bottom(),
                "{ctx}: {id} {control:?} outside toolbar {toolbar:?} or overlapping previous action"
            );
            edge = control.right();
        }

        let gap = layer.top() - primary.bottom();
        assert!(
            gap >= px(-1.) && gap <= px(2.),
            "{ctx}: expected layer directly below primary row, got gap={gap:?} (primary={primary:?}, layer={layer:?})"
        );
        assert!(
            (layer.size.height - px(22. * scale)).abs() <= px(1.),
            "{ctx}: expected row height ~{}, got {:?}",
            22. * scale,
            layer.size.height
        );
        let header_width = primary.left() - layer.left();
        assert!(
            (header_width - px(212. * scale)).abs() <= px(1.),
            "{ctx}: expected header width ~{}, got {header_width:?}",
            212. * scale
        );
        let beat_spacing = tick1.left() - tick0.left();
        assert!(
            (beat_spacing - px(100. * scale)).abs() <= px(1.5),
            "{ctx}: expected beat spacing ~{}, got {beat_spacing:?}",
            100. * scale
        );

        let bar = view.debug_bounds("blue-toolbar").unwrap();
        let playhead = view.debug_bounds("blue-time").unwrap();
        let selection = view.debug_bounds("blue-range").unwrap();
        let play = view.debug_bounds("blue-play").unwrap();
        let audio = view.debug_bounds("blue-audio").unwrap();
        let notes_off = view.debug_bounds("blue-notes-off").unwrap();

        assert!(
            ((playhead.left() + selection.right()) - px(width)).abs() <= px(2.),
            "{ctx}: expected centered PLAYHEAD/SELECTION cards (playhead={playhead:?}, selection={selection:?})"
        );
        assert!(
            notes_off.left() >= px(0.)
                && notes_off.right() <= px(width)
                && notes_off.bottom() <= bar.bottom(),
            "{ctx}: expected All Notes Off visible in viewport (notes_off={notes_off:?}, bar={bar:?})"
        );
        if zoom_percent == 100 {
            assert!(
                audio.right() < playhead.left(),
                "{ctx}: expected single-row transport (audio={audio:?}, playhead={playhead:?})"
            );
            assert!(
                selection.right() < notes_off.left(),
                "{ctx}: expected single-row transport (selection={selection:?}, notes_off={notes_off:?})"
            );
            assert!(
                (playhead.top() - bar.top() - px(10. * scale)).abs() <= px(1.5),
                "{ctx}: expected single-row vertical alignment (playhead={playhead:?}, bar={bar:?})"
            );
        } else {
            assert!(
                playhead.bottom() < play.top(),
                "{ctx}: expected wrapped two-row transport (playhead={playhead:?}, play={play:?})"
            );
            assert!(
                play.left() < px(width / 2.) && play.bottom() <= bar.bottom(),
                "{ctx}: expected transport buttons on left inside bar (play={play:?}, bar={bar:?})"
            );
            assert!(
                (play.center().y - notes_off.center().y).abs() <= px(4.),
                "{ctx}: expected All Notes Off aligned with wrapped buttons (play={play:?}, notes_off={notes_off:?})"
            );
        }

        // The ruler adds subdivision ticks as we zoom. Measure the same
        // authored PianoRoll instead of assuming a fixed beat per tick.
        let roll_width = |view: &mut VisualTestContext| {
            view.debug_bounds("timeline-block-0-0-0")
                .unwrap()
                .size
                .width
        };
        let before = roll_width(&mut view);
        super::timeline::zoom_score(&mut view, true);
        assert!(
            (roll_width(&mut view) - before * 2.).abs() <= px(2.),
            "{ctx}"
        );
        super::timeline::zoom_score(&mut view, false);
        assert_eq!(roll_width(&mut view), before, "{ctx}");
    }
}

#[gpui::test]
fn score_group_banner_stays_visible_with_note_processors(cx: &mut TestAppContext) {
    let xml = SCHEDULED_PIANO_ROLL.replacen(
        "<name>Score</name><timeBehavior>2</timeBehavior>",
        concat!(
            "<name>Score</name><timeBehavior>2</timeBehavior>",
            "<noteProcessorChain>",
            "<noteProcessor type=\"blue.noteProcessor.RetrogradeProcessor\"/>",
            "</noteProcessorChain>",
        ),
        1,
    );
    let (_dir, _shell, project, mut view) = setup_fixture(cx, &xml);
    view.simulate_scale_factor_change(2.);
    view.simulate_resize(size(px(1200.), px(768.)));
    view.run_until_parked();

    let group_id = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()[0]
            .key
            .to_opaque_id()
    });
    let selector: &'static str =
        Box::leak(format!("group-note-processors-{group_id}").into_boxed_str());
    let btn = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("expected {selector} when group has note processors"));
    assert!(btn.size.width > px(0.) && btn.size.height > px(0.));

    let primary = view.debug_bounds("timeline-ruler").unwrap();
    let layer = view.debug_bounds("timeline-layer-0-0").unwrap();
    assert!(
        layer.top() - primary.bottom() >= px(18.),
        "expected group banner row between ruler and first layer (primary={primary:?}, layer={layer:?})"
    );

    view.simulate_click(btn.center(), Modifiers::default());
    view.run_until_parked();
    assert!(
        view.debug_bounds("score-note-processor-dialog").is_some(),
        "expected group note processor dialog to open"
    );
}

#[gpui::test]
fn score_group_banner_tracks_processor_edits_and_history(cx: &mut TestAppContext) {
    use blue_data::project::{
        NoteProcessor, NoteProcessorEdit, NoteProcessorTarget, ProjectOperation,
    };

    let (_dir, shell, project, mut view) = setup_fixture(cx, SCHEDULED_PIANO_ROLL);
    let target = cx.read(|cx| {
        let project = project.read(cx);
        NoteProcessorTarget::Group {
            target: project.history().unwrap().document().keyed_score_timeline()[0]
                .key
                .to_opaque_id(),
        }
    });
    let NoteProcessorTarget::Group { target: id } = &target else {
        unreachable!()
    };
    let selector: &'static str = Box::leak(format!("group-note-processors-{id}").into_boxed_str());
    assert!(view.debug_bounds(selector).is_some());
    assert!(view.debug_bounds("timeline-group-banner-0").is_none());
    view.update(|window, cx| {
        project.update(cx, |project, cx| {
            let patch = project.history().unwrap().document().note_processor_patch(
                target,
                NoteProcessorEdit::Replace {
                    processors: vec![NoteProcessor::Retrograde],
                    save_preset: None,
                },
            );
            project.command(
                ProjectOperation::NoteProcessors(patch).into(),
                |_| {},
                window,
                cx,
            );
        });
    });
    view.run_until_parked();
    assert!(view.debug_bounds(selector).is_some());
    for (command, visible) in [
        (crate::project::Command::Undo, false),
        (crate::project::Command::Redo, true),
    ] {
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                shell.apply_project_command(command, window, cx)
            });
        });
        view.run_until_parked();
        assert!(view.debug_bounds(selector).is_some());
        assert_eq!(
            view.debug_bounds("timeline-group-banner-0").is_some(),
            visible
        );
    }
}

fn assert_fresh_score_defaults(
    shell: &Entity<Workbench>,
    view: &mut VisualTestContext,
    cx: &mut TestAppContext,
) {
    use gpui::component::dock::DockPlacement::{Bottom, Center, Right};
    cx.read(|cx| {
        let s = shell.read(cx);
        let area = s.area.read(cx);
        assert!(
            !area.has_dock(Bottom),
            "only the Mixer and Output rail should occupy the bottom edge"
        );
        assert!(
            !area.is_dock_open(Right),
            "expected right dock closed by default"
        );
        let center = area.layout(Center).expect("expected center layout");
        let panel_id = |title| {
            s.groups
                .iter()
                .flat_map(|(_, panels)| panels)
                .find(|p| p.read(cx).title == title)
                .unwrap_or_else(|| panic!("missing panel {title}"))
                .entity_id()
                .into()
        };
        let score_id = panel_id("Score");
        let props_id = panel_id("Project Properties");
        assert!(center.contains_panel(score_id), "expected Score in center");
        assert!(
            center.contains_panel(props_id),
            "expected Project Properties in center"
        );
    });
    assert!(
        view.debug_bounds("timeline-ruler").is_some(),
        "expected Score timeline active on open"
    );
    assert!(
        view.debug_bounds("blue-rail-right").is_none(),
        "expected no right rail by default"
    );
    let mixer = view
        .debug_bounds("blue-rail-Mixer")
        .expect("expected Mixer on bottom rail");
    let output = view
        .debug_bounds("blue-rail-Output")
        .expect("expected Output on bottom rail");
    assert!(
        mixer.left() < output.left(),
        "expected bottom rail order [Mixer, Output] (mixer={mixer:?}, output={output:?})"
    );
}

#[gpui::test]
fn score_defaults_docks_menu_and_shortcuts_phase_162(cx: &mut TestAppContext) {
    let xml = SCHEDULED_PIANO_ROLL.replacen(
        "<score>",
        r#"<markersList><marker name="A" time="1"/><marker name="B" time="3"/></markersList>
  <score>"#,
        1,
    );
    let (_dir, shell, project, mut view) = setup_fixture(cx, &xml);
    view.simulate_scale_factor_change(2.);
    view.simulate_resize(size(px(1200.), px(768.)));
    view.run_until_parked();

    assert_fresh_score_defaults(&shell, &mut view, cx);

    let cmd = |k| {
        if cfg!(target_os = "macos") {
            format!("cmd-{k}")
        } else {
            format!("ctrl-{k}")
        }
    };
    let range = |cx: &App| project.read(cx).transport().unwrap().patch.range;

    // Exercise navigation and panel shortcuts.
    view.dispatch_action(crate::ShowOrchestra);
    view.run_until_parked();
    assert!(view.debug_bounds("timeline-ruler").is_none());

    view.simulate_keystrokes("shift-f5");
    view.run_until_parked();
    cx.read(|cx| {
        let s = shell.read(cx);
        let area = s.area.read(cx);
        let mixer_id = s
            .pane_for(crate::workbench::registry::PanelKey::Mixer, cx)
            .unwrap()
            .entity_id()
            .into();
        assert!(area.is_dock_open(gpui::component::dock::DockPlacement::Bottom));
        assert!(
            crate::workbench::locations::selected(area, mixer_id),
            "expected Mixer selected after shift-f5"
        );
    });

    view.simulate_keystrokes(&cmd("shift-o"));
    view.run_until_parked();
    assert!(view.debug_bounds("output-status").is_some());

    view.simulate_keystrokes(&cmd("shift-e"));
    view.run_until_parked();
    cx.read(|cx| {
        let s = shell.read(cx);
        let area = s.area.read(cx);
        let editor_id = s
            .pane_for(crate::workbench::registry::PanelKey::ScoreEditor, cx)
            .unwrap()
            .entity_id()
            .into();
        assert!(area.is_dock_open(gpui::component::dock::DockPlacement::Bottom));
        assert!(
            crate::workbench::locations::selected(area, editor_id),
            "expected Score Object Editor selected after cmd/ctrl-shift-e"
        );
    });

    view.simulate_keystrokes("f3");
    view.run_until_parked();
    assert!(cx.read(|cx| {
        shell
            .read(cx)
            .area
            .read(cx)
            .is_dock_open(gpui::component::dock::DockPlacement::Right)
    }));

    view.simulate_keystrokes(&cmd("1"));
    view.run_until_parked();
    assert!(view.debug_bounds("timeline-ruler").is_some());

    // Loop and marker shortcuts should work after activating Score by keyboard.
    view.simulate_keystrokes(&cmd("l"));
    view.run_until_parked();
    assert!(cx.read(range).looping);

    view.simulate_keystrokes("]");
    view.run_until_parked();
    assert_eq!(cx.read(range).start, 1.);
    view.simulate_keystrokes("]");
    view.run_until_parked();
    assert_eq!(cx.read(range).start, 3.);
    view.simulate_keystrokes("[");
    view.run_until_parked();
    assert_eq!(cx.read(range).start, 1.);

    // ResetLayout restores fresh defaults cleanly.
    view.dispatch_action(crate::ResetLayout);
    view.run_until_parked();
    assert_fresh_score_defaults(&shell, &mut view, cx);

    // Check the Root menu in the constrained, zoomed viewport as well.
    set_app_zoom(&mut view, 120);
    view.simulate_resize(size(px(900.), px(650.)));
    view.run_until_parked();
    let root_menu = view
        .debug_bounds("score-root-processors")
        .expect("expected score-root-processors menu trigger");
    view.simulate_click(root_menu.center(), Modifiers::default());
    view.run_until_parked();
    let group_item = view
        .debug_bounds("score-edit-group-processors")
        .expect("expected score-edit-group-processors in Root menu for default Score group");
    assert!(group_item.left() >= px(0.) && group_item.right() <= px(900.));
    assert!(group_item.top() >= px(0.) && group_item.bottom() <= px(650.));
    view.simulate_click(group_item.center(), Modifiers::default());
    view.run_until_parked();
    assert!(
        view.debug_bounds("score-note-processor-dialog").is_some(),
        "expected group note processor dialog from Root menu"
    );
}

#[gpui::test]
fn failed_background_playback_keeps_unapplied_score_text_visible(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    view.update(|window, cx| {
        let score = project.read(cx).draft.as_ref().unwrap().score.clone();
        score.update(cx, |state, cx| state.set_value("i1 0 2 660", window, cx));
    });
    view.run_until_parked();
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
    view.update(|_, cx| {
        shell.read(cx).player.clone().update(cx, |player, cx| {
            let token = player.prepare();
            assert!(player.finish_preparation(&token, &Err::<(), _>("Playback failure".into())));
            cx.notify();
        })
    });
    view.run_until_parked();
    assert!(view.debug_bounds("output-status").is_none());
    assert!(cx.read(|cx| project.read(cx).pending(cx)));
    assert!(cx.read(|cx| shell.read(cx).score_panel_visible(cx)));
}

#[gpui::test]
fn play_compiles_the_new_score_and_refuses_invalid_xml_without_losing_the_draft(
    cx: &mut TestAppContext,
) {
    let (_dir, shell, project, mut view) = setup(cx);
    for text in ["i1 0 \u{1}", "i1 0 invalid"] {
        view.update(|window, cx| {
            let score = project.read(cx).draft.as_ref().unwrap().score.clone();
            score.update(cx, |e, cx| e.set_value(text, window, cx));
        });
        view.run_until_parked();
        view.dispatch_action(crate::ToggleCsd);
        view.run_until_parked();
        assert!(!cx.read(|cx| shell.read(cx).player.read(cx).active()));
        if text.contains('\u{1}') {
            assert!(cx.read(|cx| project.read(cx).pending(cx)));
            assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
            assert!(cx.has_pending_prompt());
            cx.simulate_prompt_answer("OK");
            view.run_until_parked();
        } else {
            assert!(!cx.read(|cx| project.read(cx).pending(cx)));
            assert!(cx.read(|cx| project.read(cx).csd().is_none()));
            assert!(cx.read(|cx| shell.read(cx).player.read(cx).failed));
        }
    }
}

#[gpui::test]
fn phase_237_follow_keyboard_respects_repeat_focus_and_detached_dispatch(cx: &mut TestAppContext) {
    follow_keyboard(cx, false);
}

#[gpui::test]
fn phase_237_x11_repeated_down_requires_release_or_deactivation(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(super::frame_actions::SimulateX11));
    follow_keyboard(cx, true);
}

fn follow_keyboard(cx: &mut TestAppContext, x11: bool) {
    use super::registry::PanelKey;
    use gpui::{KeyDownEvent, KeyUpEvent, Keystroke};
    let (_dir, shell, project, mut view) = setup(cx);
    let shortcut = if cfg!(target_os = "macos") {
        "cmd-shift-f"
    } else {
        "ctrl-shift-f"
    };
    let initial = cx.read(|cx| shell.read(cx).playback_checks(cx));
    let check = |follow| {
        cx.read(|cx| {
            let owner = shell.read(cx);
            let checks = owner.playback_checks(cx);
            assert_eq!(checks.follow, follow);
            assert_eq!(checks.follow_on_start, initial.follow_on_start);
            assert_eq!(owner.follow(cx), follow);
            let history = project.read(cx).history().unwrap();
            assert!(!history.dirty());
            assert!(history.undo_label().is_none());
        });
    };
    let down = |view: &mut VisualTestContext, held| {
        view.simulate_event(KeyDownEvent {
            keystroke: Keystroke::parse(shortcut).unwrap(),
            prefer_character_input: false,
            is_held: held,
        });
        view.run_until_parked();
    };
    let release = |view: &mut VisualTestContext| {
        // Release modifiers before F.
        view.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("f").unwrap(),
        });
        view.run_until_parked();
    };
    let press = |view: &mut VisualTestContext| {
        down(view, false);
        down(view, !x11);
        release(view);
    };
    click(&mut view, "blue-follow");
    check(false);
    press(&mut view);
    check(true);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    down(&mut view, false);
    check(false);
    view.deactivate_window();
    view.run_until_parked();
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    press(&mut view);
    check(true);
    view.simulate_keystrokes("f");
    release(&mut view);
    check(true);
    view.dispatch_action(crate::ShowScoreEditor);
    view.run_until_parked();
    view.update(|window, cx| {
        let draft = project.read(cx).draft.as_ref().unwrap().score.clone();
        draft.update(cx, |input, cx| input.focus(window, cx));
    });
    view.run_until_parked();
    press(&mut view);
    check(true);
    let id = cx.read(|cx| {
        shell
            .read(cx)
            .pane_for(PanelKey::Score, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    view.update(|window, cx| shell.update(cx, |s, cx| s.float_panels(id, false, window, cx)));
    view.run_until_parked();
    let host = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut detached = VisualTestContext::from_window(host, cx);
    detached.update(|window, cx| {
        shell
            .read(cx)
            .timeline
            .as_ref()
            .unwrap()
            .read(cx)
            .surface_focus()
            .focus(window, cx);
    });
    detached.run_until_parked();
    press(&mut detached);
    check(false);
    view.dispatch_action(crate::ToggleFollow);
    view.run_until_parked();
    check(true);
}

fn audio_modes(view: &mut VisualTestContext) {
    let at = view.debug_bounds("blue-audio").unwrap().center();
    let mods = Modifiers::default();
    view.simulate_mouse_move(at, None, mods);
    view.simulate_mouse_down(at, gpui::MouseButton::Right, mods);
    view.simulate_mouse_up(at, gpui::MouseButton::Right, mods);
    view.run_until_parked();
    assert!(view.debug_bounds("audio-render-on-play").is_some());
    assert!(view.debug_bounds("audio-always-on").is_some());
}

#[gpui::test]
fn project_audio_mode_secondary_click_is_independent_of_power(cx: &mut TestAppContext) {
    use crate::settings::{self, AudioMode::*};
    let (dir, shell, project, mut view) = setup(cx);
    let player = cx.read(|cx| shell.read(cx).player.clone());
    assert_eq!(cx.read(settings::audio_mode), RenderOnPlay);
    audio_modes(&mut view);
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(!cx.read(|cx| player.read(cx).active()));
    // The preference neither opens an idle input backend nor blocks Play.
    audio_modes(&mut view);
    click(&mut view, "audio-always-on");
    assert_eq!(cx.read(settings::audio_mode), AlwaysOn);
    assert!(!cx.read(|cx| player.read(cx).active()));
    audio_modes(&mut view);
    click(&mut view, "audio-render-on-play");
    assert_eq!(cx.read(settings::audio_mode), RenderOnPlay);
    // Primary Power is disabled during ordinary preparation.
    let token = view.update(|_, cx| {
        player.update(cx, |player, cx| {
            cx.notify();
            player.prepare()
        })
    });
    view.run_until_parked();
    audio_modes(&mut view);
    click(&mut view, "audio-always-on");
    assert_eq!(cx.read(settings::audio_mode), AlwaysOn);
    assert!(!token.load(Ordering::Acquire));
    cx.update(|cx| settings::install_at(dir.path().join("settings.json"), cx));
    assert_eq!(cx.read(settings::audio_mode), AlwaysOn);
    audio_modes(&mut view);
    click(&mut view, "audio-render-on-play");
    assert_eq!(cx.read(settings::audio_mode), RenderOnPlay);
    assert!(!token.load(Ordering::Acquire));
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn project_audio_mode_failed_publish_never_starts_audio(cx: &mut TestAppContext) {
    use crate::settings::{self, AudioMode::*};
    let (dir, shell, _, mut view) = setup(cx);
    std::fs::write(dir.path().join("settings.json"), b"another writer").unwrap();
    audio_modes(&mut view);
    click(&mut view, "audio-always-on");
    assert_eq!(cx.read(settings::audio_mode), RenderOnPlay);
    assert!(!cx.read(|cx| shell.read(cx).player.read(cx).active()));
    assert_eq!(
        std::fs::read(dir.path().join("settings.json")).unwrap(),
        b"another writer"
    );
}

#[gpui::test]
fn midi_monitor_exposes_the_current_route_without_powering_audio(cx: &mut TestAppContext) {
    use crate::engine::input::routing::Mode;
    let (_dir, shell, project, mut view) = setup(cx);
    view.update(|window, _| window.activate_window());
    view.simulate_resize(size(px(1200.), px(768.)));
    view.run_until_parked();
    click(&mut view, "blue-midi");
    for selector in [
        "blue-midi-audio",
        "blue-midi-routing",
        "blue-midi-target",
        "blue-midi-empty",
        "blue-midi-settings",
        "blue-midi-mapping",
    ] {
        assert!(view.debug_bounds(selector).is_some(), "{selector}");
    }
    click(&mut view, "blue-midi-mapping");
    assert!(view.debug_bounds("midi-input-routing").is_some());
    click(&mut view, "midi-input-routing");
    click(&mut view, "midi-input-route-direct");
    assert_eq!(
        view.read(|cx| project.read(cx).midi_routing.mode()),
        Mode::Direct
    );
    view.simulate_resize(size(px(700.), px(680.)));
    view.run_until_parked();
    click(&mut view, "blue-midi");
    assert!(view.debug_bounds("blue-midi-routing").is_some());
    assert!(view.debug_bounds("blue-midi-target").is_none());
    view.simulate_keystrokes("escape");
    view.run_until_parked();
    assert!(view.debug_bounds("blue-midi-mapping").is_none());
    view.read(|cx| {
        assert!(!shell.read(cx).player.read(cx).active());
        assert!(!project.read(cx).history().unwrap().dirty());
    });
}
