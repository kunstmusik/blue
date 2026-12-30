use super::{Midi, scale};
use crate::{
    project::{Command, ProjectEditor},
    test_support::{SINE, open_score},
    workbench::{PanelKey, Playback},
};
use blue_data::project::{MidiInputEdit, MidiInputSnapshot, MidiKeyMapping, ProjectOperation};
use gpui_kit::{
    self as gpui, App, AppContext, Entity, Modifiers, TestAppContext, VisualTestContext,
};

#[test]
fn scala_keeps_electron_midi_ratios_and_reports_invalid_files() {
    let scale = scale::parse("! sample\nTest scale\n3\n3/2 perfect fifth\n700.0\n2\n").unwrap();
    assert_eq!(scale.name, "Test scale");
    assert_eq!(scale.base_frequency, 261.6255653005986);
    assert_eq!(scale.octave, 2.);
    assert_eq!(scale.ratios, [1.5, 2_f64.powf(700. / 1200.), 2.]);
    assert!(scale::parse("A\n2\n3/2\n").is_err());
    assert!(scale::parse("A\n1\n3/0\n").is_err());
}

fn snapshot(project: &Entity<ProjectEditor>, cx: &App) -> MidiInputSnapshot {
    project
        .read(cx)
        .history()
        .unwrap()
        .document()
        .midi_input()
        .unwrap()
}

fn click(view: &mut VisualTestContext, id: &'static str) {
    let point = view.debug_bounds(id).expect(id).center();
    view.simulate_click(point, Modifiers::default());
    view.run_until_parked();
}

#[gpui::test]
fn constant_publishes_finalized_text_and_project_undo_redo(cx: &mut TestAppContext) {
    let (_dir, owner, mut view) = open_score(cx, SINE, true);
    let project = view.update(|window, cx| {
        owner.update(cx, |owner, cx| {
            owner.activate_panel(PanelKey::MidiInput, window, cx);
            let Playback::Project(project) = &owner.playback else {
                panic!("missing current project")
            };
            project.clone()
        })
    });
    view.run_until_parked();
    assert!(view.debug_bounds("midi-input").is_some());

    let before = view.read(|cx| snapshot(&project, cx));
    click(&mut view, "midi-input-amp-constant");
    view.dispatch_action(gpui::component::input::SelectAll);
    view.simulate_input("0.1");
    view.run_until_parked();
    assert_eq!(view.read(|cx| snapshot(&project, cx)), before);
    view.simulate_keystrokes("escape");
    assert_eq!(view.read(|cx| snapshot(&project, cx)), before);

    click(&mut view, "midi-input-amp-constant");
    view.dispatch_action(gpui::component::input::SelectAll);
    view.simulate_input("0.25");
    view.simulate_keystrokes("enter");
    view.run_until_parked();
    assert_eq!(view.read(|cx| snapshot(&project, cx).amp_constant), "0.25");
    view.update(|window, cx| {
        owner.update(cx, |owner, cx| {
            owner.project_command(Command::Undo, window, cx)
        });
    });
    assert_eq!(view.read(|cx| snapshot(&project, cx)), before);
    view.update(|window, cx| {
        owner.update(cx, |owner, cx| {
            owner.project_command(Command::Redo, window, cx)
        });
    });
    assert_eq!(view.read(|cx| snapshot(&project, cx).amp_constant), "0.25");
}

#[gpui::test]
fn save_settles_the_focused_constant_before_writing(cx: &mut TestAppContext) {
    let (dir, owner, mut view) = open_score(cx, SINE, true);
    view.update(|window, cx| {
        owner.update(cx, |owner, cx| {
            owner.activate_panel(PanelKey::MidiInput, window, cx);
        })
    });
    view.run_until_parked();
    click(&mut view, "midi-input-amp-constant");
    view.dispatch_action(gpui::component::input::SelectAll);
    view.simulate_input("0.125");
    view.run_until_parked();
    let frame = view.debug_bounds("midi-input-amp-constant").unwrap();
    view.update(|window, cx| {
        let panel = owner.read(cx).midi.clone().unwrap();
        panel.update(cx, |panel, cx| {
            let input = &panel.field.as_ref().unwrap().input;
            let line = input.read(cx).row_bounds(0).unwrap();
            assert!((line.center().y - frame.center().y).abs() <= gpui::px(1.));
            let id = input.entity_id();
            let scope = panel.scope(window, cx).unwrap();
            panel.open_constant(super::Constant::Pitch, &scope, window, cx);
            assert_eq!(panel.field.as_ref().unwrap().input.entity_id(), id);
            assert!(!panel.apply(
                &scope,
                MidiInputEdit {
                    key_mapping: Some(MidiKeyMapping::Constant),
                    ..Default::default()
                },
                window,
                cx
            ));
            assert_eq!(panel.field.as_ref().unwrap().input.read(cx).text(), "0.125");
        });
        owner.update(cx, |owner, cx| {
            assert!(owner.midi_dirty(cx));
            owner.project_command(Command::Save, window, cx);
            assert!(!owner.midi_dirty(cx));
        })
    });
    view.run_until_parked();
    let saved = std::fs::read_to_string(dir.path().join("score.blue")).unwrap();
    assert!(saved.contains("<ampConstant>0.125</ampConstant>"));
}

