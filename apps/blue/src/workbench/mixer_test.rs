//! Exercise mixer commands through the workbench, including history and publication.
mod audio;
mod clipboard;
mod definition;
mod history;
mod level;
mod live_delay;
mod meters;
mod number;
pub(super) mod paint_measurement;
mod pan;
pub(super) mod pan_audio;
mod routing;
mod routing_lifecycle;
mod send;
mod send_transfer;
mod visibility;
mod windows;
use super::{Playback, ProjectEditor, Workbench};
use crate::test_support::open_score;
use blue_data::project::MixerSnapshot;
use gpui_kit::{self as gpui, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use std::sync::atomic::Ordering;

const STUDY: &str = include_str!("../../../../rust/fixtures/mixer-insert-study.blue");
const PRE_GAIN: &str = "mixer-entry-2-pre-0";
const POST_GAIN: &str = "mixer-entry-2-post-0";

fn setup(
    cx: &mut TestAppContext,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    setup_with_xml(cx, STUDY)
}

fn setup_with_xml(
    cx: &mut TestAppContext,
    xml: &str,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    setup_with_xml_focus(cx, xml, PRE_GAIN)
}

fn setup_with_xml_focus(
    cx: &mut TestAppContext,
    xml: &str,
    focus_entry: &'static str,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    let (dir, shell, project, mut view) = setup_docked(cx, xml);
    // Maximize the bottom group so both chain rows and their menus fit.
    click(&mut view, focus_entry);
    key(&mut view, "shift-escape");
    assert!(view.debug_bounds("mixer-master").is_some());
    (dir, shell, project, view)
}

fn setup_docked(
    cx: &mut TestAppContext,
    xml: &str,
) -> (
    tempfile::TempDir,
    Entity<Workbench>,
    Entity<ProjectEditor>,
    VisualTestContext,
) {
    let (dir, shell, mut view) = open_score(cx, xml, true);
    // Exercise Kit tab transitions with Output docked beside Mixer.
    view.dispatch_action(crate::ShowOutput);
    view.run_until_parked();
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    assert!(view.debug_bounds("mixer-panel").is_none());
    key(&mut view, "shift-f5");
    assert!(view.debug_bounds("mixer-panel").is_some());
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!("expected an editable project");
        };
        project.clone()
    });
    (dir, shell, project, view)
}

fn accessibility_tree(view: &mut VisualTestContext) -> serde_json::Value {
    let json = view
        .update(|window, cx| {
            // GPUI Kit caches the dock subtree. Force a fresh AccessKit tree.
            window.refresh();
            window.draw(cx).clear(cx);
            window.debug_a11y_tree_json()
        })
        .unwrap();
    serde_json::from_str(&json).unwrap()
}

fn key(view: &mut VisualTestContext, shortcut: &str) {
    view.simulate_keystrokes(shortcut);
    view.run_until_parked();
}

// GPUI activates a focused button on release, not just key down.
fn activate_control(view: &mut VisualTestContext, key: &'static str) {
    let keystroke = gpui::Keystroke::parse(key).unwrap();
    view.simulate_event(gpui::KeyDownEvent {
        keystroke: keystroke.clone(),
        is_held: false,
        prefer_character_input: false,
    });
    view.simulate_event(gpui::KeyUpEvent { keystroke });
    view.run_until_parked();
}

fn project_key(view: &mut VisualTestContext, shortcut: &str) {
    let modifier = if cfg!(target_os = "macos") {
        "cmd"
    } else {
        "ctrl"
    };
    key(view, &format!("{modifier}-{shortcut}"));
}

fn click(view: &mut VisualTestContext, selector: &'static str) {
    let bounds = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    view.simulate_click(bounds.center(), Modifiers::default());
    view.run_until_parked();
}

fn menu(view: &mut VisualTestContext, selector: &'static str) {
    let bounds = view
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    let at = bounds.center();
    let mods = Modifiers::default();
    view.simulate_mouse_move(at, None, mods);
    view.simulate_mouse_down(at, MouseButton::Right, mods);
    view.simulate_mouse_up(at, MouseButton::Right, mods);
    view.run_until_parked();
}

fn mixer(cx: &TestAppContext, project: &Entity<ProjectEditor>) -> MixerSnapshot {
    cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .mixer_snapshot()
    })
}

