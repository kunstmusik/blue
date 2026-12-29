use super::super::{Adapter, Device, Input, Message, device_labels, preference_key, selected};
use super::*;
use crate::{
    engine::input::{Performer, Port, routing::FocusedTarget},
    project::Command,
    test_support::{SINE, open_score},
    workbench::{PanelKey, Playback, Workbench},
};
use blue_data::project::{MidiInputEdit, MixerEdit, ProjectOperation};
use gpui_kit::{self as gpui, TestAppContext, VisualTestContext, Window};
use std::sync::{Mutex, atomic::Ordering, mpsc};

#[test]
fn duplicate_device_names_get_short_scan_local_ordinals() {
    assert_eq!(
        device_labels(["Piano", "Piano", "Piano (1)"].into_iter()),
        ["Piano (2)", "Piano (3)", "Piano (1)"]
    );
}

#[test]
fn select_by_key_and_unchanged_label_without_guessing() {
    let first = Device::simulated();
    let mut second = first.clone();
    second.id = "2".into();
    let key = preference_key(&first).unwrap();
    let devices = [second, first.clone()];
    assert_eq!(selected(&devices, &key, "Piano"), Ok(&first));
    assert!(
        selected(&devices[..1], &key, "Piano")
            .unwrap_err()
            .contains("unavailable")
    );
    assert!(
        selected(&devices, &key, "Other")
            .unwrap_err()
            .contains("changed")
    );
    assert!(
        selected(&[first.clone(), first], &key, "Piano")
            .unwrap_err()
            .contains("Duplicate")
    );
}

const NOTE: Message = Message::NoteOn {
    channel: 1,
    key: 60,
    velocity: 90,
};

struct Idle;
impl Adapter for Idle {
    fn set_generation(&mut self, _: u64) -> Result<(), String> {
        Ok(())
    }
    fn drain(&mut self, _: &mut Vec<Message>) -> Result<(), String> {
        Ok(())
    }
}

fn simulate(cx: &mut App) -> Arc<Mutex<Input>> {
    install_midi(cx);
    let session = Session::spawn(None, |_| Ok(Idle)).unwrap();
    let input = session.input.clone();
    input.lock().unwrap().state = State::Listening;
    service(cx).unwrap().update(cx, |service, _| {
        service.sources.insert(
            preference_key(&Device::simulated()).unwrap(),
            Source {
                name: "Piano".into(),
                state: State::Listening,
                session: Some(session),
            },
        );
    });
    input
}

fn port_for(shell: &Entity<Workbench>, cx: &App) -> Port {
    let Playback::Project(project) = &shell.read(cx).playback else {
        unreachable!()
    };
    Port::for_document(project.read(cx).history().unwrap().document())
}

fn select(shell: &Entity<Workbench>, port: Option<&Port>, window: &Window, cx: &mut App) {
    shell.update(cx, |shell, cx| {
        let Playback::Project(project) = &shell.playback else {
            unreachable!()
        };
        let editor = project.read(cx);
        let doc = editor.history().unwrap().document();
        if let Some(assignment) = doc.instrument_targets().first() {
            editor.midi_routing.focus(FocusedTarget::Orchestra(
                doc.assignment_key(&assignment.id).unwrap(),
            ));
        }
        if let Some(port) = port {
            port.bind(editor.history().unwrap().document());
        }
        shell.player.update(cx, |player, cx| {
            player.set_test_input_port(port.cloned());
            cx.notify();
        });
        shell.select_for_control(window.window_handle(), cx);
    });
}

fn play(input: &Mutex<Input>) -> std::sync::Weak<crate::engine::input::Press> {
    let mut input = input.lock().unwrap();
    let generation = input.generation;
    input.deliver(generation, NOTE).unwrap();
    Arc::downgrade(
        input.voices.notes[&(1, 60)]
            .back()
            .unwrap()
            .as_ref()
            .unwrap(),
    )
}

