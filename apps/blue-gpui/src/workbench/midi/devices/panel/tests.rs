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
            let other = Session {
                document: doc.document_id().into(),
                mapping: doc.midi_input().unwrap(),
                port: port.lease().unwrap(),
                state: Arc::new(Mutex::new(State::Ended("Disconnected".into()))),
                cancelled: Default::default(),
                worker: std::thread::current(),
                voices: Default::default(),
            };
            let cancelled = other.cancelled.clone();
            midi.bind_session(
                &scope,
                vec![
                    super::Input {
                        device: "Lost".into(),
                        key: None,
                        state: State::Listening,
                        session: other,
                    },
                    super::Input {
                        device: "Simulated".into(),
                        key: None,
                        state: State::Listening,
                        session,
                    },
                ],
                &owner,
                window,
                cx,
            );
            assert!(midi.poll_midi(midi.devices.epoch, window, cx));
            assert!(cancelled.load(std::sync::atomic::Ordering::Acquire));
            assert_eq!(midi.devices.binding.as_ref().unwrap().inputs.len(), 1);
            assert!(midi.devices.notice.as_ref().unwrap().contains("Lost"));
            assert!(held.upgrade().unwrap().active());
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

#[test]
fn startup_matches_selected_ids_even_when_names_repeat_but_never_guesses() {
    use super::{MidiPreferenceKey, startup::matches};
    let preferences = serde_json::from_str(
        r#"{
        "coremidi:1":{"name":"Piano","enabled":true,"startup":true},
        "coremidi:2":{"name":"Piano","enabled":true},
        "coremidi:3":{"name":"Pads","enabled":true,"startup":true},
        "coremidi:4":{"name":"Organ","enabled":false}
    }"#,
    )
    .unwrap();
    let key = MidiPreferenceKey::core_midi;
    let (selected, notices) = matches(
        &preferences,
        &[
            (key(2), "Piano"),
            (key(3), "Pads"),
            (key(1), "Piano"),
            (key(4), "Organ"),
        ],
    );
    assert_eq!(selected, [2, 1]);
    assert!(notices.is_empty());
    let (selected, notices) = matches(
        &preferences,
        &[(key(1), "Piano"), (key(1), "Piano"), (key(3), "Reassigned")],
    );
    assert!(selected.is_empty());
    assert!(notices[0].contains("duplicate"));
    assert!(notices[1].contains("changed names"));
    let (selected, notices) = matches(
        &preferences,
        &[(None, "Piano"), (key(2), "Piano"), (key(3), "Pads")],
    );
    assert_eq!(selected, [2]);
    assert!(notices[0].contains("unavailable"));
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn startup_waits_for_visible_input_and_audio_and_failed_scan_never_retries(
    cx: &mut TestAppContext,
) {
    use crate::{
        engine::input::{Performer, Port},
        settings,
        workbench::PanelKey,
    };
    let (dir, owner, mut view) = open_score(cx, SINE, true);
    let path = dir.path().join("profile.json");
    let mut defaults = serde_json::to_value(settings::Defaults::default()).unwrap();
    defaults["midi"] =
        serde_json::json!({"coremidi:1":{"name":"Piano","enabled":true,"startup":true}});
    std::fs::write(
        &path,
        serde_json::to_vec(&serde_json::json!({"version":1,"defaults":defaults})).unwrap(),
    )
    .unwrap();
    let port = Port::default();
    let _worker = Performer::new(port.clone());
    let (panel, player) = view.update(|window, cx| {
        settings::install_at(path, cx);
        window.activate_window();
        owner.update(cx, |owner, cx| {
            owner.activate_panel(PanelKey::MidiInput, window, cx);
            (owner.midi.clone().unwrap(), owner.player.clone())
        })
    });
    view.run_until_parked();
    view.update(|_, cx| {
        assert!(settings::midi_startup_pending(cx));
        assert_eq!(panel.read(cx).devices.scan_id, 1); // preferences changed after opening
        port.bind(
            panel
                .read(cx)
                .project
                .read(cx)
                .history()
                .unwrap()
                .document(),
        );
        player.update(cx, |player, cx| {
            player.set_test_input_port(Some(port.clone()));
            cx.notify();
        });
    });
    view.run_until_parked();
    view.update(|window, cx| {
        assert!(!settings::midi_startup_pending(cx));
        panel.update(cx, |midi, cx| {
            assert_eq!(midi.devices.scan_id, 2);
            assert!(
                midi.devices
                    .notice
                    .as_deref()
                    .unwrap()
                    .contains("simulated")
            );
            assert!(midi.devices.binding.is_none());
            let scope = midi.scope(window, cx).unwrap();
            let old = port.lease().unwrap();
            port.bind(midi.project.read(cx).history().unwrap().document());
            midi.restore_midi(&scope, midi.devices.scan_id, old, window, cx);
            assert!(
                midi.devices
                    .notice
                    .as_deref()
                    .unwrap()
                    .contains("cancelled")
            );
        });
        player.update(cx, |_, cx| cx.notify());
    });
    view.run_until_parked();
    view.read(|cx| assert_eq!(panel.read(cx).devices.scan_id, 2));
}