fn start_live_preview_test(
    cx: &mut TestAppContext,
    shell: &Entity<Workbench>,
    project: &Entity<ProjectEditor>,
) -> Entity<crate::engine::Player> {
    let document = cx.read(|cx| project.read(cx).history().unwrap().document().clone());
    cx.update(|cx| {
        let player = shell.read(cx).player.clone();
        player.update(cx, |player, _| player.enable_preview_test(&document));
        player
    })
}

fn assert_history(
    cx: &TestAppContext,
    project: &Entity<ProjectEditor>,
    dirty: bool,
    label: Option<&str>,
) {
    cx.read(|cx| {
        let history = project.read(cx).history().unwrap();
        assert_eq!(history.dirty(), dirty);
        assert_eq!(history.undo_label(), label);
    });
}

#[gpui::test]
fn send_shortcuts_and_short_dock_follow_the_real_destination(cx: &mut TestAppContext) {
    let xml=STUDY.replacen(r#"<effectsChain bin="pre"/>"#,r#"<effectsChain bin="pre"><send><sendChannel>Bus</sendChannel><level>0.4</level></send></effectsChain>"#,1);
    let (_dir, shell, mut view) = open_score(cx, &xml, true);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    let project = cx.read(|cx| {
        let Playback::Project(project) = &shell.read(cx).playback else {
            panic!()
        };
        project.clone()
    });
    assert!(view.debug_bounds("blue-rail-Mixer").is_some());
    key(&mut view, "shift-f5");
    let before = mixer(cx, &project);
    let send = "mixer-entry-0-pre-0";
    click(&mut view, send);
    key(&mut view, "alt-m");
    assert!(view.debug_bounds("mixer-send-chooser").is_some());
    key(&mut view, "escape");
    assert_eq!(mixer(cx, &project), before);
    key(&mut view, "space");
    assert!(!mixer(cx, &project).channels[0].pre[0].enabled);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    menu(&mut view, send);
    click(&mut view, "mixer-move-send");
    click(&mut view, "mixer-send-choice-0");
    let destination = view.debug_bounds("mixer-entry-0-post-0").unwrap();
    let viewport = view.debug_bounds("mixer-main").unwrap();
    assert!(
        destination.top() >= viewport.top() && destination.bottom() <= viewport.bottom(),
        "{destination:?} in {viewport:?}"
    );
    project_key(&mut view, "z");
    key(&mut view, "space");
    assert!(!mixer(cx, &project).channels[0].pre[0].enabled);
}

#[gpui::test]
fn switching_tabs_invalidates_a_pending_removal(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    click(&mut view, PRE_GAIN);
    key(&mut view, "delete");
    assert!(cx.has_pending_prompt());
    for key in [super::PanelKey::Output, super::PanelKey::Mixer] {
        view.update(|window, cx| {
            let wb = shell.read(cx);
            let id = wb.pane_for(key, cx).unwrap().entity_id().into();
            wb.area
                .clone()
                .update(cx, |area, cx| area.select_panel(id, window, cx));
        });
        view.run_until_parked();
    }
    cx.simulate_prompt_answer("Remove");
    view.run_until_parked();
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    assert!(!cx.read(|cx| project.read(cx).prompt_active()));
}

#[gpui::test]
fn mixer_activation_and_bypass_replay_and_save(cx: &mut TestAppContext) {
    let (dir, shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    assert!(before.enabled);
    let original_csd = cx.read(|cx| project.read(cx).csd().unwrap());
    let run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    assert!(!run.load(Ordering::Acquire));
    click(&mut view, "mixer-enabled");
    assert!(run.load(Ordering::Acquire));
    let disabled = mixer(cx, &project);
    assert!(!disabled.enabled);
    for (disabled_ch, before_ch) in disabled.channels.iter().zip(&before.channels) {
        assert_eq!(
            (
                &disabled_ch.id,
                disabled_ch.kind,
                &disabled_ch.name,
                disabled_ch.muted,
                disabled_ch.solo,
                &disabled_ch.pre,
                &disabled_ch.post,
            ),
            (
                &before_ch.id,
                before_ch.kind,
                &before_ch.name,
                before_ch.muted,
                before_ch.solo,
                &before_ch.pre,
                &before_ch.post,
            )
        );
        assert!(!disabled_ch.output_included);
        assert!(!disabled_ch.has_included_send);
        assert!(!disabled_ch.reaches_audible_output);
    }
    assert_history(cx, &project, true, Some("Disable Mixer"));
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), disabled);
    project_key(&mut view, "z");

    menu(&mut view, POST_GAIN);
    click(&mut view, "mixer-toggle-entry");
    let bypassed = mixer(cx, &project);
    assert_eq!(bypassed.channels[2].pre, before.channels[2].pre);
    let mut expected = before.channels[2].post[0].clone();
    expected.enabled = false;
    assert_eq!(bypassed.channels[2].post, [expected]);
    assert_history(cx, &project, true, Some("Bypass Mixer Entry"));
    let changed_csd = cx.read(|cx| project.read(cx).csd().unwrap());
    assert_ne!(changed_csd, original_csd);
    project_key(&mut view, "s");
    assert_history(cx, &project, false, Some("Bypass Mixer Entry"));
    let saved = ProjectEditor::open(dir.path().join("score.blue"), true);
    let reopened = saved.history().unwrap().document().mixer_snapshot();
    assert!(reopened.enabled);
    assert!(reopened.channels[2].pre[0].enabled);
    assert!(!reopened.channels[2].post[0].enabled);
    assert_eq!(saved.csd(), Some(changed_csd.clone()));

    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, true, None);
    assert_eq!(cx.read(|cx| project.read(cx).csd()), Some(original_csd));
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), bypassed);
    assert_history(cx, &project, false, Some("Bypass Mixer Entry"));
    assert_eq!(cx.read(|cx| project.read(cx).csd()), Some(changed_csd));
}