#[gpui::test]
fn idle_activity_owner_switch_panic_and_retirement_keep_one_source(cx: &mut TestAppContext) {
    let (_first, first, mut view) = open_score(cx, SINE, true);
    let (second, mut other) =
        crate::test_support::open(cx, crate::Input::from(ProjectEditor::untitled()));
    let a = cx.read(|cx| port_for(&first, cx));
    let b = Port::default();
    let (_a, _b) = (Performer::new(a.clone()), Performer::new(b.clone()));
    let input = view.update(|window, cx| {
        let input = simulate(cx);
        select(&first, None, window, cx);
        let idle_generation = input.lock().unwrap().generation;
        input
            .lock()
            .unwrap()
            .deliver(idle_generation, NOTE)
            .unwrap();
        let service = service(cx).unwrap();
        service.update(cx, Service::tick);
        assert!(midi_activity(cx));
        for _ in 0..6 {
            service.update(cx, Service::tick);
        }
        assert!(!midi_activity(cx));
        select(&first, Some(&a), window, cx);
        input
            .lock()
            .unwrap()
            .deliver(idle_generation, NOTE)
            .unwrap();
        assert!(a.queued_notes().is_empty());
        input
    });
    let held = play(&input);
    let prior = input.lock().unwrap().generation;
    view.update(|window, cx| {
        first.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::MidiInput, window, cx);
            shell.activate_panel(PanelKey::Score, window, cx);
            shell.select_for_control(window.window_handle(), cx);
        });
        assert_eq!(prior, input.lock().unwrap().generation);
        assert!(held.upgrade().unwrap().active());
    });
    other.update(|window, cx| select(&second, Some(&b), window, cx));
    assert!(held.upgrade().is_none());
    input.lock().unwrap().deliver(prior, NOTE).unwrap();
    assert!(b.queued_notes().is_empty());
    assert_eq!(a.queued_notes().len(), 1);
    view.update(|window, cx| select(&first, Some(&a), window, cx));
    let held = play(&input);
    let old = input.lock().unwrap().generation;
    a.all_notes_off();
    assert!(!held.upgrade().unwrap().active());
    a.consume_test_panic();
    input.lock().unwrap().deliver(old, NOTE).unwrap();
    view.update(|_, cx| {
        service(cx).unwrap().update(cx, Service::tick);
    });
    assert!(held.upgrade().is_none());
    input.lock().unwrap().deliver(old, NOTE).unwrap();
    assert!(a.queued_notes().is_empty());
    let fresh = play(&input);
    assert!(fresh.upgrade().unwrap().active());
    assert_eq!(a.queued_notes().len(), 1);
    view.update(|_, cx| {
        retire(second.entity_id(), cx);
        assert!(fresh.upgrade().unwrap().active());
        retire(first.entity_id(), cx);
        assert!(fresh.upgrade().is_none());
        assert!(input.lock().unwrap().route.is_none());
        let key = preference_key(&Device::simulated()).unwrap();
        assert_eq!(midi_state(&key, cx), Some(State::Listening));
        service(cx).unwrap().update(cx, Service::apply);
        assert_eq!(midi_state(&key, cx), None);
    });
}

#[gpui::test]
fn physical_press_survives_mixer_edit_undo_redo_but_not_mapping_change(cx: &mut TestAppContext) {
    let xml = include_str!("../../../../../../../rust/fixtures/automation-gain.blue");
    let (_dir, owner, mut view) = open_score(cx, xml, true);
    let port = cx.read(|cx| port_for(&owner, cx));
    let _worker = Performer::new(port.clone());
    let (input, project, edit) = view.update(|window, cx| {
        let input = simulate(cx);
        select(&owner, Some(&port), window, cx);
        let Playback::Project(project) = &owner.read(cx).playback else {
            unreachable!()
        };
        let doc = project.read(cx).history().unwrap().document();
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
        (input, project.clone(), ProjectOperation::Mixer(patch))
    });
    let held = play(&input);
    let initial = input.lock().unwrap().generation;
    for command in [edit.into(), Command::Undo, Command::Redo] {
        view.update(|window, cx| {
            owner.update(cx, |owner, cx| {
                assert!(owner.apply_project_command(command, window, cx))
            });
            port.advance_revision(project.read(cx).history().unwrap().document());
        });
        assert!(held.upgrade().unwrap().active());
        let input = input.lock().unwrap();
        assert_eq!(input.generation, initial);
        assert_eq!(
            input.route.as_ref().unwrap().document.revision(),
            view.read(|cx| project.read(cx).history().unwrap().document().revision())
        );
    }
    let old = input.lock().unwrap().generation;
    view.update(|window, cx| {
        let doc = project.read(cx).history().unwrap().document();
        let patch = doc.midi_input_patch(MidiInputEdit {
            amp_constant: Some("0.125".into()),
            ..Default::default()
        });
        owner.update(cx, |owner, cx| {
            assert!(owner.apply_project_command(
                ProjectOperation::MidiInput(patch).into(),
                window,
                cx
            ))
        });
    });
    assert!(held.upgrade().is_none());
    assert_ne!(input.lock().unwrap().generation, old);
    let held = play(&input);
    view.update(|_, cx| service(cx).unwrap().update(cx, Service::apply));
    assert!(held.upgrade().is_none());
}

