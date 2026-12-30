use super::{ClipsCellContent, ClipsSlot, PanelKey};
use crate::{
    project::Command,
    test_support::{SINE, open_score},
    workbench::Playback,
};
use blue_data::project::{ClipSoundType, ClipsEdit, ClipsExpected, ProjectOperation};
use gpui_kit::{self as gpui, Modifiers, MouseButton, TestAppContext, VisualTestContext};

fn click(view: &mut VisualTestContext, id: &'static str) {
    let at = view
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .center();
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
}

fn assert_edit_form(view: &mut VisualTestContext, name: &str) {
    crate::style::probe::Probe::assert_named_dialog(view, name);
    let body = view.debug_bounds("clips-edit-dialog").unwrap();
    let frame = view.debug_bounds("dialog-0").unwrap();
    assert!((body.top() - frame.top() - gpui::px(44.)).abs() <= gpui::px(2.));
    assert!((body.left() - frame.left() - gpui::px(16.)).abs() <= gpui::px(2.));
}

fn right_click(view: &mut VisualTestContext, id: &'static str) {
    let at = view
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .center();
    view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn clips_grid_authors_stops_and_score_text_through_history(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    let project = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!()
            };
            let project = project.clone();
            shell.activate_panel(PanelKey::Clips, window, cx);
            project
        })
    });
    view.run_until_parked();
    let snapshot = |cx: &gpui::App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .clips_snapshot()
            .unwrap()
    };
    assert!(cx.read(snapshot).tracks.is_empty());
    view.simulate_accessibility_activation();
    for label in [
        "Create Scene",
        "Stop All Clips",
        "Score actions",
        "Launch Quantization",
        "Launch Mode",
    ] {
        assert_eq!(
            crate::style::probe::named_nodes(&mut view, gpui::Role::Button, label).len(),
            1,
            "{label}"
        );
    }
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    click(&mut view, "clips-add-track");
    click(&mut view, "clips-create-scene");
    click(&mut view, "clips-create-scene");
    let initial = cx.read(snapshot);
    assert_eq!(initial.tracks.len(), 1);
    assert_eq!(initial.scenes.len(), 2);

    assert_eq!(
        crate::style::probe::named_nodes(&mut view, gpui::Role::Button, "Set Stop marker").len(),
        2
    );
    click(&mut view, "clips-stop-0-0");
    assert_eq!(
        crate::style::probe::named_nodes(&mut view, gpui::Role::Button, "Clear Stop marker").len(),
        1
    );
    assert!(matches!(
        cx.read(snapshot).scenes[0].cells[0].content,
        ClipsCellContent::Stop
    ));
    click(&mut view, "clips-slot-0-0");
    assert!(matches!(
        cx.read(snapshot).scenes[0].cells[0].content,
        ClipsCellContent::Stop
    ));

    let at = view.debug_bounds("clips-slot-1-0").unwrap().center();
    view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    click(&mut view, "clips-menu-GenericScore");
    let populated = cx.read(snapshot);
    let ClipsCellContent::Clip { id, .. } = &populated.scenes[1].cells[0].content else {
        panic!()
    };
    let slot = ClipsSlot {
        scene_id: initial.scenes[1].id.clone(),
        group_id: initial.tracks[0].group_id.clone(),
        track_id: initial.tracks[0].track_id.clone(),
    };
    click(&mut view, "clips-slot-1-0");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_edit_form(&mut view, "Edit Clip Score");
    let original = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .clips_clip_text(&slot, id)
            .unwrap()
            .to_owned()
    });
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("i1 0 1 550 0.2\n; clip text");
    click(&mut view, "clips-edit-save");
    let command = |view: &mut VisualTestContext, value| {
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                assert!(shell.apply_project_command(value, window, cx))
            })
        });
        view.run_until_parked();
    };
    let read_text = |cx: &gpui::App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .clips_clip_text(&slot, id)
            .unwrap()
            .to_owned()
    };
    assert_eq!(cx.read(read_text), "i1 0 1 550 0.2\n; clip text");
    command(&mut view, Command::Undo);
    assert_eq!(cx.read(read_text), original);
    command(&mut view, Command::Redo);
    assert_eq!(cx.read(read_text), "i1 0 1 550 0.2\n; clip text");
    command(&mut view, Command::Save);
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
}

#[gpui::test]
fn clips_color_only_edit_preserves_legacy_whitespace_and_blocks_close_while_open(
    cx: &mut TestAppContext,
) {
    let xml = SINE.replace(
        "</blueData>",
        r##"<clips version="1"><scene id="historic" name="A&#9;B&#10;C" color="#404040"/></clips></blueData>"##,
    );
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    let project = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!()
            };
            let project = project.clone();
            shell.activate_panel(PanelKey::Clips, window, cx);
            project
        })
    });
    view.run_until_parked();
    click(&mut view, "clips-scene-body-0");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_edit_form(&mut view, "Edit Scene");
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(!shell.should_close(window, cx));
            assert!(!shell.settle_frame_change(window, cx));
        });
    });
    click(&mut view, "clips-edit-color");
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("#123456");
    click(&mut view, "clips-edit-save");
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        let clips = history.document().clips_snapshot().unwrap();
        assert_eq!(clips.scenes[0].name, "A\tB\nC");
        assert_eq!(clips.scenes[0].color, "#123456");
        assert!(!shell.read(cx).clips_modal.active());
    });
}