#[gpui::test]
fn mixer_selection_tracks_same_name_entry_across_move_and_replay(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);
    let pre = &before.channels[2].pre[0];
    let post = &before.channels[2].post[0];
    assert_eq!(pre.name, post.name);
    assert_ne!(pre.id, post.id);

    menu(&mut view, PRE_GAIN);
    assert!(view.debug_bounds("mixer-entry-selected-2-pre-0").is_some());
    click(&mut view, "mixer-move-to-other-tap");
    let moved = mixer(cx, &project);
    assert!(moved.channels[2].pre.is_empty());
    assert_eq!(moved.channels[2].post, [post.clone(), pre.clone()]);
    assert!(view.debug_bounds("mixer-entry-selected-2-post-1").is_some());
    assert_history(cx, &project, true, Some("Move Mixer Chain Entry"));

    key(&mut view, "shift-up");
    key(&mut view, "alt-shift-up");
    assert_eq!(mixer(cx, &project), moved);
    key(&mut view, "alt-up");
    let reordered = mixer(cx, &project);
    assert_eq!(reordered.channels[2].post, [pre.clone(), post.clone()]);
    assert!(view.debug_bounds("mixer-entry-selected-2-post-0").is_some());
    key(&mut view, "alt-up"); // At the boundary, this adds no history entry.
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), moved);
    assert!(view.debug_bounds("mixer-entry-selected-2-post-1").is_some());
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    assert!(view.debug_bounds("mixer-entry-selected-2-pre-0").is_some());
    assert_history(cx, &project, false, None);
    project_key(&mut view, "shift-z");
    assert_eq!(mixer(cx, &project), moved);
    assert!(view.debug_bounds("mixer-entry-selected-2-post-1").is_some());
    key(&mut view, "alt-up");
    assert_eq!(mixer(cx, &project), reordered);
}

#[gpui::test]
fn mixer_remove_requires_confirmation_and_preserves_a_new_draft(cx: &mut TestAppContext) {
    let (_dir, _shell, project, mut view) = setup(cx);
    let before = mixer(cx, &project);

    menu(&mut view, POST_GAIN);
    click(&mut view, "mixer-remove");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    view.run_until_parked();
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);

    click(&mut view, POST_GAIN);
    key(&mut view, "delete");
    assert!(cx.has_pending_prompt());
    view.update(|window, cx| {
        let title = project.read(cx).draft.as_ref().unwrap().title.clone();
        title.update(cx, |title, cx| {
            title.set_value("Pending title", window, cx);
            cx.emit(gpui::component::input::InputEvent::Change);
        });
    });
    view.run_until_parked();
    cx.simulate_prompt_answer("Remove");
    view.run_until_parked();
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
    cx.read(|cx| {
        let project = project.read(cx);
        assert!(project.pending(cx));
        assert_eq!(
            project
                .draft
                .as_ref()
                .unwrap()
                .title
                .read(cx)
                .value()
                .as_ref(),
            "Pending title"
        );
    });
    if cx.has_pending_prompt() {
        cx.simulate_prompt_answer("OK");
        view.run_until_parked();
    }
    view.dispatch_action(crate::DiscardProject);
    view.run_until_parked();

    click(&mut view, POST_GAIN);
    key(&mut view, "delete");
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Remove");
    view.run_until_parked();
    let removed = mixer(cx, &project);
    assert_eq!(removed.channels[2].pre, before.channels[2].pre);
    assert!(removed.channels[2].post.is_empty());
    assert_history(cx, &project, true, Some("Remove Mixer Chain Entry"));
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);
}

