use super::{ClipsCellContent, ClipsSlot, PanelKey};
use crate::{
    project::Command,
    test_support::{SINE, open_score},
    workbench::Playback,
};
use gpui_kit::{self as gpui, Modifiers, MouseButton, TestAppContext, VisualTestContext};

fn click(view: &mut VisualTestContext, id: &'static str) {
    let at = view
        .debug_bounds(id)
        .unwrap_or_else(|| panic!("missing {id}"))
        .center();
    view.simulate_click(at, Modifiers::default());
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
    assert!(!cx.read(|cx| project.read(cx).history().unwrap().dirty()));
    click(&mut view, "clips-add-track");
    click(&mut view, "clips-create-scene");
    click(&mut view, "clips-create-scene");
    let initial = cx.read(snapshot);
    assert_eq!(initial.tracks.len(), 1);
    assert_eq!(initial.scenes.len(), 2);

    click(&mut view, "clips-stop-0-0");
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
    assert!(view.debug_bounds("clips-edit-dialog").is_some());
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
    assert!(view.debug_bounds("clips-edit-dialog").is_some());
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
    let at = view.debug_bounds("clips-slot-0-0").unwrap().center();
    view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
    view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    view.run_until_parked();
    click(&mut view, "clips-menu-Place in Score…");
    assert!(view.debug_bounds("clips-transfer-dialog").is_some());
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
    for apply in [false, true] {
        let at = view.debug_bounds("timeline-block-1-0-0").unwrap().center();
        view.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        view.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
        view.run_until_parked();
        click(&mut view, "score-copy-to-clips");
        assert!(view.debug_bounds("clips-transfer-dialog").is_some());
        if apply {
            click(&mut view, "clips-transfer-apply");
        } else {
            view.simulate_keystrokes("escape");
            view.run_until_parked();
            assert!(cx.read(snapshot).scenes[0].cells.is_empty());
        }
    }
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
        let bin = cx.try_global::<super::BinClipboard>().unwrap();
        assert_eq!(&bin.document, document);
        assert_eq!(bin.generation, super::library_transfer::generation(cx));
        assert!(bin.xml.contains("soundObjectLibraryID=\"phrase\""));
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
