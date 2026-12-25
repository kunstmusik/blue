use super::{Panel, Scan, Scope, Stamp, device_labels};
use crate::test_support::{SINE, open_score};
use gpui_kit::{self as gpui, AppContext, TestAppContext};

#[test]
fn duplicate_device_names_get_short_scan_local_ordinals() {
    assert_eq!(
        device_labels(["Piano", "Piano", "Piano (1)"].into_iter()),
        ["Piano (2)", "Piano (3)", "Piano (1)"]
    );
    assert_eq!(
        device_labels(["Controller", "Keyboard", "Controller", "Controller"].into_iter()),
        [
            "Controller (1)",
            "Keyboard",
            "Controller (2)",
            "Controller (3)"
        ]
    );
}

#[gpui::test]
fn cancelled_and_superseded_device_scans_cannot_retire_the_current_scan(cx: &mut TestAppContext) {
    let (_dir, owner, mut view) = open_score(cx, SINE, true);
    view.update(|window, cx| {
        let scope = Scope {
            stamp: Stamp {
                document: "current".into(),
                revision: 1,
                prompt: None,
            },
            host: window.window_handle(),
            root: owner.entity_id(),
        };
        let panel = cx.new(|_| Panel::default());
        panel.update(cx, |panel, cx| {
            let mut previous = scope.clone();
            previous.stamp.revision = 0;
            panel.scan = Some(Scan {
                scope: previous.clone(),
                _activation: cx.observe_window_activation(window, |_, _, _| {}),
            });
            panel.scan_id = 1;
            assert!(panel.retire_scan(1, &previous));
            assert!(!panel.retire_scan(1, &previous));

            panel.scan = Some(Scan {
                scope: scope.clone(),
                _activation: cx.observe_window_activation(window, |_, _, _| {}),
            });
            panel.scan_id = 2;
            assert!(!panel.retire_scan(1, &scope));
            assert!(!panel.retire_scan(2, &previous));
            assert_eq!(panel.scan_scope(), Some(&scope));
            assert!(panel.retire_scan(2, &scope));
            assert!(!panel.current_menu(1));
            assert!(panel.current_menu(2));

            let disabled =
                serde_json::from_str(r#"{"coremidi:12":{"name":"Piano","enabled":false}}"#)
                    .unwrap();
            assert!(panel.update_preferences(disabled));
            assert!(!panel.current_menu(2));
            assert!(panel.sources(&scope).is_empty());
            assert!(panel.update_preferences(Default::default()));
            assert!(!panel.current_menu(2));
            assert!(!panel.update_preferences(Default::default()));
        });
    });
}

#[gpui::test]
fn physical_press_survives_mixer_edit_undo_redo_but_not_a_new_lease(cx: &mut TestAppContext) {
    use super::{Session, State};
    use crate::{
        engine::input::{MidiTarget, Performer, Port},
        project::Command,
        workbench::PanelKey,
    };
    use blue_data::project::{MidiInputEdit, MixerEdit, ProjectOperation};
    use std::sync::{Arc, Mutex};

    let xml = include_str!("../../../../../../../rust/fixtures/automation-gain.blue");
    let (_dir, owner, mut view) = open_score(cx, xml, true);
    let port = Port::default();
    let _worker = Performer::new(port.clone());
    let (panel, player) = view.update(|window, cx| {
        window.activate_window();
        owner.update(cx, |owner, cx| {
            owner.activate_panel(PanelKey::MidiInput, window, cx);
            owner.player.update(cx, |player, _| {
                player.set_test_input_port(Some(port.clone()))
            });
            (owner.midi.clone().unwrap(), owner.player.clone())
        })
    });
    view.run_until_parked();
    let (held, edit) = view.update(|window, cx| {
        panel.update(cx, |midi, cx| {
            let scope = midi.scope(window, cx).unwrap();
            let doc = midi.project.read(cx).history().unwrap().document();
            port.bind(doc);
            let lease = port.lease().unwrap();
            let press = lease
                .press_midi(MidiTarget::Number(1), 60, 440., 0.2)
                .unwrap();
            let held = Arc::downgrade(&press);
            let session = Session {
                document: doc.document_id().into(),
                mapping: doc.midi_input().unwrap(),
                port: lease,
                state: Arc::new(Mutex::new(State::Listening)),
                cancelled: Default::default(),
                worker: std::thread::current(),
                voices: Default::default(),
            };
            {
                let mut voices = session.voices.lock().unwrap();
                voices
                    .notes
                    .entry((1, 60))
                    .or_default()
                    .push_back(Some(press));
                voices.count = 1;
            }
            let mut remapped = doc.clone();
            let change = remapped.midi_input_patch(MidiInputEdit {
                amp_constant: Some("0.125".into()),
                ..Default::default()
            });
            remapped
                .submit(ProjectOperation::MidiInput(change))
                .unwrap()
                .unwrap();
            assert!(!session.matches(&remapped, &port.lease().unwrap()));

            let target = doc
                .automation_snapshot()
                .parameters
                .iter()
                .find(|p| p.id == "study-gain")
                .unwrap()
                .owner
                .clone();
            let patch = doc.mixer_patch(MixerEdit::SetChannelLevel {
                target,
                level: -12.,
            });
            midi.bind_session(
                &scope,
                ("Simulated".into(), None),
                session,
                &owner,
                window,
                cx,
            );
            (held, ProjectOperation::Mixer(patch))
        })
    });
    for command in [edit.into(), Command::Undo, Command::Redo] {
        view.update(|window, cx| {
            owner.update(cx, |owner, cx| {
                assert!(owner.apply_project_command(command, window, cx))
            });
            let doc = panel
                .read(cx)
                .project
                .read(cx)
                .history()
                .unwrap()
                .document();
            port.advance_revision(doc);
            player.update(cx, |_, cx| cx.notify());
        });
        view.update(|window, cx| {
            panel.update(cx, |midi, cx| {
                assert!(midi.poll_midi(midi.devices.epoch, window, cx));
                assert!(held.upgrade().unwrap().active());
            });
        });
    }
    view.update(|_, cx| {
        let doc = panel
            .read(cx)
            .project
            .read(cx)
            .history()
            .unwrap()
            .document();
        port.bind(doc);
        player.update(cx, |_, cx| cx.notify());
    });
    assert!(view.read(|cx| panel.read(cx).devices.binding.is_none()));
    assert!(held.upgrade().is_none());
}