pub(super) fn linked_study_xml() -> String {
    STUDY
        .replacen("<score>", r#"<score trackLayerMuteSoloMode="audio">"#, 1)
        .replace(
            "<channelList list=\"channels\">",
            r#"<channelListGroups>
              <channelList listName="Old Mixer" association="grp-1">
                <channel association="trk-1"><name></name><outChannel>Master</outChannel><level>0</level><muted>false</muted><solo>false</solo>
                  <effectsChain bin="pre"><send><sendChannel>Bus</sendChannel><level>0.5</level><enabled>true</enabled></send></effectsChain><effectsChain bin="post"/>
                </channel>
              </channelList>
              <channelList listName="Old Mixer" association="grp-2">
                <channel association="trk-2"><name></name><outChannel>Master</outChannel><level>0</level><muted>false</muted><solo>false</solo>
                  <effectsChain bin="pre"/><effectsChain bin="post"/>
                </channel>
              </channelList>
            </channelListGroups><channelList list="channels">"#,
        )
        .replace(
            "  </score>",
            r#"  <trackLayerGroup name="Old Score" uniqueId="grp-1"><tracks>
    <track name="Alpha" uniqueId="trk-1" muted="true" solo="false"/>
  </tracks></trackLayerGroup>
  <trackLayerGroup name="Old Score" uniqueId="grp-2"><tracks>
    <track name="Beta" uniqueId="trk-2"/>
    <track name="Orphan" uniqueId="trk-missing"/>
  </tracks></trackLayerGroup>
  </score>"#,
        )
        .replace(
            "<name>Master</name><outChannel>Master</outChannel><level>0</level><muted>false</muted><solo>false</solo>",
            "<name>Master</name><outChannel>Master</outChannel><level>0</level><muted>false</muted><solo>true</solo>",
        )
}

#[gpui::test]
fn gate_buttons_master_solo_absence_bypass_and_audio_header_sync(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) =
        setup_with_xml_focus(cx, &linked_study_xml(), "mixer-entry-4-pre-0");
    let snap = mixer(cx, &project);
    assert_eq!(snap.channels.len(), 5);
    let master_index = 4;
    // Master has M button only, never S even with legacy <solo>true</solo>.
    assert!(view.debug_bounds("mixer-mute-4").is_some());
    assert!(view.debug_bounds("mixer-solo-4").is_none());
    assert!(snap.channels[master_index].solo);
    assert!(!snap.channels[master_index].solo_available);
    assert!(!snap.channels[master_index].solo_effective);

    // Unnamed tracks in separate groups with equal captions restart at Track 1.
    assert_eq!(
        super::mixer::view_display_name(&snap.channels[0], 0),
        "Track 1"
    );
    assert_eq!(
        super::mixer::view_display_name(&snap.channels[1], 1),
        "Track 1"
    );
    assert!(view.debug_bounds("mixer-group-header-0").is_some());
    assert!(view.debug_bounds("mixer-group-header-1").is_some());

    // Mute track 0 from Mixer; Audio header reflects it while Event flag remains untouched.
    let run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    click(&mut view, "mixer-mute-0");
    assert!(run.load(Ordering::Acquire));
    assert!(mixer(cx, &project).channels[0].muted);
    assert_history(cx, &project, true, Some("Mute Channel"));
    cx.read(|cx| {
        let doc = project.read(cx).history().unwrap().document();
        let layers = doc.score_layer_targets();
        let linked = layers.iter().find(|l| l.name == "Alpha").unwrap();
        let orphan = layers.iter().find(|l| l.name == "Orphan").unwrap();
        assert_eq!(
            linked.mute_solo_authority,
            blue_data::project::LayerMuteSoloAuthority::Audio
        );
        assert!(linked.muted);
        assert_eq!(
            orphan.mute_solo_authority,
            blue_data::project::LayerMuteSoloAuthority::UnlinkedAudio
        );
        // Authored Event flag stays separate (still true).
        let timeline_layer = &doc.score_timeline()[1].layers[0];
        assert!(timeline_layer.muted);
    });

    // Use the actual header and its cached projection. A second Mute
    // instead of Unmute would be a no-op against the document.
    project_key(&mut view, "z");
    assert!(!mixer(cx, &project).channels[0].muted);
    project_key(&mut view, "shift-z");
    key(&mut view, "shift-escape");
    click(&mut view, "timeline-mute-1-0");
    assert!(!mixer(cx, &project).channels[0].muted);
    key(&mut view, "shift-f5");
    click(&mut view, "mixer-entry-4-pre-0");
    key(&mut view, "shift-escape");
    assert_history(cx, &project, true, Some("Unmute Layer"));

    // Solo return (Bus, index 3) and mute it: wet-only indicator on track 0.
    click(&mut view, "mixer-solo-3");
    assert!(mixer(cx, &project).channels[3].solo);
    assert_history(cx, &project, true, Some("Solo Channel"));
    assert!(mixer(cx, &project).channels[0].output_excluded_by_solo);
    assert!(mixer(cx, &project).channels[0].has_included_send);
    assert!(mixer(cx, &project).channels[0].reaches_audible_output);
    click(&mut view, "mixer-mute-3");
    assert!(mixer(cx, &project).channels[0].output_excluded_by_solo);
    assert!(mixer(cx, &project).channels[0].has_included_send);
    assert!(!mixer(cx, &project).channels[0].reaches_audible_output);
    assert!(
        super::mixer::mute_tooltip(&mixer(cx, &project).channels[0], "Track 1", true)
            .contains("blocked")
    );

    // Disable mixer: gate buttons become inactive and clicks make no change.
    click(&mut view, "mixer-enabled");
    assert!(!mixer(cx, &project).enabled);
    let bypassed_before = mixer(cx, &project);
    let run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    click(&mut view, "mixer-mute-0");
    click(&mut view, "mixer-solo-0");
    assert_eq!(mixer(cx, &project), bypassed_before);
    assert!(!run.load(Ordering::Acquire));
    assert_history(cx, &project, true, Some("Disable Mixer"));
}

