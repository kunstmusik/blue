//! Project preferences and presentation lifetime through real Mixer controls.
use super::*;
use crate::workbench::PanelKey;
use gpui_kit::{px, size};
use std::{cell::Cell, rc::Rc};

const METER: &str = "mixer-meter-0";
const PEAK: &str = "mixer-meter-peak-0";
const ENABLE: &str = "mixer-meters-enabled";
const PROFILE: &str = "Set Mixer Meter Profile";

fn metered() -> String {
    STUDY.replace("<mixer>", "<mixer><enableMeters>true</enableMeters>")
}

fn peaks(view: &mut VisualTestContext) -> Vec<String> {
    view.simulate_accessibility_activation();
    let json = view
        .update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        })
        .unwrap();
    let tree: serde_json::Value = serde_json::from_str(&json).unwrap();
    let mut values: Vec<_> = tree["nodes"]
        .as_object()
        .unwrap()
        .values()
        .filter_map(|node| {
            node["aria"]["label"]
                .as_str()?
                .strip_prefix("Held peak for ")
        })
        .map(str::to_owned)
        .collect();
    values.sort();
    values
}

fn select_tab(view: &mut VisualTestContext, shell: &Entity<Workbench>, selected: PanelKey) {
    view.update(|window, cx| {
        let wb = shell.read(cx);
        let id = wb.pane_for(selected, cx).unwrap().entity_id().into();
        wb.area
            .clone()
            .update(cx, |area, cx| area.select_panel(id, window, cx));
    });
    view.run_until_parked();
}

#[gpui::test]
fn bypassed_mixer_keeps_the_idle_scale_and_profile_controls(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &metered());
    click(&mut view, "mixer-enabled");
    assert!(!mixer(cx, &project).enabled);
    assert!(view.debug_bounds(METER).is_some());
    assert_eq!(
        peaks(&mut view),
        ["1 -inf dBFS", "Bus -inf dBFS", "Master -inf dBFS"]
    );
    menu(&mut view, METER);
    click(&mut view, "mixer-meter-profile-k14-rms-peak");
    assert_eq!(mixer(cx, &project).meter_profile, "k14-rms-peak");
    assert!(!mixer(cx, &project).enabled);
}

#[test]
fn new_project_meter_preferences_are_explicit_even_with_the_mixer_bypassed() {
    let editor = ProjectEditor::untitled();
    let doc = editor.history().unwrap().document();
    let settings = doc.mixer_snapshot();
    assert!(!settings.enabled);
    assert!(settings.meters_enabled);
    assert_eq!(settings.meter_profile, "peak-rms-mixing-plus-6");
    assert!(doc.realtime_meter_dimensions().is_none());
}

#[gpui::test]
fn settings_and_context_menu_replay_and_publish_without_touching_strip_identity(
    cx: &mut TestAppContext,
) {
    let (dir, shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    assert!(!before.meters_enabled);
    assert!(view.debug_bounds(METER).is_none());
    click(&mut view, "mixer-settings-gear");
    click(&mut view, ENABLE);
    key(&mut view, "escape");
    assert_history(cx, &project, true, Some("Enable Mixer Meters"));
    assert_eq!(
        peaks(&mut view),
        ["1 -inf dBFS", "Bus -inf dBFS", "Master -inf dBFS"]
    );
    let run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    click(&mut view, METER);
    key(&mut view, "shift-f10");
    click(&mut view, "mixer-meter-profile-peak-rms-linear-plus-6");
    assert!(!run.load(Ordering::Acquire));
    assert_history(cx, &project, true, Some("Enable Mixer Meters"));
    menu(&mut view, PEAK);
    click(&mut view, "mixer-meter-profile-k14-rms-peak");
    assert_history(cx, &project, true, Some(PROFILE));
    assert!(run.load(Ordering::Acquire));
    let selected = mixer(cx, &project);
    assert_eq!(selected.meter_profile, "k14-rms-peak");
    assert_eq!(selected.channels, before.channels);
    menu(&mut view, METER);
    click(&mut view, "mixer-meter-disable");
    assert_history(cx, &project, true, Some("Disable Mixer Meters"));
    assert!(view.debug_bounds(PEAK).is_none());
    let saved = mixer(cx, &project);
    project_key(&mut view, "s");
    let path = dir.path().join("score.blue");
    let reopened = ProjectEditor::open(path.clone(), true);
    let stored = reopened.history().unwrap().document().mixer_snapshot();
    assert!(!stored.meters_enabled);
    assert_eq!(stored.meter_profile, "k14-rms-peak");
    project_key(&mut view, "z");
    assert_history(cx, &project, true, Some(PROFILE));
    assert_eq!(mixer(cx, &project), selected);
    project_key(&mut view, "shift-z");
    assert_history(cx, &project, false, Some("Disable Mixer Meters"));
    assert_eq!(mixer(cx, &project), saved);
    project_key(&mut view, "z");
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project).meter_profile, before.meter_profile);
    menu(&mut view, METER);
    click(&mut view, "mixer-meter-profile-k20-rms-peak");
    assert!(cx.read(|cx| project.read(cx).history().unwrap().redo_label().is_none()));
    std::fs::write(&path, b"concurrent writer").unwrap();
    project_key(&mut view, "s");
    assert!(cx.has_pending_prompt());
    assert_eq!(std::fs::read(&path).unwrap(), b"concurrent writer");
    assert_eq!(mixer(cx, &project).meter_profile, "k20-rms-peak");
    assert_history(cx, &project, true, Some(PROFILE));
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
}