#[gpui::test]
fn clips_transfer_pastes_library_places_at_typed_beat_and_replays(cx: &mut TestAppContext) {
    use crate::workbench::library_transfer::{self, Transfer};
    use blue_host::libraries::LibraryType;

    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    let project = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!();
            };
            let project = project.clone();
            shell.activate_panel(PanelKey::Clips, window, cx);
            project
        })
    });
    view.run_until_parked();
    click(&mut view, "clips-add-track");
    click(&mut view, "clips-create-scene");
    let xml = SINE
        .split_once("<soundObject type=\"blue.soundObject.GenericScore\">")
        .unwrap()
        .1
        .split_once("</soundObject>")
        .unwrap()
        .0;
    view.update(|_, cx| {
        library_transfer::copy(
            Transfer::detached(
                LibraryType::SoundObject,
                "Library phrase".into(),
                format!("<soundObject type=\"blue.soundObject.GenericScore\">{xml}</soundObject>"),
            ),
            cx,
        );
    });
    let at = view.debug_bounds("clips-slot-0-0").unwrap().center();
    view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    click(&mut view, "clips-menu-Paste");
    let snapshot = |cx: &gpui::App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .clips_snapshot()
            .unwrap()
    };
    assert!(matches!(
        cx.read(snapshot).scenes[0].cells[0].content,
        ClipsCellContent::Clip { .. }
    ));
    // A clip has no destination dialogs. Scenes keep their placement.
    right_click(&mut view, "clips-slot-0-0");
    assert!(view.debug_bounds("clips-menu-Copy").is_some());
    for removed in [
        "clips-menu-Copy to…",
        "clips-menu-Move to…",
        "clips-menu-Place in Score…",
    ] {
        assert!(view.debug_bounds(removed).is_none(), "{removed}");
    }
    view.simulate_keystrokes("escape");
    click(&mut view, "clips-scene-actions-0");
    click(&mut view, "clips-menu-Place in Score…");
    crate::style::probe::Probe::assert_named_dialog(&mut view, "Place Scene in Score");
    let form = view.debug_bounds("clips-transfer-dialog").unwrap();
    let frame = view.debug_bounds("dialog-0").unwrap();
    assert!(form.top() > frame.top() + gpui::px(44.));
    assert!((form.left() - frame.left() - gpui::px(16.)).abs() <= gpui::px(2.));
    view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    view.simulate_input("2.25");
    view.run_until_parked();
    click(&mut view, "clips-placement-preview");
    let track_items = |cx: &gpui::App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline()
            .into_iter()
            .find(|g| g.kind == "tracks")
            .unwrap()
            .layers
            .remove(0)
            .objects
    };
    assert!(cx.read(track_items).is_empty());
    click(&mut view, "clips-transfer-apply");
    assert!(view.debug_bounds("clips-transfer-dialog").is_none());
    let added = cx.read(track_items);
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].start_beat, 2.25);
    assert!(cx.read(|cx| !project.read(cx).score_selection().is_empty()));
    for (command, count) in [(Command::Undo, 0), (Command::Redo, 1)] {
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                assert!(shell.apply_project_command(command, window, cx))
            });
        });
        view.run_until_parked();
        assert_eq!(cx.read(track_items).len(), count);
    }
    assert_eq!(cx.read(track_items)[0].key, added[0].key);
    assert_eq!(cx.read(snapshot).scenes[0].cells.len(), 1);

    click(&mut view, "clips-create-scene");
    click(&mut view, "clips-create-scene");
    let at = view.debug_bounds("clips-slot-0-0").unwrap().center();
    view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    click(&mut view, "clips-menu-Set Loop");
    let original = cx.read(snapshot);
    let ClipsCellContent::Clip {
        id: original_id, ..
    } = &original.scenes[0].cells[0].content
    else {
        panic!();
    };
    click(&mut view, "clips-slot-0-0");
    let platform_key = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    view.simulate_keystrokes(&format!("{platform_key}-x"));
    view.run_until_parked();
    assert!(cx.read(snapshot).scenes[0].cells.is_empty());
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(Command::Undo, window, cx))
        });
    });
    view.run_until_parked();
    assert!(
        matches!(&cx.read(snapshot).scenes[0].cells[0].content, ClipsCellContent::Clip { id, .. } if id == original_id)
    );
    for destination in ["clips-slot-1-0", "clips-slot-2-0"] {
        click(&mut view, destination);
        view.simulate_keystrokes(&format!("{platform_key}-v"));
        view.run_until_parked();
    }
    let pasted = cx.read(snapshot);
    let ids = pasted
        .scenes
        .iter()
        .map(|scene| {
            let ClipsCellContent::Clip { id, mode, .. } = &scene.cells[0].content else {
                panic!();
            };
            assert_eq!(*mode, blue_data::project::ClipMode::Loop);
            id
        })
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(ids.len(), 3);

    // Pasting or dragging onto a filled slot replaces it without a question,
    // and one undo brings the earlier clips back.
    let scenes = |view: &blue_data::project::ClipsSnapshot| format!("{:?}", view.scenes);
    for drag in [false, true] {
        if drag {
            let from = view.debug_bounds("clips-slot-0-0").unwrap().center();
            let to = view.debug_bounds("clips-slot-2-0").unwrap().center();
            view.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
            for at in [
                from + gpui_kit::point(gpui_kit::px(8.), gpui_kit::px(8.)),
                to,
                to,
            ] {
                view.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
            }
            view.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        } else {
            click(&mut view, "clips-slot-2-0");
            view.simulate_keystrokes(&format!("{platform_key}-v"));
        }
        view.run_until_parked();
        assert!(cx.pending_prompt().is_none());
        assert_ne!(scenes(&cx.read(snapshot)), scenes(&pasted), "{drag}");
        view.dispatch_action(crate::UndoProject);
        view.run_until_parked();
        assert_eq!(scenes(&cx.read(snapshot)), scenes(&pasted));
    }

    // A scene goes at once too, with the clips in it.
    click(&mut view, "clips-scene-actions-2");
    click(&mut view, "clips-menu-Delete scene");
    assert!(cx.pending_prompt().is_none());
    assert_eq!(cx.read(snapshot).scenes.len(), 2);
    view.dispatch_action(crate::UndoProject);
    view.run_until_parked();
    assert_eq!(scenes(&cx.read(snapshot)), scenes(&pasted));

    click(&mut view, "clips-slot-0-0");
    view.simulate_keystrokes("backspace");
    view.run_until_parked();
    assert!(cx.read(snapshot).scenes[0].cells.is_empty());
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::Score, window, cx)
        });
    });
    view.run_until_parked();
    right_click(&mut view, "timeline-block-1-0-0");
    assert!(view.debug_bounds("score-copy-to-clips").is_none());
    click(&mut view, "score-copy");
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::Clips, window, cx)
        });
    });
    view.run_until_parked();
    click(&mut view, "clips-slot-0-0");
    view.simulate_keystrokes(&format!("{platform_key}-v"));
    view.run_until_parked();
    let result = cx.read(snapshot);
    assert!(matches!(
        result.scenes[0].cells[0].content,
        ClipsCellContent::Clip { .. }
    ));
    assert_eq!(
        result.scenes[1..]
            .iter()
            .map(|scene| scene.cells.len())
            .sum::<usize>(),
        2
    );
    assert_eq!(cx.read(track_items)[0].key, added[0].key);
}