#[test]
fn cancelled_open_never_reads_and_waits_for_native_close() {
    let (started, entered) = mpsc::channel();
    let (resume, blocked) = mpsc::channel();
    let session = Session::spawn(None, move |stop| {
        started.send(()).unwrap();
        blocked.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(stop.load(Ordering::Acquire));
        Ok(Idle)
    })
    .unwrap();
    entered.recv_timeout(Duration::from_secs(5)).unwrap();
    let input = session.input.clone();
    let worker = session.stop();
    assert!(!worker.is_finished());
    resume.send(()).unwrap();
    worker.join().unwrap();
    assert!(matches!(input.lock().unwrap().state, State::Ended(_)));
}

#[gpui::test]
fn detached_mapping_activates_its_project_and_focus_loss_keeps_notes(cx: &mut TestAppContext) {
    let (_dir, first, mut view) = open_score(cx, SINE, true);
    let port = cx.read(|cx| port_for(&first, cx));
    let _worker = Performer::new(port.clone());
    let input = view.update(|window, cx| {
        let input = simulate(cx);
        select(&first, Some(&port), window, cx);
        first.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::MidiInput, window, cx);
            let id = shell
                .pane_for(PanelKey::MidiInput, cx)
                .unwrap()
                .entity_id()
                .into();
            shell.float_panels(id, false, window, cx);
        });
        input
    });
    view.run_until_parked();
    let handle = cx.read(|cx| {
        let shell = first.read(cx);
        let id = shell
            .pane_for(PanelKey::MidiInput, cx)
            .unwrap()
            .entity_id()
            .into();
        shell.frames.host(id).unwrap().0
    });
    let mut frame = VisualTestContext::from_window(handle, cx);
    frame.deactivate_window();
    let (second, mut other) =
        crate::test_support::open(cx, crate::Input::from(ProjectEditor::untitled()));
    other.update(|window, cx| select(&second, None, window, cx));
    assert!(input.lock().unwrap().route.is_none());
    frame.update(|window, _| window.activate_window());
    frame.run_until_parked();
    let held = play(&input);
    frame.deactivate_window();
    frame.run_until_parked();
    assert!(held.upgrade().unwrap().active());
    view.update(|window, _| window.remove_window());
    cx.run_until_parked();
    assert!(held.upgrade().is_none());
    assert!(input.lock().unwrap().route.is_none());
}

#[test]
fn a_blocked_read_cannot_deliver_to_a_new_route_and_loss_releases_fresh_voices() {
    struct Delayed {
        ready: mpsc::Sender<u64>,
        resume: mpsc::Receiver<()>,
        generation: u64,
    }
    impl Adapter for Delayed {
        fn set_generation(&mut self, generation: u64) -> Result<(), String> {
            self.generation = generation;
            Ok(())
        }
        fn drain(&mut self, out: &mut Vec<Message>) -> Result<(), String> {
            self.ready.send(self.generation).unwrap();
            self.resume
                .recv_timeout(Duration::from_secs(5))
                .map_err(|_| "Lost")?;
            out.push(NOTE);
            Ok(())
        }
    }

    let mut document = blue_data::project::ProjectDocument::default();
    assert!(document.load_xml(SINE, "Piano", "simulated").ok);
    let port = Port::for_document(&document);
    let _worker = Performer::new(port.clone());
    let routing = crate::engine::input::routing::Routing::default();
    routing.focus(FocusedTarget::Orchestra(
        document
            .assignment_key(&document.instrument_targets()[0].id)
            .unwrap(),
    ));
    let route = Arc::new(Route::new(&document, port.lease().unwrap(), routing).unwrap());
    let (ready, reading) = mpsc::channel();
    let (send, resume) = mpsc::channel();
    let mut session = Session::spawn(None, move |_| {
        Ok(Delayed {
            ready,
            resume,
            generation: 0,
        })
    })
    .unwrap();
    let read = || reading.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(read(), 1);
    session.replace_route(Some(route));
    send.send(()).unwrap();
    assert_eq!(read(), 2);
    assert!(port.queued_notes().is_empty());
    send.send(()).unwrap();
    assert_eq!(read(), 2);
    let held = {
        let input = session.input.lock().unwrap();
        Arc::downgrade(input.voices.notes[&(1, 60)][0].as_ref().unwrap())
    };
    assert!(held.upgrade().unwrap().active());
    drop(send);
    session.worker.take().unwrap().join().unwrap();
    assert_eq!(session.poll(), (State::Ended("Lost".into()), true));
    assert!(held.upgrade().is_none());
}