#[gpui::test]
fn moving_the_mixer_and_unchanged_polls_do_not_duplicate_repaints(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut main) = setup_with_xml(cx, &metered());
    let (panel, player) = cx.read(|cx| {
        let shell = shell.read(cx);
        (shell.mixer.clone().unwrap(), shell.player.clone())
    });
    let updates = Rc::new(Cell::new(0));
    let count = updates.clone();
    let _observe = cx.update(|cx| cx.observe(&panel, move |_, _| count.set(count.get() + 1)));
    for selected in [PanelKey::Mixer, PanelKey::Output, PanelKey::Mixer] {
        select_tab(&mut main, &shell, selected);
        assert_eq!(
            main.debug_bounds(METER).is_some(),
            selected == PanelKey::Mixer
        );
        updates.set(0);
        for _ in 0..10 {
            cx.update(|cx| player.update(cx, |_, cx| cx.notify()));
            main.run_until_parked();
        }
        assert_eq!(updates.get(), 0);
    }
    let id = cx.read(|cx| {
        shell
            .read(cx)
            .pane_for(PanelKey::Mixer, cx)
            .unwrap()
            .entity_id()
            .into()
    });
    main.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.float_panels(id, false, window, cx))
    });
    main.run_until_parked();
    let handle = cx.read(|cx| shell.read(cx).frames.host(id).unwrap().0);
    let mut child = VisualTestContext::from_window(handle, cx);
    child.simulate_resize(size(px(600.), px(460.)));
    child.update(|window, _| window.activate_window());
    child.run_until_parked();
    assert!(main.debug_bounds(METER).is_none());
    assert!(child.debug_bounds(METER).is_some());
    assert_history(cx, &project, false, None);
    menu(&mut child, METER);
    click(&mut child, "mixer-meter-profile-k12-rms-peak");
    assert_history(cx, &project, true, Some(PROFILE));
    project_key(&mut child, "z");
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn mono_and_multichannel_meter_geometry_stays_inside_the_level_controls(cx: &mut TestAppContext) {
    for channels in [1, 6, 256] {
        let xml = metered().replace(
            "<channels>2</channels>",
            &format!("<channels>{channels}</channels>"),
        );
        let (_dir, _shell, project, mut view) = setup_with_xml(cx, &xml);
        assert_eq!(mixer(cx, &project).output_channels, Some(channels));
        view.simulate_resize(size(px(600.), px(460.)));
        view.run_until_parked();
        for shortcut in ["0", "-", "+", "+"] {
            project_key(&mut view, shortcut);
            let area = view.debug_bounds(METER).unwrap();
            let peak = view.debug_bounds(PEAK).unwrap();
            let fader = view.debug_bounds("mixer-fader-0").unwrap();
            let post = view.debug_bounds("mixer-chain-0-post").unwrap();
            assert!(area.left() >= fader.right());
            assert!(area.top() >= peak.bottom());
            assert!(area.bottom() <= post.top());
            assert!(area.size.height > px(0.));
        }
        assert_history(cx, &project, false, None);
    }
}