#[gpui::test]
fn clips_pastes_audio_copied_from_a_focused_root_score_track(cx: &mut TestAppContext) {
    let xml = crate::test_support::TRACK_MEDIA.replace(
        "</blueData>",
        r##"<clips version="1"><scene id="audio" name="Audio" color="#404040"/></clips></blueData>"##,
    );
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    let project = view.update(|_, cx| match &shell.read(cx).playback {
        Playback::Project(project) => project.clone(),
        _ => panic!(),
    });
    click(&mut view, "timeline-clip-0-0-0");
    let platform_key = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    view.simulate_keystrokes(&format!("{platform_key}-c"));
    view.run_until_parked();
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::Clips, window, cx)
        });
    });
    view.run_until_parked();
    click(&mut view, "clips-slot-0-0");
    view.simulate_keystrokes(&format!("{platform_key}-v"));
    view.run_until_parked();
    cx.read(|cx| {
        let document = project.read(cx).history().unwrap().document();
        let snapshot = document.clips_snapshot().unwrap();
        let [cell] = snapshot.scenes[0].cells.as_slice() else {
            panic!("expected one copied audio clip");
        };
        assert!(
            matches!(&cell.content, ClipsCellContent::Clip {name, object_type, ..}
            if name == "Source" && *object_type == "AudioClip")
        );
        assert_eq!(document.keyed_score_timeline()[0].layers[0].clips.len(), 1);
    });
}