#[gpui::test]
fn group_rename_extra_render_time_composition_cancel_and_stale_float(cx: &mut TestAppContext) {
    let (_dir, shell, project, mut view) =
        setup_with_xml_focus(cx, &linked_study_xml(), "mixer-entry-4-pre-0");
    let before = mixer(cx, &project);
    let original_xml = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .project()
            .unwrap()
            .save_xml()
    });

    // Extra render time: Escape cancels without dirtying or invalidating playback.
    let run = cx.update(|cx| {
        shell
            .read(cx)
            .player
            .clone()
            .update(cx, |player, _| player.watch_edits())
    });
    click(&mut view, "mixer-extra-render-time");
    view.simulate_input("9.5");
    view.run_until_parked();
    key(&mut view, "escape");
    assert_eq!(mixer(cx, &project).extra_render_time, 0.0);
    assert_history(cx, &project, false, None);
    assert!(!run.load(Ordering::Acquire));

    // Invalid tail text shows status, creates no history, and keeps playback prepared.
    click(&mut view, "mixer-extra-render-time");
    view.simulate_input("-2");
    view.run_until_parked();
    key(&mut view, "enter");
    assert!(view.debug_bounds("mixer-status").is_some());
    assert_eq!(mixer(cx, &project).extra_render_time, 0.0);
    assert_history(cx, &project, false, None);
    assert!(!run.load(Ordering::Acquire));

    // IME composition suppresses Enter confirmation.
    click(&mut view, "mixer-extra-render-time");
    view.update(|window, cx| {
        let mixer_panel = shell.read(cx).mixer.clone().unwrap();
        mixer_panel.update(cx, |panel, cx| {
            panel.test_set_composing("0.75", window, cx);
        });
    });
    view.run_until_parked();
    key(&mut view, "enter");
    assert_eq!(mixer(cx, &project).extra_render_time, 0.0);
    assert_history(cx, &project, false, None);
    key(&mut view, "escape");

    // Valid tail via Enter commits one semantic undo label and invalidates playback.
    click(&mut view, "mixer-extra-render-time");
    view.simulate_input("0.75");
    view.run_until_parked();
    key(&mut view, "enter");
    assert!(run.load(Ordering::Acquire));
    assert_eq!(mixer(cx, &project).extra_render_time, 0.75);
    assert_history(cx, &project, true, Some("Set Extra Render Time"));

    // Undo restores 0.0 cleanly.
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project).extra_render_time, 0.0);
    assert_history(cx, &project, false, None);

    // Valid tail via blur commits one semantic undo label and invalidates playback.
    click(&mut view, "mixer-extra-render-time");
    view.simulate_input("0.5");
    view.run_until_parked();
    click(&mut view, "mixer-entry-4-pre-0");
    assert_eq!(mixer(cx, &project).extra_render_time, 0.5);
    assert_history(cx, &project, true, Some("Set Extra Render Time"));
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project).extra_render_time, 0.0);
    assert_history(cx, &project, false, None);

    // Double-click group header 0 to open rename dialog; blank and "null" are rejected inline.
    let double_click_header = |view: &mut VisualTestContext| {
        let position = view.debug_bounds("mixer-group-header-0").unwrap().center();
        let modifiers = Modifiers::default();
        view.simulate_event(gpui::MouseDownEvent {
            position,
            button: MouseButton::Left,
            modifiers,
            click_count: 2,
            first_mouse: false,
        });
        view.simulate_event(gpui::MouseUpEvent {
            position,
            button: MouseButton::Left,
            modifiers,
            click_count: 2,
        });
        view.run_until_parked();
    };
    double_click_header(&mut view);
    assert!(view.debug_bounds("mixer-group-rename-dialog").is_some());
    view.simulate_input(" null ");
    view.run_until_parked();
    click(&mut view, "mixer-group-rename-ok");
    assert!(view.debug_bounds("mixer-group-rename-error").is_some());
    assert_history(cx, &project, false, None);
    // Escape closes the rename dialog with no edit or dirty state.
    key(&mut view, "escape");
    assert!(view.debug_bounds("mixer-group-rename-dialog").is_none());
    assert_history(cx, &project, false, None);

    // Dismiss over the Master button without clicking through the backdrop.
    double_click_header(&mut view);
    key(&mut view, "tab");
    click(&mut view, "mixer-mute-4");
    assert!(view.debug_bounds("mixer-group-rename-dialog").is_none());
    assert_eq!(mixer(cx, &project), before);
    assert_history(cx, &project, false, None);

    // Valid group rename updates both Mixer and Score and leaves group 1 untouched.
    double_click_header(&mut view);
    assert!(view.debug_bounds("mixer-group-rename-dialog").is_some());
    view.simulate_input("Percussion");
    view.run_until_parked();
    click(&mut view, "mixer-group-rename-ok");
    assert!(view.debug_bounds("mixer-group-rename-dialog").is_none());
    let renamed = mixer(cx, &project);
    assert_eq!(renamed.channels[0].group, "Percussion");
    assert_eq!(renamed.channels[1].group, "Old Mixer");
    assert_history(cx, &project, true, Some("Rename Channel List Group"));
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), before);
    let restored_xml = cx.read(|cx| {
        project
            .read(cx)
            .history()
            .unwrap()
            .document()
            .project()
            .unwrap()
            .save_xml()
    });
    assert_eq!(restored_xml, original_xml);

    // Obsolete presentation invalidates an open draft with no edit or dirty state.
    click(&mut view, "mixer-extra-render-time");
    view.simulate_input("2.25");
    view.run_until_parked();
    view.update(|_, cx| {
        let mixer_panel = shell.read(cx).mixer.clone().unwrap();
        mixer_panel.update(cx, |panel, cx| panel.test_invalidate_presentation(cx));
    });
    view.run_until_parked();
    assert_eq!(mixer(cx, &project).extra_render_time, 0.0);
    assert_history(cx, &project, false, None);
}