#[gpui::test]
fn meter_settings_preserve_competing_tail_drafts(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup_with_xml(cx, &metered());
    click(&mut view, "mixer-extra-render-time");
    view.simulate_input("2");
    view.run_until_parked();
    menu(&mut view, METER);
    click(&mut view, "mixer-meter-profile-k20-rms-peak");
    assert_eq!(mixer(cx, &project).extra_render_time, 2.);
    assert_history(cx, &project, true, Some(PROFILE));
    project_key(&mut view, "z");
    assert_history(cx, &project, true, Some("Set Extra Render Time"));
    project_key(&mut view, "z");
    assert_history(cx, &project, false, None);
}

#[gpui::test]
#[ignore = "requires the current Blue Engine with Csound 7, temporary WAV files only"]
fn offline_meter_burst_clear_and_restart_use_the_measured_pass(cx: &mut TestAppContext) {
    let xml = metered().replace("aTone poscil 0.16, 440\nblueMixerOut aTone, aTone",
        "kGate = (timeinstk() &lt;= 23 ? 1 : 0)\naTone = 0dbfs * kGate\nblueMixerOut aTone, aTone * 0.5");
    let (dir, shell, project, mut view) = setup_with_xml(cx, &xml);
    let (player, timeline) = cx.read(|cx| {
        let owner = shell.read(cx);
        (owner.player.clone(), owner.timeline.clone().unwrap())
    });
    let score_rebuilds = cx.read(|cx| timeline.read(cx).score_rebuild_count());
    let render = |cx: &mut TestAppContext, view: &mut VisualTestContext, run, enabled: bool| {
        let playback = cx.read(|cx| project.read(cx).playback_snapshot().unwrap());
        let result = playback.compile(Default::default(), Default::default());
        let layout = result.meter_layout.unwrap();
        cx.update(|cx| {
            player.update(cx, |player, cx| {
                player.render_meter_test(
                    &result.result.unwrap().playback.csd_text,
                    dir.path(),
                    enabled.then_some((layout, run)),
                );
                cx.notify();
            })
        });
        view.run_until_parked();
        assert_eq!(
            cx.read(|cx| timeline.read(cx).score_rebuild_count()),
            score_rebuilds
        );
        assert_history(cx, &project, false, None);
    };
    render(cx, &mut view, 1, false);
    assert_eq!(
        peaks(&mut view),
        ["1 unavailable", "Bus unavailable", "Master unavailable"]
    );
    render(cx, &mut view, 2, true);
    let measured = ["1 0.0 dBFS, clipped", "Bus -inf dBFS", "Master -14.5 dBFS"];
    assert_eq!(peaks(&mut view), measured);
    click(&mut view, METER);
    let cleared = ["1 -inf dBFS", "Bus -inf dBFS", "Master -14.5 dBFS"];
    assert_eq!(peaks(&mut view), cleared);
    cx.update(|cx| player.update(cx, |_, cx| cx.notify()));
    view.run_until_parked();
    assert_eq!(peaks(&mut view), cleared);
    for (index, selector) in [METER, PEAK].into_iter().enumerate() {
        let at = view.debug_bounds(selector).unwrap().center();
        view.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        view.run_until_parked();
        render(cx, &mut view, 3 + index as u64, true);
        view.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        view.run_until_parked();
        assert_eq!(peaks(&mut view), measured, "old press cleared the next run");
    }
    click(&mut view, PEAK);
    assert_eq!(peaks(&mut view), cleared);
    render(cx, &mut view, 5, true);
    activate_control(&mut view, "enter");
    assert_eq!(peaks(&mut view), cleared);
    render(cx, &mut view, 6, true);
    activate_control(&mut view, "space");
    assert_eq!(peaks(&mut view), cleared);
    render(cx, &mut view, 7, true);
    menu(&mut view, METER);
    click(&mut view, "mixer-meter-clear");
    assert_eq!(peaks(&mut view), cleared);
    // An overload before the Mixer becomes visible still contributes to
    // the numeric high-water mark but the two-second clip latch has aged.
    select_tab(&mut view, &shell, PanelKey::Output);
    let panel = cx.read(|cx| shell.read(cx).mixer.clone().unwrap());
    let updates = Rc::new(Cell::new(0));
    let count = updates.clone();
    let _observe = cx.update(|cx| cx.observe(&panel, move |_, _| count.set(count.get() + 1)));
    render(cx, &mut view, 8, true);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(10));
    cx.update(|cx| player.update(cx, |_, cx| cx.notify()));
    view.run_until_parked();
    assert_eq!(updates.get(), 0);
    select_tab(&mut view, &shell, PanelKey::Mixer);
    assert_eq!(
        peaks(&mut view),
        ["1 0.0 dBFS", "Bus -inf dBFS", "Master -14.5 dBFS"]
    );
    assert!(cx.read(|cx| player.read(cx).active()));
    assert_history(cx, &project, false, None);
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.stop();
            cx.notify();
        })
    });
    view.run_until_parked();
    assert_eq!(
        peaks(&mut view),
        ["1 -inf dBFS", "Bus -inf dBFS", "Master -inf dBFS"]
    );
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn changed_meter_frame_updates_the_peak_without_editing_or_rebuilding_score(
    cx: &mut TestAppContext,
) {
    use crate::engine::{MeterFrame, MeterLane, MeterLayout, MeterPassId, MeterStrip};
    use std::sync::Arc;
    let (_dir, shell, project, mut view) = setup_with_xml(cx, &metered());
    let (player, timeline, layout) = cx.read(|cx| {
        let owner = shell.read(cx);
        let history = project.read(cx).history().unwrap();
        let document = history.document();
        let patch =
            document.mixer_patch(blue_data::project::MixerEdit::SetEnabled { enabled: true });
        let mixer = document.mixer_snapshot();
        let strips = mixer
            .channels
            .iter()
            .enumerate()
            .map(|(index, strip)| MeterStrip {
                csd_key: format!("strip_{index}"),
                strip_id: strip.id.clone(),
            })
            .collect();
        let layout = MeterLayout::new(patch.document, patch.revision, 2, strips).unwrap();
        (
            owner.player.clone(),
            owner.timeline.clone().unwrap(),
            Arc::new(layout),
        )
    });
    let before = cx.read(|cx| timeline.read(cx).score_rebuild_count());
    assert_eq!(
        peaks(&mut view),
        ["1 -inf dBFS", "Bus -inf dBFS", "Master -inf dBFS"]
    );
    for (sequence, peak, text) in [(1, 0.5, "1 -6.0 dBFS"), (2, 1.25, "1 1.9 dBFS, clipped")] {
        cx.update(|cx| {
            player.update(cx, |player, cx| {
                let mut lanes = vec![MeterLane::default(); 6];
                lanes[0] = MeterLane {
                    rms: peak / 2.,
                    peak,
                    max_peak: peak,
                };
                player.set_test_meter_frame(MeterFrame {
                    dynamic: None,
                    pass: MeterPassId { run: 1, pass: 1 },
                    layout: layout.clone(),
                    sequence,
                    invalidated_through: 0,
                    lanes,
                });
                cx.notify();
            })
        });
        view.run_until_parked();
        assert_eq!(
            peaks(&mut view),
            [text, "Bus -inf dBFS", "Master -inf dBFS"]
        );
        cx.read(|cx| {
            let history = project.read(cx).history().unwrap();
            assert_eq!(history.document().revision(), layout.revision());
            assert_eq!(timeline.read(cx).score_rebuild_count(), before);
            assert!(history.redo_label().is_none());
        });
        assert_history(cx, &project, false, None);
    }

    start_live_preview_test(cx, &shell, &project);
    click(&mut view, "mixer-mute-0");
    for sequence in 3..=5 {
        if sequence == 4 {
            view.dispatch_action(crate::UndoProject);
        }
        if sequence == 5 {
            view.dispatch_action(crate::RedoProject);
        }
        view.run_until_parked();
        cx.update(|cx| {
            player.update(cx, |player, cx| {
                player.set_test_meter_frame(MeterFrame {
                    dynamic: None,
                    pass: MeterPassId { run: 1, pass: 1 },
                    layout: layout.clone(),
                    sequence,
                    invalidated_through: 0,
                    lanes: vec![MeterLane::default(); 6],
                });
                cx.notify();
            })
        });
        view.run_until_parked();
        assert_eq!(peaks(&mut view)[0], "1 1.9 dBFS, clipped");
        assert_eq!(mixer(cx, &project).channels[0].muted, sequence != 4);
    }
    click(&mut view, "mixer-enabled");
    assert_eq!(peaks(&mut view)[0], "1 -inf dBFS");
}