#[gpui::test]
fn copying_a_track_instance_keeps_both_score_and_clips_paste(cx: &mut TestAppContext) {
    const PROJECT: &str = r#"<blueData>
        <soundObjectLibrary><soundObject type="GenericScore" objRefId="phrase">
            <name>Phrase</name><subjectiveDuration>2</subjectiveDuration><score>i1 0 2 440 .2</score>
        </soundObject></soundObjectLibrary>
        <score><trackLayerGroup name="Group" uniqueId="group"><tracks>
            <track name="Music" uniqueId="music"><soundObject type="blue.soundObject.Instance">
                <subjectiveDuration>2</subjectiveDuration><soundObjectReference soundObjectLibraryID="phrase"/>
            </soundObject></track>
        </tracks></trackLayerGroup></score>
    </blueData>"#;
    let (_dir, shell, mut view) = open_score(cx, PROJECT, true);
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        project.clone()
    });
    let at = view.debug_bounds("timeline-block-0-0-0").unwrap().center();
    view.simulate_mouse_move(at, None, Modifiers::default());
    view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    click(&mut view, "score-copy");
    cx.read(|cx| {
        let editor = project.read(cx);
        let document = &editor.transport().unwrap().patch.document;
        assert!(editor.has_score_clipboard());
        assert!(super::library_transfer::allows_score_clipboard(
            document, cx
        ));
        let clip = super::library_transfer::clip(cx).unwrap();
        assert_eq!(&clip.document, document);
        assert!(clip.xml.contains("soundObjectLibraryID=\"phrase\""));
    });
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::Clips, window, cx)
        })
    });
    view.run_until_parked();
    click(&mut view, "clips-create-scene");
    let slot = view.debug_bounds("clips-slot-0-0").unwrap().center();
    view.simulate_mouse_down(slot, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(slot, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    click(&mut view, "clips-menu-Paste");
    cx.read(|cx| {
        let snapshot = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .clips_snapshot()
            .unwrap();
        assert!(matches!(
            snapshot.scenes[0].cells[0].content,
            ClipsCellContent::Clip { .. }
        ));
    });
}

#[gpui::test]
fn check_playback_reports_selected_clip_and_launch_checks_without_playing(cx: &mut TestAppContext) {
    let xml = include_str!("../../../../../rust/fixtures/clip-source-piano-roll.blue");
    let (_dir, shell, mut view) = open_score(cx, xml, true);
    view.simulate_scale_factor_change(2.);
    for _ in 0..2 {
        view.dispatch_action(crate::zoom::ZoomIn);
    }
    view.run_until_parked();
    assert_eq!(cx.read(crate::zoom::percent), 120);
    // Match the 900 × 650 content viewport on hosts with an in-window menu.
    let menu_height = crate::menus::ROW_REM * crate::style::BASE_REM * 1.2;
    view.simulate_resize(gpui::size(gpui::px(900.), gpui::px(650. + menu_height)));
    view.run_until_parked();
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::Clips, window, cx)
        })
    });
    view.run_until_parked();
    let state = |cx: &gpui::App| {
        let shell = shell.read(cx);
        let Playback::Project(project) = &shell.playback else {
            panic!()
        };
        let history = project.read(cx).history().unwrap();
        let doc = history.document();
        // Both Music clips have the same display path.
        let snapshot = doc.clips_snapshot().unwrap();
        assert!(matches!(
            &snapshot.scenes[0].cells[0].content,
            ClipsCellContent::Clip { id, .. } if id == "one"
        ));
        let player = shell.player.read(cx);
        assert!(!player.active());
        assert!(!history.dirty());
        (
            doc.revision(),
            doc.project().unwrap().save_xml(),
            player.transport_epoch(),
        )
    };
    let before = cx.read(state);
    click(&mut view, "clips-slot-0-0");
    right_click(&mut view, "clips-slot-0-0");
    click(&mut view, "clips-menu-Check Playback");
    assert_eq!(cx.read(state), before);
    let controls = view.debug_bounds("clips-controls").unwrap();
    let first_row = view.debug_bounds("clips-create-scene").unwrap();
    let score = view.debug_bounds("clips-score-actions").unwrap();
    let grid = view.debug_bounds("clips-grid").unwrap();
    assert!(score.top() >= first_row.bottom(), "{first_row:?} {score:?}");
    assert!(
        score.bottom() <= grid.top() + gpui::px(1.),
        "{score:?} {grid:?}"
    );
    assert!(
        score.top() >= controls.top() && score.bottom() <= controls.bottom(),
        "{score:?} {controls:?}"
    );
    assert!(
        grid.size.height + gpui::px(1.) >= controls.size.height,
        "{grid:?} {controls:?}"
    );
    cx.read(|cx| {
        let shell = shell.read(cx);
        let output = shell.pane_for(PanelKey::Output, cx).unwrap();
        assert!(shell.active_panel(output.entity_id().into(), cx));
        assert_eq!(
            shell.player.read(cx).messages().trim(),
            "Check Playback — Same / Music / Phrase\n\
             This check found no clip problems.\n\
             Full Score and media checks run at launch.\n\
             Csound compilation waits until launch."
        );
    });
}

#[gpui::test]
fn check_playback_is_reachable_and_does_not_start_audio(cx: &mut TestAppContext) {
    let xml = SINE.replace(
        "</blueData>",
        r##"<clips version="1"><scene id="check" name="Check" color="#404040"/></clips></blueData>"##,
    );
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    let player = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::Clips, window, cx);
            shell.player.clone()
        })
    });
    view.run_until_parked();
    click(&mut view, "clips-scene-actions-0");
    click(&mut view, "clips-menu-Check Playback");
    view.run_until_parked();
    cx.read(|cx| {
        let player = player.read(cx);
        assert!(!player.active());
        assert!(player.messages().contains("Check Playback"));
    });
}