#[gpui::test]
fn pending_tail_is_settled_once_before_gate_and_save_and_survives_failed_publication(
    cx: &mut TestAppContext,
) {
    let (dir, _, project, mut view) = setup(cx);
    let original = mixer(cx, &project);
    click(&mut view, "mixer-extra-render-time");
    view.simulate_input("2");
    view.run_until_parked();
    click(&mut view, "mixer-mute-0");
    let edited = mixer(cx, &project);
    assert!(edited.channels[0].muted);
    assert_eq!(edited.extra_render_time, 2.);
    assert_history(cx, &project, true, Some("Mute Channel"));
    project_key(&mut view, "z");
    assert_history(cx, &project, true, Some("Set Extra Render Time"));
    assert!(!mixer(cx, &project).channels[0].muted);
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), original);
    assert_history(cx, &project, false, None);

    // Save from the focused input. This new value branches away from the mute.
    click(&mut view, "mixer-extra-render-time");
    view.simulate_input("0.75");
    view.run_until_parked();
    project_key(&mut view, "s");
    let path = dir.path().join("score.blue");
    let reopened = ProjectEditor::open(path.clone(), true);
    assert_eq!(
        reopened
            .history()
            .unwrap()
            .document()
            .mixer_snapshot()
            .extra_render_time,
        0.75
    );
    assert_history(cx, &project, false, Some("Set Extra Render Time"));
    assert!(cx.read(|cx| project.read(cx).history().unwrap().redo_label().is_none()));
    let saved = mixer(cx, &project);
    assert_eq!(saved.channels, original.channels);

    std::fs::write(&path, b"external change").unwrap();
    click(&mut view, "mixer-extra-render-time");
    view.simulate_input("1.125");
    view.run_until_parked();
    project_key(&mut view, "s");
    assert!(cx.has_pending_prompt());
    assert_eq!(std::fs::read(&path).unwrap(), b"external change");
    assert_eq!(mixer(cx, &project).extra_render_time, 1.125);
    assert_history(cx, &project, true, Some("Set Extra Render Time"));
    cx.simulate_prompt_answer("OK");
    view.run_until_parked();
    project_key(&mut view, "z");
    assert_eq!(mixer(cx, &project), saved);
    assert_history(cx, &project, false, Some("Set Extra Render Time"));
}