#[gpui::test]
fn cancelled_or_stale_scale_completion_cannot_modify_the_project(cx: &mut TestAppContext) {
    let (_dir, owner, mut view) = open_score(cx, SINE, true);
    let project = view.update(|window, cx| {
        owner.update(cx, |owner, cx| {
            owner.activate_panel(PanelKey::MidiInput, window, cx);
            let Playback::Project(project) = &owner.playback else {
                panic!("missing current project")
            };
            project.clone()
        })
    });
    view.run_until_parked();

    view.update(|window, cx| {
        let player = owner.read(cx).player.clone();
        let midi = cx.new(|cx| Midi::new(project.clone(), owner.downgrade(), player, window, cx));
        let original = snapshot(&project, cx);
        let scope = midi.read(cx).scope(window, cx).unwrap();
        midi.update(cx, |midi, cx| {
            midi.pick = Some((1, scope.clone()));
            midi.finish_scale(1, &scope, Ok(None), window, cx);
        });
        assert_eq!(snapshot(&project, cx), original);

        midi.update(cx, |midi, cx| {
            midi.pick = Some((3, scope.clone()));
            midi.presentation_changed(None, cx);
            midi.presentation_changed(Some(scope.host), cx);
            let scala = scale::parse("Stale\n1\n2\n").unwrap();
            midi.finish_scale(3, &scope, Ok(Some(scala)), window, cx);
        });
        assert_eq!(snapshot(&project, cx), original);
        let document = project.read(cx).history().unwrap().document();
        let key_mapping = if original.key_mapping == MidiKeyMapping::Constant {
            MidiKeyMapping::Midi
        } else {
            MidiKeyMapping::Constant
        };
        let patch = document.midi_input_patch(MidiInputEdit {
            key_mapping: Some(key_mapping),
            ..Default::default()
        });
        owner.update(cx, |owner, cx| {
            owner.project_command(ProjectOperation::MidiInput(patch).into(), window, cx)
        });
        assert_eq!(snapshot(&project, cx).key_mapping, key_mapping);
        midi.update(cx, |midi, cx| {
            midi.pick = Some((2, scope.clone()));
            let scala = scale::parse("Custom\n1\n2\n").unwrap();
            midi.finish_scale(2, &scope, Ok(Some(scala)), window, cx);
        });
        assert_eq!(snapshot(&project, cx).scale, original.scale);
    });
}

#[gpui::test]
fn mapping_and_keyboard_share_live_routing_without_project_edits(cx: &mut TestAppContext) {
    use crate::engine::input::routing::Mode;

    let (_dir, owner, mut view) = open_score(cx, SINE, true);
    let project = view.update(|window, cx| {
        window.activate_window();
        owner.update(cx, |owner, cx| {
            owner.activate_panel(PanelKey::MidiInput, window, cx);
            owner.script_project().unwrap()
        })
    });
    view.run_until_parked();
    for (id, label) in [
        ("midi-input-key-mapping", "Key Mapping"),
        ("midi-input-velocity-mapping", "Velocity Mapping"),
    ] {
        let field = view.debug_bounds(id).unwrap();
        let button = view.update(|window, _| {
            gpui::base::test_support::snapshots(window)
                .into_iter()
                .find(|node| node.role() == Some(gpui::Role::Button) && node.label() == Some(label))
                .unwrap()
                .bounds()
        });
        assert!(
            (button.right() - field.right()).abs() <= gpui::px(2.),
            "{label} {button:?} {field:?}"
        );
    }
    let mode = |cx: &App| project.read(cx).midi_routing.mode();
    assert_eq!(view.read(mode), Mode::Focused);
    click(&mut view, "midi-input-routing");
    click(&mut view, "midi-input-route-direct");
    assert_eq!(view.read(mode), Mode::Direct);
    view.dispatch_action(crate::ShowVirtualKeyboard);
    view.run_until_parked();
    assert!(view.debug_bounds("virtual-keyboard-channel").is_some());
    click(&mut view, "virtual-keyboard-routing");
    click(&mut view, "keyboard-route-focused");
    assert_eq!(view.read(mode), Mode::Focused);
    assert!(!view.read(|cx| project.read(cx).history().unwrap().dirty()));
}