#[gpui::test]
fn clips_add_track_provisions_mixer_strip_in_audio_mode_and_round_trips(cx: &mut TestAppContext) {
    let audio_no_tracks = SINE.replacen(
        "  <score>",
        r#"  <score trackLayerMuteSoloMode="audio">"#,
        1,
    );
    assert!(audio_no_tracks.contains(r#"trackLayerMuteSoloMode="audio""#));
    let (_dir, shell, mut view) = open_score(cx, &audio_no_tracks, true);
    let project = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!()
            };
            let project = project.clone();
            shell.activate_panel(PanelKey::Clips, window, cx);
            project
        })
    });
    view.run_until_parked();
    let initial = cx.read(|cx| {
        let doc = project.read(cx).history().unwrap().document();
        (doc.mixer_snapshot(), doc.project().unwrap().save_xml())
    });
    click(&mut view, "clips-add-track");
    let added = cx.read(|cx| {
        let doc = project.read(cx).history().unwrap().document();
        (doc.mixer_snapshot(), doc.project().unwrap().save_xml())
    });
    assert_eq!(added.0.channels.len(), initial.0.channels.len() + 1);
    assert_eq!(added.0.channels[0].association, "blue-track-0");
    assert_eq!(
        added.0.channels[0].group_association.as_deref(),
        Some("blue-track-group-0")
    );
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(Command::Undo, window, cx))
        })
    });
    view.run_until_parked();
    cx.read(|cx| {
        let doc = project.read(cx).history().unwrap().document();
        assert_eq!(doc.project().unwrap().save_xml(), initial.1);
        assert_eq!(doc.mixer_snapshot(), initial.0);
    });
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            assert!(shell.apply_project_command(Command::Redo, window, cx))
        })
    });
    view.run_until_parked();
    cx.read(|cx| {
        let doc = project.read(cx).history().unwrap().document();
        assert_eq!(doc.project().unwrap().save_xml(), added.1);
        assert_eq!(doc.mixer_snapshot(), added.0);
    });
}

/// A loop, an audio clip and an Instance, over a SoundObject layer and Tracks.
const CLIPBOARD_PROJECT: &str = r##"<blueData>
    <soundObjectLibrary><soundObject type="GenericScore" objRefId="shared">
        <name>Shared</name><subjectiveDuration>2</subjectiveDuration><score>i1 0 2</score></soundObject>
    </soundObjectLibrary>
    <score>
        <soundObject type="blue.soundObject.PolyObject"><name>Group</name><soundLayer name="Layer"/>
            <soundLayer name="Holder"><soundObject type="blue.soundObject.PolyObject"><name>Nested</name>
                <subjectiveDuration>8</subjectiveDuration><soundLayer name="Inner"/></soundObject></soundLayer>
        </soundObject>
        <trackLayerGroup name="Tracks" uniqueId="group"><tracks>
            <track name="One" uniqueId="one"/><track name="Two" uniqueId="two"/><track name="Three" uniqueId="three"/>
        </tracks></trackLayerGroup>
    </score>
    <clips version="1">
        <scene id="full" name="Full" color="#404040">
            <clip id="loop" groupId="group" trackId="one" mode="loop"><soundObject type="blue.soundObject.GenericScore">
                <name>Loop</name><subjectiveDuration>2</subjectiveDuration><score>i1 0 2</score></soundObject></clip>
            <clip id="audio" groupId="group" trackId="two" mode="oneShot"><audioClip>
                <name>Take</name><audioFile>take.wav</audioFile><numChannels>2</numChannels>
                <audioDuration>1</audioDuration><duration>1</duration></audioClip></clip>
            <clip id="linked" groupId="group" trackId="three" mode="oneShot"><soundObject type="blue.soundObject.Instance">
                <name>Linked</name><subjectiveDuration>2</subjectiveDuration>
                <soundObjectReference soundObjectLibraryID="shared"/></soundObject></clip>
        </scene>
        <scene id="empty" name="Empty" color="#404040"/>
    </clips>
</blueData>"##;