#[gpui::test]
fn mixer_preview_retains_rejected_text_until_explicit_cancellation(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, &linked_study_xml(), true);
    view.update(|window, _| window.activate_window());
    view.run_until_parked();
    click(&mut view, "blue-rail-Mixer");
    click(&mut view, "mixer-extra-render-time");
    view.simulate_input("-2");
    view.run_until_parked();
    click(&mut view, "blue-rail-Output");
    assert!(view.debug_bounds("mixer-status").is_some());
    assert!(cx.read(|cx| shell.read(cx).mixer_editing(cx)));
    let project = cx.read(|cx| shell.read(cx).script_project().unwrap());
    assert_eq!(mixer(cx, &project).extra_render_time, 0.);
    assert_history(cx, &project, false, None);
    click(&mut view, "mixer-extra-render-time");
    key(&mut view, "escape");
    click(&mut view, "blue-rail-Output");
    assert!(cx.read(|cx| {
        let s = shell.read(cx);
        s.slideout(cx).is_some_and(|(id, ..)| id == s.output)
    }));
}

// These menu ownership tests need the pointer above a short, customized preview.
fn short_mixer_preview(shell: &Entity<Workbench>, view: &mut VisualTestContext) {
    view.update(|window, cx| {
        window.activate_window();
        shell.update(cx, |shell, cx| {
            shell.save_preview_size(
                super::PanelKey::Mixer,
                gpui::component::dock::DockPlacement::Bottom,
                245.,
                cx,
            );
        });
    });
}

#[gpui::test]
fn mixer_preview_owns_insert_menu_above_panel(cx: &mut TestAppContext) {
    let (_dir, shell, mut view) = open_score(cx, &linked_study_xml(), true);
    short_mixer_preview(&shell, &mut view);
    view.run_until_parked();
    click(&mut view, "blue-rail-Mixer");
    let preview = view.debug_bounds("blue-slideout").unwrap();
    menu(&mut view, "mixer-entry-4-pre-0");
    let add = view.debug_bounds("mixer-add-effect").unwrap();
    assert!(add.center().y < preview.top(), "{add:?} {preview:?}");
    click(&mut view, "mixer-add-effect");
    assert!(view.debug_bounds("effect-definition-fields").is_some());
    assert!(view.debug_bounds("blue-slideout").is_some());
}