#[gpui::test]
fn standalone_editor_deactivates_project_input(cx: &mut TestAppContext) {
    let (_dir, first, mut view) = open_score(cx, SINE, true);
    let port = cx.read(|cx| port_for(&first, cx));
    let _worker = Performer::new(port.clone());
    let input = view.update(|window, cx| {
        let input = simulate(cx);
        select(&first, Some(&port), window, cx);
        input
    });
    let held = play(&input);
    let (second, mut editor) = crate::test_support::open(cx, crate::csd_demo());
    editor.update(|window, cx| {
        second.update(cx, |shell, cx| {
            shell.select_for_control(window.window_handle(), cx)
        })
    });
    assert!(held.upgrade().is_none());
    assert!(input.lock().unwrap().route.is_none());
    assert_eq!(input.lock().unwrap().state, State::Listening);
}

#[gpui::test]
fn invalid_constant_rejects_one_attack_without_retiring_the_source(cx: &mut TestAppContext) {
    let (_dir, owner, mut view) = open_score(cx, SINE, true);
    let port = cx.read(|cx| port_for(&owner, cx));
    let _worker = Performer::new(port.clone());
    let input = view.update(|window, cx| {
        let input = simulate(cx);
        select(&owner, Some(&port), window, cx);
        owner.update(cx, |owner, cx| {
            let Playback::Project(project) = &owner.playback else {
                unreachable!()
            };
            let doc = project.read(cx).history().unwrap().document();
            let patch = doc.midi_input_patch(MidiInputEdit {
                velocity_mapping: Some(blue_data::project::MidiVelocityMapping::Constant),
                amp_constant: Some("oops".into()),
                ..Default::default()
            });
            assert!(owner.apply_project_command(
                ProjectOperation::MidiInput(patch).into(),
                window,
                cx
            ));
        });
        input
    });
    {
        let mut input = input.lock().unwrap();
        let epoch = input.generation;
        input.deliver(epoch, NOTE).unwrap();
        assert!(
            matches!(&input.state, State::Rejected(message) if message.contains("MIDI Mapping"))
        );
        assert!(input.voices.notes[&(1, 60)][0].is_none());
        input
            .deliver(
                epoch,
                Message::NoteOff {
                    channel: 1,
                    key: 60,
                },
            )
            .unwrap();
        assert!(input.voices.notes.is_empty());
    }
    view.update(|window, cx| {
        owner.update(cx, |owner, cx| {
            assert!(owner.apply_project_command(Command::Undo, window, cx))
        });
    });
    assert!(play(&input).upgrade().unwrap().active());
    assert_eq!(input.lock().unwrap().state, State::Listening);
}