#[gpui::test]
fn copied_and_cut_clips_paste_wherever_their_content_fits(cx: &mut TestAppContext) {
    use crate::workbench::library_transfer::{self, Transfer};
    use blue_data::project::ClipMode;
    use blue_host::libraries::LibraryType;

    let (_dir, shell, mut view) = open_score(cx, CLIPBOARD_PROJECT, true);
    let project = cx.read(|cx| match &shell.read(cx).playback {
        Playback::Project(project) => project.clone(),
        _ => panic!(),
    });
    let show = |view: &mut VisualTestContext, panel| {
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.activate_panel(panel, window, cx))
        });
        view.run_until_parked();
    };
    let key = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    let keys = |view: &mut VisualTestContext, keys: &str| {
        view.simulate_keystrokes(keys);
        view.run_until_parked();
    };
    // Sound objects and audio clips on the SoundObject layer and first Track.
    let score = |cx: &gpui::App| {
        let groups = project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .keyed_score_timeline();
        [&groups[0].layers[0], &groups[1].layers[0]]
            .map(|layer| (layer.objects.clone(), layer.clips.len()))
    };
    let counts = |cx: &gpui::App| score(cx).map(|(objects, clips)| (objects.len(), clips));
    let clips = |cx: &gpui::App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .clips_snapshot()
            .unwrap()
    };
    let live = |cx: &gpui::App| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .blue_live()
            .unwrap()
            .cells
            .len()
    };
    let history = |view: &mut VisualTestContext, command| {
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                assert!(shell.apply_project_command(command, window, cx))
            })
        });
        view.run_until_parked();
    };
    // Paste from a Score layer's menu, if it is offered there.
    let paste_at = |view: &mut VisualTestContext, lane: &'static str, x: f32| {
        show(view, PanelKey::Score);
        let row = view.debug_bounds(lane).unwrap();
        let at = gpui_kit::point(row.left() + gpui_kit::px(x), row.center().y);
        view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
        view.run_until_parked();
        if view.debug_bounds("score-paste").is_none() {
            keys(view, "escape");
            return false;
        }
        click(view, "score-paste");
        true
    };
    let paste = |view: &mut VisualTestContext, lane| paste_at(view, lane, 36.);
    let copy = |view: &mut VisualTestContext, slot: &'static str, letter: &str| {
        show(view, PanelKey::Clips);
        click(view, slot);
        keys(view, &format!("{key}-{letter}"));
    };
    let paste_live = |view: &mut VisualTestContext| {
        show(view, PanelKey::BlueLive);
        click(view, "blue-live-cell-0-0");
        keys(view, &format!("{key}-v"));
    };
    let paste_slot = |view: &mut VisualTestContext, slot: &'static str| {
        show(view, PanelKey::Clips);
        click(view, slot);
        keys(view, &format!("{key}-v"));
    };

    // A looped clip makes one pass in the Score and keeps its mode in Clips.
    copy(&mut view, "clips-slot-0-0", "c");
    assert!(paste(&mut view, "timeline-lane-0-0"));
    assert_eq!(cx.read(counts), [(1, 0), (0, 0)]);
    let first = cx.read(score)[0].0[0].clone();
    assert_eq!((first.name.as_str(), first.duration_beats), ("Loop", 2.));
    history(&mut view, Command::Undo);
    assert_eq!(cx.read(counts), [(0, 0), (0, 0)]);
    history(&mut view, Command::Redo);
    assert!(paste(&mut view, "timeline-lane-1-0"));
    assert!(paste_at(&mut view, "timeline-lane-1-0", 600.));
    assert_eq!(cx.read(counts), [(1, 0), (2, 0)]);
    let ids = cx
        .read(score)
        .into_iter()
        .flat_map(|(objects, _)| objects)
        .map(|object| object.key.to_opaque_id())
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(ids.len(), 3);
    paste_live(&mut view);
    assert_eq!(cx.read(live), 1);
    history(&mut view, Command::Undo);
    assert_eq!(cx.read(live), 0);
    paste_slot(&mut view, "clips-slot-1-0");
    assert!(matches!(
        cx.read(clips).scenes[1].cells[0].content,
        ClipsCellContent::Clip {
            mode: ClipMode::Loop,
            ..
        }
    ));
    history(&mut view, Command::Undo);

    // Cut removes the clip in one step, and what was cut still pastes.
    let full = |cx: &gpui::App| clips(cx).scenes[0].cells.len();
    copy(&mut view, "clips-slot-0-0", "x");
    assert_eq!(cx.read(full), 2);
    history(&mut view, Command::Undo);
    assert_eq!(cx.read(full), 3);
    history(&mut view, Command::Redo);
    assert_eq!(cx.read(full), 2);
    assert!(paste_at(&mut view, "timeline-lane-0-0", 600.));
    assert_eq!(cx.read(counts), [(2, 0), (2, 0)]);
    paste_live(&mut view);
    assert_eq!(cx.read(live), 1);
    history(&mut view, Command::Undo);
    history(&mut view, Command::Undo);
    history(&mut view, Command::Undo);
    assert_eq!(cx.read(full), 3);

    // Audio goes only on a Track layer. Start from empty Score layers.
    for _ in 0..3 {
        history(&mut view, Command::Undo);
    }
    assert_eq!(cx.read(counts), [(0, 0), (0, 0)]);
    let before = cx.read(counts);
    for letter in ["c", "x"] {
        copy(&mut view, "clips-slot-0-1", letter);
        assert!(!paste(&mut view, "timeline-lane-0-0"));
        assert!(paste(&mut view, "timeline-lane-1-0"));
        assert_eq!(cx.read(counts), [before[0], (before[1].0, 1)]);
        history(&mut view, Command::Undo);
        assert_eq!(cx.read(counts), before);
        history(&mut view, Command::Redo);
        assert_eq!(cx.read(counts)[1].1, 1);
        history(&mut view, Command::Undo);
        paste_live(&mut view);
        assert_eq!(cx.read(live), 0);
        assert!(cx.read(library_transfer::current).is_none());
        paste_slot(&mut view, "clips-slot-1-1");
        assert_eq!(cx.read(clips).scenes[1].cells.len(), 1);
        history(&mut view, Command::Undo);
    }
    history(&mut view, Command::Undo);
    assert_eq!(cx.read(full), 3);

    // An Instance follows the rules of a Score copy: its own project's Score
    // and Clips take it, and Blue Live doesn't.
    for letter in ["c", "x"] {
        copy(&mut view, "clips-slot-0-2", letter);
        assert!(paste(&mut view, "timeline-lane-0-0"));
        assert!(cx.read(score)[0].0[0].kind.ends_with(".Instance"));
        history(&mut view, Command::Undo);
        paste_live(&mut view);
        assert_eq!(cx.read(live), 0);
        paste_slot(&mut view, "clips-slot-1-2");
        assert_eq!(cx.read(clips).scenes[1].cells.len(), 1);
        history(&mut view, Command::Undo);
    }
    history(&mut view, Command::Undo);

    // Every form stays in its project.
    copy(&mut view, "clips-slot-0-0", "c");
    cx.read(|cx| {
        let document = &project.read(cx).transport().unwrap().patch.document;
        assert!(library_transfer::allows_score_clipboard(document, cx));
        assert!(!library_transfer::allows_score_clipboard("other", cx));
        assert!(
            !library_transfer::current(cx)
                .unwrap()
                .can_paste_into("other")
        );
        assert_eq!(&library_transfer::clip(cx).unwrap().document, document);
    });

    // A newer copy from a library replaces every form, and a clip replaces it.
    view.update(|_, cx| {
        library_transfer::copy(
            Transfer::detached(
                LibraryType::SoundObject,
                "Library".into(),
                r#"<soundObject type="GenericScore"><name>Library</name>
                    <subjectiveDuration>1</subjectiveDuration><score>i1 0 1</score></soundObject>"#
                    .into(),
            ),
            cx,
        )
    });
    assert!(cx.read(library_transfer::clip).is_none());
    paste_slot(&mut view, "clips-slot-1-0");
    assert!(matches!(
        &cx.read(clips).scenes[1].cells[0].content,
        ClipsCellContent::Clip { name, .. } if name == "Library"
    ));
    history(&mut view, Command::Undo);
    copy(&mut view, "clips-slot-0-1", "c");
    assert!(cx.read(library_transfer::current).is_none());

    // So does a Score or Blue Live copy.
    paste(&mut view, "timeline-lane-1-0");
    history(&mut view, Command::Undo);
    copy(&mut view, "clips-slot-0-0", "c");
    paste_live(&mut view);
    keys(&mut view, &format!("{key}-c"));
    assert!(cx.read(library_transfer::clip).is_none());
    copy(&mut view, "clips-slot-0-1", "c");
    assert!(paste(&mut view, "timeline-lane-1-0"));
    show(&mut view, PanelKey::Score);
    right_click(&mut view, "timeline-clip-1-0-0");
    click(&mut view, "score-copy");
    assert!(cx.read(library_transfer::clip).unwrap().is_audio());

    // A nested Score takes sound objects, and no audio.
    let loops = |cx: &gpui::App| {
        let document = project.read(cx).history().unwrap().document();
        document
            .project()
            .unwrap()
            .save_xml()
            .matches("<name>Loop</name>")
            .count()
    };
    show(&mut view, PanelKey::Score);
    let block = view.debug_bounds("timeline-block-0-1-0").unwrap();
    let at = gpui_kit::point(block.left() + gpui_kit::px(8.), block.center().y);
    for click_count in [1, 2] {
        view.simulate_event(gpui_kit::MouseDownEvent {
            position: at,
            button: MouseButton::Left,
            click_count,
            ..Default::default()
        });
        view.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    }
    view.run_until_parked();
    assert!(!paste(&mut view, "timeline-lane-0-0"));
    copy(&mut view, "clips-slot-0-0", "c");
    let before = cx.read(loops);
    assert!(paste(&mut view, "timeline-lane-0-0"));
    assert_eq!(cx.read(loops), before + 1);
    history(&mut view, Command::Undo);
    assert_eq!(cx.read(loops), before);
}