#[gpui::test]
fn return_rebinding_rejects_old_presses_and_distinguishes_missing_from_zero(
    cx: &mut TestAppContext,
) {
    use crate::engine::{MeterLayout, MeterStrip};
    use blue_host::engine::{DynamicMeterBinding, DynamicMeters, MeterWindow};

    let (_dir, shell, project, mut view) = setup_with_xml(cx, &metered());
    let (player, layout, bus) = cx.read(|cx| {
        let doc = project.read(cx).history().unwrap().document();
        let channels = doc.mixer_snapshot().channels;
        let strips = [0, 2]
            .into_iter()
            .map(|i| MeterStrip {
                csd_key: format!("strip_{i}"),
                strip_id: channels[i].id.clone(),
            })
            .collect();
        (
            shell.read(cx).player.clone(),
            MeterLayout::new(doc.document_id().to_owned(), doc.revision(), 2, strips).unwrap(),
            channels[1].id.clone(),
        )
    });
    cx.update(|cx| {
        player.update(cx, |player, cx| {
            player.start_test_meters(
                layout,
                MeterWindow {
                    sequence: 1,
                    lanes: vec![[0.5; 3], [0.; 3], [0.25; 3], [0.; 3]],
                },
            );
            cx.notify();
        })
    });
    let publish = |view: &mut VisualTestContext, incarnation, sequence, peak: Option<f32>| {
        view.update(|_, cx| {
            player.update(cx, |player, cx| {
                player.publish_test_returns(DynamicMeters {
                    bindings: vec![DynamicMeterBinding {
                        owner: bus.clone(),
                        token: 4,
                        incarnation,
                    }]
                    .into(),
                    window: peak.map(|level| MeterWindow {
                        sequence,
                        lanes: vec![[level; 3]; 2],
                    }),
                    unavailable: peak.is_none(),
                });
                cx.notify();
            })
        });
        view.run_until_parked();
    };
    let measured = ["1 -6.0 dBFS", "Bus -6.0 dBFS", "Master -12.0 dBFS"];
    let unavailable = ["1 -6.0 dBFS", "Bus unavailable", "Master -12.0 dBFS"];
    let silent = ["1 -6.0 dBFS", "Bus -inf dBFS", "Master -12.0 dBFS"];
    publish(&mut view, 1, 1, Some(0.5));
    assert_eq!(peaks(&mut view), measured);
    // The GUI has already restored Bus. The worker may still have its old
    // incarnation or no data when the user presses the strip.
    for (selector, incarnation) in [("mixer-meter-1", 2), ("mixer-meter-peak-1", 3)] {
        if incarnation == 3 {
            publish(&mut view, 2, 0, None);
            assert_eq!(peaks(&mut view), unavailable);
        }
        let at = view.debug_bounds(selector).unwrap().center();
        view.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        view.run_until_parked();
        publish(&mut view, incarnation, incarnation, Some(0.5));
        view.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        view.run_until_parked();
        assert_eq!(peaks(&mut view), measured, "{selector}");
        click(&mut view, selector);
        assert_eq!(peaks(&mut view), silent, "{selector}");
    }
    publish(&mut view, 3, 0, None);
    assert_eq!(peaks(&mut view), unavailable);
    publish(&mut view, 3, 4, Some(0.));
    assert_eq!(peaks(&mut view), silent);
    publish(&mut view, 3, 5, Some(0.5));
    assert_eq!(peaks(&mut view), measured);
    assert_history(cx, &project, false, None);
}