#[cfg(all(
    target_os = "macos",
    not(all(target_arch = "aarch64", feature = "physical-midi"))
))]
#[gpui::test]
fn startup_success_stays_in_one_project(cx: &mut TestAppContext) {
    two_projects(cx, false);
}

#[cfg(all(
    target_os = "macos",
    not(all(target_arch = "aarch64", feature = "physical-midi"))
))]
#[gpui::test]
fn focus_change_during_startup_scan_does_not_move_or_retry_the_request(cx: &mut TestAppContext) {
    two_projects(cx, true);
}

#[cfg(all(
    target_os = "macos",
    not(all(target_arch = "aarch64", feature = "physical-midi"))
))]
fn two_projects(cx: &mut TestAppContext, pending: bool) {
    use crate::{
        Input,
        engine::input::{Performer, Port},
        project::ProjectEditor,
        settings,
        test_support::open,
        workbench::PanelKey,
    };
    use std::time::Duration;
    let (dir, first, mut a) = open_score(cx, SINE, true);
    let second_file = dir.path().join("second.blue");
    std::fs::write(&second_file, SINE).unwrap();
    let (second, mut b) = open(cx, Input::from(ProjectEditor::open(second_file, true)));
    let path = dir.path().join("profile.json");
    let mut defaults = serde_json::to_value(settings::Defaults::default()).unwrap();
    defaults["midi"] =
        serde_json::json!({"coremidi:1":{"name":"Piano","enabled":true,"startup":true}});
    std::fs::write(
        &path,
        serde_json::to_vec(&serde_json::json!({"version":1,"defaults":defaults})).unwrap(),
    )
    .unwrap();
    cx.update(|cx| settings::install_at(path, cx));
    cx.run_until_parked();
    let first_port = Port::default();
    let second_port = Port::default();
    let _workers = [
        Performer::new(first_port.clone()),
        Performer::new(second_port.clone()),
    ];
    let panel = a.update(|window, cx| {
        window.activate_window();
        first.update(cx, |owner, cx| {
            owner.activate_panel(PanelKey::MidiInput, window, cx);
            let panel = owner.midi.clone().unwrap();
            panel.update(cx, |midi, cx| {
                first_port.bind(midi.project.read(cx).history().unwrap().document());
                let delay = cx.background_executor().timer(Duration::from_millis(100));
                midi.devices.simulated_scan = Some(cx.background_executor().spawn(async move {
                    if pending {
                        delay.await;
                    }
                    Ok(vec![super::Device::simulated()])
                }));
            });
            owner.player.update(cx, |player, cx| {
                player.set_test_input_port(Some(first_port));
                cx.notify();
            });
            panel
        })
    });
    a.run_until_parked();
    a.read(|cx| {
        let devices = &panel.read(cx).devices;
        assert!(!settings::midi_startup_pending(cx));
        assert_eq!(devices.scan.is_some(), pending);
        assert_eq!(devices.binding.is_some(), !pending);
        if let Some(binding) = &devices.binding {
            assert_eq!(binding.inputs[0].device, "Piano");
            assert_eq!(binding.inputs[0].session.state(), super::State::Listening);
        }
    });
    a.deactivate_window();
    a.run_until_parked();
    let other = b.update(|window, cx| {
        window.activate_window();
        second.update(cx, |owner, cx| {
            owner.activate_panel(PanelKey::MidiInput, window, cx);
            let panel = owner.midi.clone().unwrap();
            second_port.bind(
                panel
                    .read(cx)
                    .project
                    .read(cx)
                    .history()
                    .unwrap()
                    .document(),
            );
            owner.player.update(cx, |player, cx| {
                player.set_test_input_port(Some(second_port));
                cx.notify();
            });
            panel
        })
    });
    cx.executor().advance_clock(Duration::from_millis(200));
    b.run_until_parked();
    a.update(|window, _| window.activate_window());
    a.run_until_parked();
    a.read(|cx| {
        for view in [&panel, &other] {
            let devices = &view.read(cx).devices;
            assert!(devices.binding.is_none());
            assert!(devices.scan.is_none());
            assert!(devices.sources.is_none() || (!pending && view == &panel));
        }
        assert!(other.read(cx).devices.notice.is_none());
    });
}