#[gpui::test]
fn an_external_tuning_stays_usable_between_the_score_and_clips(cx: &mut TestAppContext) {
    const PROJECT: &str = r##"<blueData><score><trackLayerGroup name="Tracks" uniqueId="group"><tracks>
        <track name="Music" uniqueId="music"><soundObject type="blue.soundObject.GenericScore">
            <name>Tuned</name><subjectiveDuration>2</subjectiveDuration><noteProcessorChain>
            <noteProcessor type="blue.noteProcessor.TuningProcessor"><pfield>4</pfield>
            <scale>unavailable.scl</scale></noteProcessor></noteProcessorChain>
            <score>i1 0 2 440</score></soundObject></track>
    </tracks></trackLayerGroup></score>
    <clips version="1"><scene id="a" name="A" color="#404040"/><scene id="b" name="B" color="#404040"/></clips>
    </blueData>"##;
    let (_dir, shell, mut view) = open_score(cx, PROJECT, true);
    let project = cx.read(|cx| match &shell.read(cx).playback {
        Playback::Project(project) => project.clone(),
        _ => panic!(),
    });
    let show = |view: &mut VisualTestContext, panel| {
        view.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.activate_panel(panel, window, cx))
        });
        view.run_until_parked();
    };
    let key = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    let keys = |view: &mut VisualTestContext, letter: &str| {
        view.simulate_keystrokes(&format!("{key}-{letter}"));
        view.run_until_parked();
    };
    let cells = |cx: &gpui::App| {
        let document = project.read(cx).history().unwrap().document();
        let snapshot = document.clips_snapshot().unwrap();
        [0, 1].map(|scene| snapshot.scenes[scene].cells.len())
    };

    // Score to Clips.
    right_click(&mut view, "timeline-block-0-0-0");
    click(&mut view, "score-copy");
    show(&mut view, PanelKey::Clips);
    click(&mut view, "clips-slot-0-0");
    keys(&mut view, "v");
    assert_eq!(cx.read(cells), [1, 0]);
    // Slot to slot, after Copy and after Cut.
    for (from, letter) in [("clips-slot-0-0", "c"), ("clips-slot-0-0", "x")] {
        click(&mut view, from);
        keys(&mut view, letter);
        click(&mut view, "clips-slot-1-0");
        keys(&mut view, "v");
        assert_eq!(cx.read(cells), [usize::from(letter == "c"), 1]);
    }
    // Clips to Score.
    show(&mut view, PanelKey::Score);
    let row = view.debug_bounds("timeline-lane-0-0").unwrap();
    let at = gpui_kit::point(row.left() + gpui_kit::px(600.), row.center().y);
    view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    click(&mut view, "score-paste");
    cx.read(|cx| {
        let document = project.read(cx).history().unwrap().document();
        let saved = document.project().unwrap().save_xml();
        assert_eq!(saved.matches("unavailable.scl").count(), 3);
    });
}