#[gpui::test]
fn startup_and_retry_obey_committed_choices_and_retiring_workers(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("settings.json");
    let key = preference_key(&Device::simulated()).unwrap();
    let id = serde_json::to_value(&key).unwrap();
    let defaults = settings::Defaults {
        midi: serde_json::from_value(serde_json::json!({
            (id.as_str().unwrap()): {"name":"Piano", "enabled":true, "startup":true}
        }))
        .unwrap(),
        ..Default::default()
    };
    std::fs::write(
        &path,
        serde_json::json!({"version":1, "defaults":defaults}).to_string(),
    )
    .unwrap();

    cx.update(|cx| {
        install_midi(cx);
        let service = service(cx).unwrap();
        assert!(service.read(cx).sources.is_empty());
        settings::install_at(path.clone(), cx);
        service.update(cx, |s, cx| {
            s.apply(cx);
            assert!(s.owner.is_none());
            let initial = s.sources[&key].session.as_ref().unwrap().input.clone();
            s.apply(cx);
            assert!(Arc::ptr_eq(
                &initial,
                &s.sources[&key].session.as_ref().unwrap().input
            ));
            // A failure is sticky. Re-reading preferences is not a retry.
            let mut source = s.sources.remove(&key).unwrap();
            source.session.take().unwrap().stop().join().unwrap();
            source.state = State::Ended("Lost".into());
            s.sources.insert(key.clone(), source);
            s.apply(cx);
            assert!(s.sources[&key].session.is_none());
        });
        let (resume, blocked) = mpsc::channel();
        service.update(cx, |s, _| {
            s.closing.insert(
                key.clone(),
                std::thread::spawn(move || {
                    let _ = blocked.recv_timeout(Duration::from_secs(5));
                }),
            );
        });
        retry_midi(key.clone(), cx);
        assert_eq!(midi_state(&key, cx), Some(State::Connecting));
        assert!(service.read(cx).sources[&key].session.is_none());
        resume.send(()).unwrap();
        service.update(cx, |s, cx| {
            s.closing.remove(&key).unwrap().join().unwrap();
            s.start_pending(cx);
            assert!(s.sources[&key].session.is_some());
        });
        settings::install_at(directory.path().join("disabled.json"), cx);
        retry_midi(key.clone(), cx);
        assert!(service.read(cx).sources.is_empty());
    });
}

#[gpui::test]
fn direct_hardware_follows_renumber_and_fences_pending_attacks_on_undo(cx: &mut TestAppContext) {
    use crate::engine::input::routing::Mode;
    use blue_data::project::ArrangementEdit;
    let xml = include_str!("../../../../../../../rust/fixtures/scheduled-piano-roll.blue");
    let (_dir, owner, mut view) = open_score(cx, xml, true);
    let port = cx.read(|cx| port_for(&owner, cx));
    let _worker = Performer::new(port.clone());
    let (input, project, edit) = view.update(|window, cx| {
        let input = simulate(cx);
        select(&owner, Some(&port), window, cx);
        let Playback::Project(project) = &owner.read(cx).playback else {
            unreachable!()
        };
        let editor = project.read(cx);
        editor.midi_routing.set_mode(Mode::Direct);
        let doc = editor.history().unwrap().document();
        let edit = ArrangementEdit::Renumber {
            target: doc.instrument_targets()[0].id.clone(),
            id: "7".into(),
        };
        (
            input,
            project.clone(),
            ProjectOperation::Arrangement(doc.arrangement_patch(edit)),
        )
    });
    let held = play(&input);
    let lease = port.lease().unwrap();
    let before = input.lock().unwrap().generation;
    let mut apply = |command| {
        view.update(|window, cx| {
            owner.update(cx, |owner, cx| {
                assert!(owner.apply_project_command(command, window, cx))
            });
            port.advance_revision(project.read(cx).history().unwrap().document());
        });
        assert!(lease.ready());
    };
    apply(edit.into());
    assert!(held.upgrade().is_none());
    let moved = {
        let mut input = input.lock().unwrap();
        let moved = input.generation;
        assert_ne!(moved, before);
        for channel in [1, 7] {
            input
                .deliver(
                    moved,
                    Message::NoteOn {
                        channel,
                        key: 61,
                        velocity: 90,
                    },
                )
                .unwrap();
            assert!(input.voices.notes[&(channel, 61)][0].is_none());
        }
        moved
    };
    apply(Command::Undo);
    let mut restored = input.lock().unwrap();
    assert_ne!(restored.generation, moved);
    restored.deliver(moved, NOTE).unwrap();
    assert!(restored.voices.notes.is_empty());
    assert_eq!(port.queued_notes().len(), 1);
    drop(restored);
    assert!(play(&input).upgrade().unwrap().active());
}