#[gpui::test]
fn a_launch_from_waiting_audio_compiles_an_edited_clip(cx: &mut TestAppContext) {
    assert!(launch_from_waiting_audio(cx, true));
}

#[gpui::test]
fn a_launch_from_current_audio_keeps_the_session(cx: &mut TestAppContext) {
    assert!(!launch_from_waiting_audio(cx, false));
}

/// Whether launching a scene compiled the project again, after the clip's
/// text was edited or not.
fn launch_from_waiting_audio(cx: &mut TestAppContext, edited: bool) -> bool {
    let (_dir, shell, mut view) = open_score(cx, SINE, true);
    let project = view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            let Playback::Project(project) = &shell.playback else {
                panic!()
            };
            let project = project.clone();
            shell.activate_panel(PanelKey::Clips, window, cx);
            project
        })
    });
    view.run_until_parked();
    click(&mut view, "clips-add-track");
    click(&mut view, "clips-create-scene");
    let document = |view: &mut VisualTestContext| {
        view.update(|_, cx| project.read(cx).history().unwrap().document().clone())
    };
    let edit = |view: &mut VisualTestContext, make: &dyn Fn(ClipsSlot) -> ClipsEdit| {
        let now = document(view);
        let clips = now.clips_snapshot().unwrap();
        let slot = ClipsSlot {
            scene_id: clips.scenes[0].id.clone(),
            group_id: clips.tracks[0].group_id.clone(),
            track_id: clips.tracks[0].track_id.clone(),
        };
        let operation = ProjectOperation::Clips(now.clips_patch(make(slot)));
        view.update(|window, cx| {
            assert!(shell.update(cx, |shell, cx| shell.script_edit(operation, window, cx)));
        });
        view.run_until_parked();
    };
    edit(&mut view, &|slot| ClipsEdit::CreateClip {
        slot,
        expected: ClipsExpected::Keep,
        object_type: ClipSoundType::GenericScore,
    });
    let player = view.update(|_, cx| shell.read(cx).player.clone());
    let install = |view: &mut VisualTestContext| {
        let now = document(view);
        let jobs = view.update(|_, cx| {
            player.update(cx, |player, cx| {
                let (jobs, _) =
                    player.install_test_clips_launcher(&now, true, false, 48_000., 64, vec![]);
                cx.notify();
                jobs
            })
        });
        view.run_until_parked();
        jobs
    };
    let wait = std::time::Duration::from_secs(5);

    let jobs = install(&mut view);
    let cells = document(&mut view).clips_snapshot().unwrap().scenes[0]
        .cells
        .clone();
    let ClipsCellContent::Clip { id, .. } = cells[0].content.clone() else {
        panic!("a clip");
    };
    if edited {
        edit(&mut view, &|slot| ClipsEdit::SetClipText {
            slot,
            clip_id: id.clone(),
            text: "i1 0 1 330".into(),
        });
    }
    click(&mut view, "clips-launch-scene-0");
    match jobs.recv_timeout(wait) {
        Ok(_) => false,
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => true,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!("nothing was launched"),
    }
}
