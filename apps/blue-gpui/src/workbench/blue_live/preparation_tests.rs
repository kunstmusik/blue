//! Triggers prepare off the UI thread and publish only while still current.
use super::{BlueLive, prepare::Purpose};
use crate::{
    engine::input::{Performer, Port},
    project::{Command, ProjectEditor},
    test_support::{init, open},
    workbench::{Input, PanelKey, Playback, Workbench},
};
use blue_data::project::{BlueLiveEdit, BlueLiveTrigger, ProjectDocument, ProjectOperation};
use gpui_kit::{self as gpui, Entity, Modifiers, TestAppContext, VisualTestContext, px, size};
use std::time::Duration;

const PROJECT: &str = include_str!("../../../../../rust/fixtures/scheduled-piano-roll.blue");

fn cell(id: &str, sound: &str) -> String {
    format!(r#"<liveObject uniqueId="{id}"><enabled>true</enabled>{sound}</liveObject>"#)
}

fn pattern() -> String {
    r#"<soundObject type="blue.soundObject.GenericScore"><name>Plain</name><score>i1 0 1 440 0.1</score></soundObject>"#.into()
}

fn script() -> String {
    r#"<soundObject type="blue.soundObject.JavaScriptObject"><name>Script</name><timeBehavior>2</timeBehavior><javaScriptCode>score = "i1 0 1 550 0.1";</javaScriptCode></soundObject>"#.into()
}

struct Fixture {
    _dir: tempfile::TempDir,
    shell: Entity<Workbench>,
    view: VisualTestContext,
    live: Entity<BlueLive>,
    project: Entity<ProjectEditor>,
    port: Port,
    _worker: Performer,
}

fn fixture(cx: &mut TestAppContext, cells: &[String], javascript: bool) -> Fixture {
    fixture_with(cx, cells, javascript, "")
}

/// Also places objects in the Score, where On Load scripts live.
fn fixture_with(
    cx: &mut TestAppContext,
    cells: &[String],
    javascript: bool,
    score_objects: &str,
) -> Fixture {
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("live.blue");
    let project = PROJECT.replacen("</soundLayer>", &format!("{score_objects}</soundLayer>"), 1);
    let xml = project.replace(
        "</blueData>",
        &format!(
            r#"<liveData><tempo>60</tempo><repeat>4</repeat><liveObjectBins columns="1" rows="{}"><bin>{}</bin></liveObjectBins></liveData></blueData>"#,
            cells.len(),
            cells.concat()
        ),
    );
    std::fs::write(&path, xml).unwrap();
    let editor = ProjectEditor::with_runtime(path, true, None, None);
    let editor = if javascript {
        editor.with_javascript()
    } else {
        editor
    };
    let (shell, mut view) = open(cx, Input::from(editor));
    view.simulate_resize(size(px(1300.), px(920.)));
    let (live, project) = view.update(|window, cx| {
        window.activate_window();
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            let Playback::Project(project) = &shell.playback else {
                panic!()
            };
            (shell.blue_live.clone().unwrap(), project.clone())
        })
    });
    view.run_until_parked();
    let port = view.update(|_, cx| Port::for_document(document(&project, cx)));
    let worker = Performer::new(port.clone());
    let mut fixture = Fixture {
        _dir: dir,
        shell,
        view,
        live,
        project,
        port,
        _worker: worker,
    };
    fixture.power(true);
    fixture
}

fn document<'a>(project: &Entity<ProjectEditor>, cx: &'a gpui::App) -> &'a ProjectDocument {
    project.read(cx).history().unwrap().document()
}

impl Fixture {
    fn power(&mut self, on: bool) {
        let port = on.then(|| self.port.clone());
        self.view.update(|_, cx| {
            let player = self.shell.read(cx).player.clone();
            player.update(cx, |player, cx| {
                player.set_test_input_port(port);
                cx.notify();
            })
        });
        self.view.run_until_parked();
    }

    /// Run `then` in the same UI turn as the trigger, before any worker.
    fn trigger_and(&mut self, then: impl FnOnce(&mut Self)) {
        self.trigger();
        then(self);
        self.view.run_until_parked();
    }

    fn trigger(&mut self) {
        self.view.update(|window, cx| {
            self.live.update(cx, |live, cx| {
                live.trigger(BlueLiveTrigger::Enabled, window, cx)
            })
        });
    }

    fn repeat(&mut self) {
        self.view.update(|window, cx| {
            self.live
                .update(cx, |live, cx| live.toggle_repeat(window, cx))
        });
    }

    fn command(&mut self, edit: BlueLiveEdit) {
        self.view.update(|window, cx| {
            let patch = document(&self.project, cx).blue_live_patch(edit);
            self.shell.update(cx, |shell, cx| {
                assert!(shell.apply_project_command(
                    Command::from(ProjectOperation::BlueLive(patch)),
                    window,
                    cx
                ));
            });
        });
    }

    fn submitted(&mut self) -> usize {
        self.port.queued_notes().len()
    }

    fn notice(&mut self) -> Option<String> {
        self.view.update(|_, cx| self.live.read(cx).notice.clone())
    }

    fn saved_repeat(&mut self) -> bool {
        self.view.update(|_, cx| {
            document(&self.project, cx)
                .blue_live()
                .unwrap()
                .repeat_enabled
        })
    }

    fn repeat_active(&mut self) -> bool {
        self.view.update(|_, cx| self.live.read(cx).repeat_active())
    }

    fn snapshots(&mut self) -> usize {
        self.view
            .update(|_, cx| self.live.read(cx).preparer.snapshots)
    }

    /// The p-fields of every note of the newest batch.
    fn newest(&mut self) -> Vec<String> {
        let batch = self.port.queued_notes().pop().expect("a queued batch");
        batch
            .iter()
            .map(|note| format!("{:?}", note.pfields))
            .collect()
    }

    fn beat(&mut self) {
        self.view.executor().advance_clock(Duration::from_secs(4));
        self.view.run_until_parked();
    }
}

fn park_launcher(
    f: &mut Fixture,
) -> (
    Entity<crate::engine::Player>,
    std::sync::mpsc::Receiver<crate::engine::TestJob>,
) {
    // Use the launcher's real lease instead of the fixture's standalone port.
    let (player, jobs) = f.view.update(|_, cx| {
        let player = f.shell.read(cx).player.clone();
        let doc = document(&f.project, cx).clone();
        let (jobs, _) = player.update(cx, |player, cx| {
            player.set_test_input_port(None);
            cx.notify();
            player.install_test_clips_launcher(&doc, false, false, 48_000., 64, vec![1])
        });
        (player, jobs)
    });
    f.view.run_until_parked();
    (player, jobs)
}

fn click(view: &mut VisualTestContext, id: &'static str) {
    let at = view.debug_bounds(id).unwrap().center();
    view.simulate_click(at, Modifiers::default());
    view.run_until_parked();
}

fn focused_pattern_draft(
    cx: &mut TestAppContext,
) -> (Fixture, std::sync::mpsc::Receiver<crate::engine::TestJob>) {
    let pulse = r#"<soundObject type="blue.soundObject.PatternObject">
        <name>Pulse</name><subjectiveDuration>4</subjectiveDuration><timeBehavior>2</timeBehavior>
        <patterns><pattern><patternName>Click</patternName><patternScore>i1 0 0.125 550 0.12</patternScore>
        <values>0000000000001010</values></pattern></patterns></soundObject>"#;
    let mut f = fixture(cx, &[cell("one", pulse)], false);
    let (_, jobs) = park_launcher(&mut f);
    click(&mut f.view, "blue-live-cell-0-0");
    f.view.simulate_keystrokes("enter");
    f.view.run_until_parked();
    click(&mut f.view, "pattern-row-score");
    f.view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    f.view.simulate_input("i1 0 0.125 880 0.12");
    f.view.run_until_parked();

    assert!(cx.read(|cx| f.shell.read(cx).pattern_draft(cx)));
    (f, jobs)
}

#[gpui::test]
fn stop_cancels_deferred_live_pattern_trigger_on_the_same_parked_lease(cx: &mut TestAppContext) {
    let (mut f, _jobs) = focused_pattern_draft(cx);
    let (port, revision) = f.view.update(|window, cx| {
        let port = f.live.read(cx).input(cx).unwrap().1;
        let revision = document(&f.project, cx).revision();
        f.live.update(cx, |live, cx| {
            live.trigger(BlueLiveTrigger::Selected("one".into()), window, cx);
            assert!(live.preparing());
        });
        // Stop before the deferred callback can settle the focused row.
        f.shell.update(cx, |shell, cx| shell.stop_transport(cx));
        assert!(!f.live.read(cx).preparing());
        (port, revision)
    });
    f.view.run_until_parked();
    f.view.update(|_, cx| {
        assert!(port.same_run(&f.live.read(cx).input(cx).unwrap().1));
        assert_eq!(f.live.read(cx).preparer.started, 0);
        assert!(port.queued_notes().is_empty());
        assert_eq!(document(&f.project, cx).revision(), revision);
        assert!(f.shell.read(cx).pattern_draft(cx));
    });
}

#[gpui::test]
fn trigger_returns_at_once_and_replaces_what_is_still_pending(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &[cell("a", &pattern())], false);
    f.trigger_and(|f| {
        f.trigger();
        f.trigger();
        assert_eq!(f.submitted(), 0);
        f.view.update(|_, cx| {
            assert_eq!(f.live.read(cx).preparer.pending(), 2);
        });
    });
    assert_eq!(f.submitted(), 1);
    f.view.update(|_, cx| {
        let preparer = &f.live.read(cx).preparer;
        // The first ran and was dropped, the second never started.
        assert_eq!((preparer.started, preparer.pending()), (2, 0));
    });
}

#[gpui::test]
fn refused_audition_yield_clears_wait_and_keeps_focused_live_pattern_draft(
    cx: &mut TestAppContext,
) {
    let (mut f, _jobs) = focused_pattern_draft(cx);
    let player = cx.read(|cx| f.shell.read(cx).player.clone());
    let (port, revision, (token, _reply)) = f.view.update(|_, cx| {
        assert!(f.shell.read(cx).pattern_draft(cx));
        let port = f.live.read(cx).input(cx).unwrap().1;
        let fence = f.shell.read(cx).audition_yield_fence(cx).unwrap();
        let request = player.update(cx, |player, _| {
            player.request_audition_yield(fence).unwrap()
        });
        (port, document(&f.project, cx).revision(), request)
    });
    click(&mut f.view, "blue-live-trigger-selected");
    assert_eq!(f.notice().as_deref(), Some(super::prepare::AUDITION_WAIT));
    f.view.update(|_, cx| {
        player.update(cx, |player, cx| {
            assert!(player.finish_audition_yield(&token, false));
            cx.notify();
        });
    });
    f.view.run_until_parked();
    assert_eq!(f.notice(), None);
    f.view.update(|_, cx| {
        assert!(port.same_run(&f.live.read(cx).input(cx).unwrap().1));
        assert!(port.queued_notes().is_empty());
        assert_eq!(document(&f.project, cx).revision(), revision);
        assert!(f.shell.read(cx).pattern_draft(cx));
    });
}

#[gpui::test]
fn blue_live_preparation_and_audition_yield_exclude_each_other(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &[cell("a", &pattern())], false);
    let (player, _jobs) = park_launcher(&mut f);
    let fence = f
        .view
        .update(|_, cx| f.shell.read(cx).audition_yield_fence(cx).unwrap());
    f.trigger();
    let (token, _reply) = f.view.update(|_, cx| {
        assert!(f.live.read(cx).preparing());
        assert_eq!(player.read(cx).audition_yield_fence(), Some(fence));
        assert!(f.shell.read(cx).audition_yield_fence(cx).is_none());
        f.live.update(cx, |live, cx| live.discard_all(cx));
        assert_eq!(f.shell.read(cx).audition_yield_fence(cx), Some(fence));
        player.update(cx, |player, _| {
            player.request_audition_yield(fence).unwrap()
        })
    });
    f.trigger();
    f.repeat();
    // Simulate the panel observing loss of the port before the worker reply.
    // Repeat must not fall back to editing the project preference.
    f.view.update(|window, cx| {
        let revision = document(&f.project, cx).revision();
        f.live.update(cx, |live, cx| {
            let port = live.port.take().unwrap();
            live.toggle_repeat(window, cx);
            live.port = Some(port);
        });
        assert_eq!(document(&f.project, cx).revision(), revision);
    });
    f.view.run_until_parked();
    assert!(!f.repeat_active());
    assert!(!f.saved_repeat());
    f.view.update(|_, cx| {
        assert_eq!(f.live.read(cx).preparer.started, 1);
        assert!(
            player
                .read(cx)
                .input_run()
                .unwrap()
                .queued_notes()
                .is_empty()
        );
        assert_eq!(
            f.live.read(cx).notice.as_deref(),
            Some(super::prepare::AUDITION_WAIT)
        );
        player.update(cx, |player, cx| {
            assert!(player.finish_audition_yield(&token, false));
            cx.notify();
        });
    });
    f.view.run_until_parked();
    assert_eq!(f.notice(), None);
    f.trigger_and(|_| {});
    f.view.update(|_, cx| {
        assert_eq!(player.read(cx).input_run().unwrap().queued_notes().len(), 1);
    });
}

#[gpui::test]
fn stop_panic_power_off_and_edits_discard_a_pending_batch(cx: &mut TestAppContext) {
    type Interrupt = fn(&mut Fixture);
    let interrupts: [(&str, Interrupt); 5] = [
        ("stop", |f| {
            f.view
                .update(|_, cx| f.shell.update(cx, |shell, cx| shell.stop_transport(cx)));
            // A stopped test port stands in for Project Audio, which stays on.
            f.view.update(|_, cx| {
                let player = f.shell.read(cx).player.clone();
                player.update(cx, |player, _| {
                    player.set_test_input_port(Some(f.port.clone()))
                })
            });
        }),
        ("panic", |f| {
            let port = f.port.lease().unwrap();
            port.all_notes_off();
        }),
        ("power off", |f| {
            f.view.update(|_, cx| {
                let player = f.shell.read(cx).player.clone();
                player.update(cx, |player, cx| {
                    player.set_test_input_port(None);
                    cx.notify();
                })
            });
        }),
        ("cell edit", |f| {
            f.command(BlueLiveEdit::SetScoreText {
                id: "a".into(),
                text: "i1 0 1 660 0.1".into(),
            })
        }),
        ("escape", |f| {
            f.view.update(|window, cx| {
                let focus = f.live.read(cx).focus.clone();
                focus.focus(window, cx);
            });
            f.view.simulate_keystrokes("escape");
        }),
    ];
    let mut f = fixture(cx, &[cell("a", &pattern())], false);
    for (name, interrupt) in interrupts {
        f.port = f
            .view
            .update(|_, cx| Port::for_document(document(&f.project, cx)));
        f._worker = Performer::new(f.port.clone());
        f.power(true);
        f.view
            .update(|_, cx| f.live.update(cx, |live, _| live.notice = None));
        f.trigger_and(interrupt);
        assert_eq!(f.submitted(), 0, "{name}");
        let notice = (name == "cell edit")
            .then(|| "The project changed before the trigger could complete.".to_owned());
        assert_eq!(f.notice(), notice, "{name}");
    }
}

#[gpui::test]
fn cells_with_scripts_ask_first_and_go_on_after_allow(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &[cell("a", &pattern()), cell("b", &script())], false);
    f.trigger_and(|_| {});
    assert_eq!((f.submitted(), f.notice()), (0, None));
    let allow = f.view.debug_bounds("scripts-once").unwrap().center();
    f.view.simulate_click(allow, Modifiers::default());
    f.view.run_until_parked();
    assert_eq!(f.submitted(), 1);
    assert_eq!(f.port.queued_notes()[0].len(), 2);
}

#[gpui::test]
fn a_permission_dialog_taking_focus_does_not_end_repeat(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &[cell("b", &script())], true);
    f.repeat();
    f.view.run_until_parked();
    assert!(f.repeat_active());
    f.view.update(|_, cx| {
        f.project.update(cx, |project, cx| {
            project.withdraw(blue_data::project::ScriptKind::JavaScript);
            cx.notify();
        })
    });
    f.trigger_and(|_| {});
    assert!(f.view.debug_bounds("scripts-once").is_some());
    assert!(f.repeat_active(), "the question");
    f.view.simulate_keystrokes("escape");
    f.view.run_until_parked();
    assert!(f.repeat_active(), "its answer");

    // The message about a missing helper is in the window too.
    f.view.update(|window, cx| {
        cx.set_global(crate::script_permission::TestRuntime(Err("No helper.")));
        let needs = |_: &_| {
            crate::script_permission::only(blue_data::project::ScriptKind::Java, "a script")
        };
        f.live.update(cx, |live, cx| live.focus.focus(window, cx));
        crate::script_permission::permit(&f.project, needs, window, cx, |_, _| {});
    });
    f.view.run_until_parked();
    assert!(f.view.debug_bounds("scripts-settings").is_some());
    assert!(f.repeat_active(), "the missing helper");
}

#[gpui::test]
fn repeat_saves_after_its_first_batch_and_reports_a_late_beat(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &[cell("a", &pattern())], false);
    f.repeat();
    assert!(!f.saved_repeat());
    f.view.run_until_parked();
    assert!(f.saved_repeat());
    assert!(f.repeat_active());
    assert_eq!(f.submitted(), 0);
    f.beat();
    assert_eq!((f.submitted(), f.notice()), (1, None));
    f.beat();
    assert_eq!((f.submitted(), f.notice()), (2, None));

    // Two beats in one turn: the second batch cannot be ready.
    f.view.update(|window, cx| {
        f.live.update(cx, |live, cx| {
            let (id, port) = (live.repeats, live.port.clone().unwrap());
            assert!(live.repeat_tick(id, &port, window, cx));
            let started = live.preparer.started;
            assert!(live.repeat_tick(id, &port, window, cx));
            assert_eq!(live.preparer.started, started);
        })
    });
    assert_eq!(f.submitted(), 3);
    assert!(f.notice().unwrap().contains("skipped a beat"));
    f.view.run_until_parked();
    // The late batch waits for the next beat.
    assert_eq!(f.submitted(), 3);
    let snapshots = f.snapshots();
    f.beat();
    assert_eq!((f.submitted(), f.notice()), (4, None));
    f.beat();
    assert_eq!((f.submitted(), f.snapshots()), (5, snapshots));

    // Off and on again, with no settling between.
    f.repeat();
    assert!(!f.repeat_active() && !f.saved_repeat());
    f.repeat();
    f.view.run_until_parked();
    assert!(f.repeat_active() && f.saved_repeat());
}

#[gpui::test]
fn repeat_that_cannot_prepare_saves_nothing(cx: &mut TestAppContext) {
    let mut refused = fixture(cx, &[cell("b", &script())], false);
    refused.repeat();
    refused.view.run_until_parked();
    refused.view.simulate_keystrokes("escape");
    refused.view.run_until_parked();
    assert!(!refused.saved_repeat() && !refused.repeat_active());

    // A beat has nobody to ask: it reports the refusal.
    let mut withdrawn = fixture(cx, &[cell("b", &script())], true);
    withdrawn.repeat();
    withdrawn.view.run_until_parked();
    assert!(withdrawn.repeat_active());
    withdrawn.view.update(|_, cx| {
        withdrawn.project.update(cx, |project, cx| {
            project.withdraw(blue_data::project::ScriptKind::JavaScript);
            cx.notify();
        })
    });
    withdrawn.beat();
    withdrawn.beat();
    withdrawn.view.run_until_parked();
    withdrawn.view.update(|window, cx| {
        assert!(!gpui_kit::component::WindowExt::has_active_dialog(
            window, cx
        ))
    });
    assert!(
        withdrawn.notice().unwrap().contains("needs JavaScript"),
        "{:?}",
        withdrawn.notice()
    );

    let mut stopped = fixture(cx, &[cell("a", &pattern())], false);
    stopped.repeat();
    stopped
        .view
        .update(|_, cx| stopped.live.update(cx, |live, cx| live.discard_all(cx)));
    stopped.view.run_until_parked();
    assert!(!stopped.saved_repeat());
    stopped.beat();
    assert_eq!(stopped.submitted(), 0);
}

#[test]
fn dropping_the_preparer_cancels_its_scripts() {
    let (preparer, cancelled) = super::prepare::Preparer::with_running(Purpose::Trigger);
    assert!(!cancelled.load(std::sync::atomic::Ordering::Acquire));
    drop(preparer);
    assert!(cancelled.load(std::sync::atomic::Ordering::Acquire));
}

#[gpui::test]
fn a_pending_manual_trigger_survives_the_repeat_preference_edit(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &[cell("a", &pattern())], false);
    // It waits behind the first repeat batch, which saves the preference.
    f.repeat();
    f.trigger();
    f.view.run_until_parked();
    assert!(f.saved_repeat() && f.repeat_active());
    assert_eq!((f.submitted(), f.notice()), (1, None));

    // And while one is running as Repeat is turned off.
    f.trigger_and(|f| f.repeat());
    assert!(!f.saved_repeat());
    assert_eq!((f.submitted(), f.notice()), (2, None));
}

const ON_LOAD: &str = r#"<soundObject type="blue.soundObject.JavaScriptObject" onLoadProcessable="true"><name>Load</name><javaScriptCode>var loads = (typeof loads === 'number' ? loads : 0) + 1; var beat = 0;</javaScriptCode></soundObject>"#;
const COUNTER: &str = r#"<soundObject type="blue.soundObject.JavaScriptObject"><name>Count</name><timeBehavior>2</timeBehavior><javaScriptCode>beat += 1; score = 'i1 0 1 ' + loads + ' ' + beat;</javaScriptCode></soundObject>"#;

#[gpui::test]
fn one_script_session_serves_a_powered_run(cx: &mut TestAppContext) {
    let random = r#"<soundObject type="blue.soundObject.GenericScore"><name>Random</name><score>i1 0 1 0 0.1</score><noteProcessorChain><noteProcessor type="blue.noteProcessor.RandomAddProcessor"><pfield>4</pfield><min>0</min><max>100</max><seedUsed>false</seedUsed><seed>1</seed></noteProcessor></noteProcessorChain></soundObject>"#;
    let mut f = fixture_with(cx, &[cell("a", COUNTER), cell("b", random)], true, ON_LOAD);
    let mut drawn = Vec::new();
    let expect = |f: &mut Fixture, beat: u32| {
        let notes = f.newest();
        assert!(
            notes[0].starts_with(&format!("[Number(1.0), Number({beat}.0)")),
            "{notes:?} {:?}",
            f.notice()
        );
        notes[1].clone()
    };
    f.trigger_and(|_| {});
    drawn.push(expect(&mut f, 1));
    f.repeat();
    f.view.run_until_parked();
    // The batch armed before the first beat is already the second.
    for beat in 2..=4 {
        f.beat();
        drawn.push(expect(&mut f, beat));
    }
    drawn.sort();
    drawn.dedup();
    assert_eq!(drawn.len(), 4, "Each batch draws a fresh seed");

    f.repeat();
    f.power(false);
    f.power(true);
    f.trigger_and(|_| {});
    expect(&mut f, 1);
}

#[gpui::test]
fn arming_repeat_keeps_notes_already_waiting_for_the_engine(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &[cell("a", &pattern())], false);
    f.trigger_and(|_| {});
    assert_eq!(f.submitted(), 1);
    // Published but not yet taken by the engine worker.
    f.repeat();
    f.view.run_until_parked();
    assert!(f.saved_repeat() && f.repeat_active());
    assert_eq!(f.submitted(), 1);
    f.repeat();
    assert_eq!(f.submitted(), 1);
    // Any other input edit still starts a new lease.
    f.command(BlueLiveEdit::SetScoreText {
        id: "a".into(),
        text: "i1 0 1 660 0.1".into(),
    });
    assert_eq!(f.submitted(), 0);
}

#[gpui::test]
fn a_replaced_trigger_lets_its_script_finish_and_keeps_the_session(cx: &mut TestAppContext) {
    // Still running when the second trigger replaces it.
    let slow = r#"<soundObject type="blue.soundObject.JavaScriptObject"><name>Slow</name><timeBehavior>2</timeBehavior><javaScriptCode>beat += 1; var end = Date.now() + 400; while (Date.now() - end &lt; 0) {} score = 'i1 0 1 ' + loads + ' ' + beat;</javaScriptCode></soundObject>"#;
    let mut f = fixture_with(cx, &[cell("a", slow)], true, ON_LOAD);
    f.trigger_and(|f| {
        std::thread::sleep(Duration::from_millis(150));
        f.trigger();
    });
    assert_eq!((f.submitted(), f.notice()), (1, None));
    assert!(
        f.newest()[0].starts_with("[Number(1.0), Number(2.0)"),
        "{:?}",
        f.newest()
    );
}

#[gpui::test]
fn an_edit_that_stops_project_audio_reports_the_lost_trigger(cx: &mut TestAppContext) {
    let mut f = fixture(cx, &[cell("a", &pattern())], false);
    f.trigger_and(|f| {
        f.view.update(|window, cx| {
            let patch = document(&f.project, cx).blue_live_patch(BlueLiveEdit::SetScoreText {
                id: "a".into(),
                text: "i1 0 1 660 0.1".into(),
            });
            f.shell.update(cx, |shell, cx| {
                shell.apply_project_command(
                    Command::from(ProjectOperation::BlueLive(patch)),
                    window,
                    cx,
                );
                shell.player.update(cx, |player, cx| {
                    player.set_test_input_port(None);
                    cx.notify();
                });
            });
        });
    });
    assert_eq!(f.submitted(), 0);
    assert_eq!(
        f.notice().as_deref(),
        Some("The project changed before the trigger could complete.")
    );
}

#[gpui::test]
fn revoking_clojure_libraries_stops_repeat_and_discards_pending_batches(cx: &mut TestAppContext) {
    let clojure_cell = r#"<soundObject type="blue.clojure.soundObject.ClojureObject"><name>Clj</name><timeBehavior>2</timeBehavior><clojureCode>(str "i1 0 1 440 0.1")</clojureCode></soundObject>"#;
    let deps_xml = r#"<pluginData><blueDataObject bdoType="blue.clojure.project.ClojureProjectData"><clojureLibraryEntry><coordinates>org.clojure/data.json</coordinates><version>2.5.1</version></clojureLibraryEntry></blueDataObject></pluginData></blueData>"#;
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("live-clj.blue");
    let xml = PROJECT.replace(
        "</blueData>",
        &format!(
            r#"<liveData><tempo>60</tempo><repeat>4</repeat><liveObjectBins columns="1" rows="1"><bin>{}</bin></liveObjectBins></liveData>{deps_xml}"#,
            cell("a", clojure_cell)
        ),
    );
    std::fs::write(&path, xml).unwrap();
    let editor = ProjectEditor::with_runtime(path, true, Some(dir.path().join("fake.jar")), None);
    let (shell, mut view) = open(cx, Input::from(editor));
    view.simulate_resize(size(px(1300.), px(920.)));
    let (live, project) = view.update(|window, cx| {
        window.activate_window();
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            let Playback::Project(project) = &shell.playback else {
                panic!()
            };
            (shell.blue_live.clone().unwrap(), project.clone())
        })
    });
    view.run_until_parked();
    let port = view.update(|_, cx| Port::for_document(document(&project, cx)));
    let _worker = Performer::new(port.clone());
    view.update(|_, cx| {
        let player = shell.read(cx).player.clone();
        player.update(cx, |player, cx| {
            player.set_test_input_port(Some(port.clone()));
            cx.notify();
        });
        project.update(cx, |project, cx| {
            let deps = project.document().unwrap().clojure_dependencies().to_vec();
            let fp = blue_host::script_fingerprint(
                &project.document().unwrap().clojure_dependencies_source(),
            );
            project.allow_clojure_libraries(crate::project::Grant::Once, fp, deps);
            cx.notify();
        });
    });
    view.run_until_parked();

    // Queue a running preparation job captured with the pre-revocation stamp.
    let (preparer, cancelled) = super::prepare::Preparer::with_running(Purpose::Beat(1));
    let job_doc = view.read(|cx| document(&project, cx).clone());
    let job_revocations = view.read(|cx| project.read(cx).revocations());
    view.update(|window, cx| {
        live.update(cx, |live, cx| {
            live.preparer = preparer;
            live.revocations = job_revocations;
            live.repeat = Some(super::Repeat {
                id: 1,
                scope: live.scope(window, cx).unwrap(),
                revocations: job_revocations,
                ready: None,
                _task: gpui::Task::ready(()),
            });
            if let Some(running) = &mut live.preparer.running {
                running.job.document = std::sync::Arc::new(job_doc);
                running.job.trigger = BlueLiveTrigger::Enabled;
                running.job.revocations = job_revocations;
            }
        });
    });

    // Revoke Clojure libraries permission: Repeat stops immediately and running job is cancelled.
    view.update(|_, cx| {
        crate::script_permission::revoke(
            &project,
            crate::script_permission::store::PermissionKind::ClojureLibraries,
            cx,
        );
    });
    view.run_until_parked();
    assert!(cancelled.load(std::sync::atomic::Ordering::Acquire));
    assert!(!view.read(|cx| live.read(cx).repeat_active()));
    assert_eq!(
        view.read(|cx| live.read(cx).notice.clone()).as_deref(),
        Some(crate::script_permission::REVOKED)
    );

    // Case 2: Superseded (replaced) running job with revoked permission is
    // cancelled and drops the worker without showing a false REVOKED notice.
    let (mut replaced_preparer, replaced_cancelled) =
        super::prepare::Preparer::with_running(Purpose::Trigger);
    let rev2 = view.read(|cx| project.read(cx).revocations());
    let doc2 = view.read(|cx| document(&project, cx).clone());
    let idle_worker = blue_host::BlueLiveWorker::start().unwrap();
    if let Some(running) = &mut replaced_preparer.running {
        running.replaced = true;
        running.job.document = std::sync::Arc::new(doc2);
        running.job.trigger = BlueLiveTrigger::Enabled;
        running.job.revocations = rev2;
    }
    replaced_preparer.worker = Some((port.clone(), idle_worker));
    view.update(|_, cx| {
        live.update(cx, |live, cx| {
            live.notice = None;
            live.preparer = replaced_preparer;
            live.end_revoked([rev2[0], rev2[1], rev2[2], rev2[3] + 1], cx);
        });
    });
    assert!(replaced_cancelled.load(std::sync::atomic::Ordering::Acquire));
    assert!(view.read(|cx| live.read(cx).preparer.worker.is_none()));
    assert!(view.read(|cx| live.read(cx).notice.is_none()));

    // Case 3: Idle worker (running == None) is reaped immediately on revocation
    // without showing a false REVOKED notice.
    let idle_worker = blue_host::BlueLiveWorker::start().unwrap();
    view.update(|_, cx| {
        live.update(cx, |live, cx| {
            live.notice = None;
            live.preparer = super::prepare::Preparer::default();
            live.preparer.worker = Some((port.clone(), idle_worker));
            live.end_revoked([rev2[0], rev2[1], rev2[2], rev2[3] + 2], cx);
        });
    });
    assert!(view.read(|cx| live.read(cx).preparer.worker.is_none()));
    assert!(view.read(|cx| live.read(cx).notice.is_none()));
}

#[gpui::test]
fn revoking_external_stops_repeat_and_discards_pending_batches(cx: &mut TestAppContext) {
    let ext_cell = r#"<soundObject type="blue.soundObject.External"><name>Ext</name><timeBehavior>2</timeBehavior><commandLine>cat $infile</commandLine><text>i1 0 1 440 0.1</text></soundObject>"#;
    init(cx);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("live-ext.blue");
    let xml = PROJECT.replace(
        "</blueData>",
        &format!(
            r#"<liveData><tempo>60</tempo><repeat>4</repeat><liveObjectBins columns="1" rows="1"><bin>{}</bin></liveObjectBins></liveData></blueData>"#,
            cell("e", ext_cell)
        ),
    );
    std::fs::write(&path, xml).unwrap();
    let editor = ProjectEditor::open(path, true);
    let (shell, mut view) = open(cx, Input::from(editor));
    view.simulate_resize(size(px(1300.), px(920.)));
    let (live, project) = view.update(|window, cx| {
        window.activate_window();
        shell.update(cx, |shell, cx| {
            shell.activate_panel(PanelKey::BlueLive, window, cx);
            let Playback::Project(project) = &shell.playback else {
                panic!()
            };
            (shell.blue_live.clone().unwrap(), project.clone())
        })
    });
    view.run_until_parked();
    let port = view.update(|_, cx| Port::for_document(document(&project, cx)));
    let _worker = Performer::new(port.clone());
    view.update(|_, cx| {
        let player = shell.read(cx).player.clone();
        player.update(cx, |player, cx| {
            player.set_test_input_port(Some(port.clone()));
            cx.notify();
        });
        project.update(cx, |project, cx| {
            project.allow(
                blue_data::project::ScriptKind::External,
                crate::project::Grant::Once,
            );
            cx.notify();
        });
    });
    view.run_until_parked();

    let (preparer, cancelled) = super::prepare::Preparer::with_running(Purpose::Beat(1));
    let job_doc = view.read(|cx| document(&project, cx).clone());
    let job_revocations = view.read(|cx| project.read(cx).revocations());
    view.update(|window, cx| {
        live.update(cx, |live, cx| {
            live.preparer = preparer;
            live.revocations = job_revocations;
            live.repeat = Some(super::Repeat {
                id: 1,
                scope: live.scope(window, cx).unwrap(),
                revocations: job_revocations,
                ready: None,
                _task: gpui::Task::ready(()),
            });
            if let Some(running) = &mut live.preparer.running {
                running.job.document = std::sync::Arc::new(job_doc);
                running.job.trigger = BlueLiveTrigger::Enabled;
                running.job.revocations = job_revocations;
            }
        });
    });

    view.update(|_, cx| {
        crate::script_permission::revoke(&project, blue_data::project::ScriptKind::External, cx);
    });
    view.run_until_parked();
    assert!(cancelled.load(std::sync::atomic::Ordering::Acquire));
    assert!(!view.read(|cx| live.read(cx).repeat_active()));
    assert_eq!(
        view.read(|cx| live.read(cx).notice.clone()).as_deref(),
        Some(crate::script_permission::REVOKED)
    );
}

fn machine_cell(notes: &str) -> String {
    cell(
        "machine",
        &format!(
            r#"<soundObject type="blue.soundObject.Machine"><name>Machine</name>
        <timeBehavior>1</timeBehavior><outputMode>SCORE</outputMode>
        <instrument type="blue.orchestra.BlueSynthBuilder"><name>Unused</name></instrument>
        <scoreGeneration mode="CSOUND_SCORE" languageType="PYTHON"><code>inactive</code>
        <noteText>{notes}</noteText><commandLine/></scoreGeneration><comment/></soundObject>"#
        ),
    )
}

#[gpui::test]
fn literal_machine_triggers_and_repeats_only_on_the_current_port(cx: &mut TestAppContext) {
    let mut f = fixture(
        cx,
        &[cell("a", &pattern()), machine_cell("i1 0 1 660 0.1")],
        false,
    );
    f.trigger_and(|_| {});
    assert_eq!(f.submitted(), 1);
    let batch = f.newest();
    assert_eq!(batch.len(), 2);
    assert!(batch[1].contains("660.0"));
    f.repeat();
    f.view.run_until_parked();
    assert!(f.saved_repeat() && f.repeat_active());
    f.beat();
    assert_eq!(f.submitted(), 2);
    assert_eq!(f.newest(), batch);
    f.power(false);
    let retained = f.submitted();
    f.beat();
    assert!(!f.repeat_active());
    assert_eq!(f.submitted(), retained);
}

#[gpui::test]
fn invalid_machine_rejects_trigger_and_does_not_arm_repeat(cx: &mut TestAppContext) {
    let mut f = fixture(
        cx,
        &[cell("a", &pattern()), machine_cell("i2.25 0 1")],
        false,
    );
    f.trigger_and(|_| {});
    assert!(f.notice().unwrap().contains("Orchestra"));
    f.repeat();
    f.view.run_until_parked();
    assert!(!f.saved_repeat() && !f.repeat_active());
    f.beat();
    assert_eq!(f.submitted(), 0);
}

#[gpui::test]
fn invalid_machine_sibling_prevents_unusable_script_grant_prompt(cx: &mut TestAppContext) {
    let invalid = machine_cell("i1 0 1").replace(">SCORE<", ">AUDIO<");
    let mut f = fixture(cx, &[cell("js", &script()), invalid], false);
    f.trigger_and(|_| {});
    f.view.update(|window, cx| {
        assert!(!gpui_kit::component::WindowExt::has_active_dialog(
            window, cx
        ));
    });
    assert!(f.notice().unwrap().contains("cannot trigger this Machine"));
    assert_eq!(f.submitted(), 0);
}

#[gpui::test]
fn live_audio_blocks_script_prompt_and_repeat_without_silencing_selected_notes(
    cx: &mut TestAppContext,
) {
    let audio = r#"<soundObject type="blue.soundObject.AudioFile"><soundFileName>live.wav</soundFileName></soundObject>"#;
    let mut f = fixture(
        cx,
        &[
            cell("js", &script()),
            cell("audio", audio),
            cell("plain", &pattern()),
        ],
        false,
    );
    if let Some((title, ..)) = f.view.pending_prompt() {
        assert!(title.contains("local audio"));
        f.view.simulate_prompt_answer("Cancel");
        f.view.run_until_parked();
    }
    f.trigger_and(|_| {});
    f.view.update(|window, cx| {
        assert!(!gpui_kit::component::WindowExt::has_active_dialog(
            window, cx
        ));
    });
    assert!(f.notice().unwrap().contains("audio files"));
    f.repeat();
    f.view.run_until_parked();
    f.view.update(|window, cx| {
        assert!(!gpui_kit::component::WindowExt::has_active_dialog(
            window, cx
        ));
    });
    assert!(!f.repeat_active() && !f.saved_repeat());
    f.beat();
    assert_eq!(f.submitted(), 0);
    f.view.update(|window, cx| {
        f.live.update(cx, |live, cx| {
            live.trigger(BlueLiveTrigger::Selected("plain".into()), window, cx)
        })
    });
    f.view.run_until_parked();
    assert_eq!(f.submitted(), 1);
    assert!(f.newest()[0].contains("440.0"));
}

#[gpui::test]
fn revocation_during_refused_audio_batch_retires_the_previous_script_session(
    cx: &mut TestAppContext,
) {
    use blue_data::project::ScriptKind;
    let audio = r#"<soundObject type="blue.soundObject.AudioFile"><soundFileName>live.wav</soundFileName></soundObject>"#;
    let mut f = fixture_with(
        cx,
        &[cell("js", COUNTER), cell("audio", audio)],
        true,
        ON_LOAD,
    );
    if let Some((title, ..)) = f.view.pending_prompt() {
        assert!(title.contains("local audio"));
        f.view.simulate_prompt_answer("Cancel");
        f.view.run_until_parked();
    }
    let selected = |f: &mut Fixture| {
        f.view.update(|window, cx| {
            f.live.update(cx, |live, cx| {
                live.trigger(BlueLiveTrigger::Selected("js".into()), window, cx)
            });
        });
        f.view.run_until_parked();
    };
    selected(&mut f);
    assert_eq!(f.submitted(), 1);
    assert_eq!(f.newest()[0], "[Number(1.0), Number(1.0)]");

    // The enabled batch itself cannot run any script. It must still report
    // the audio refusal, while losing the previous selected cell's session.
    f.trigger_and(|f| {
        f.view.update(|_, cx| {
            assert!(f.live.read(cx).preparer.running.is_some());
            crate::script_permission::revoke(&f.project, ScriptKind::JavaScript, cx);
        });
        assert_eq!(f.notice(), None);
    });
    assert_eq!(f.submitted(), 1);
    assert!(f.notice().unwrap().contains("audio files"));
    f.view.update(|_, cx| {
        assert!(f.live.read(cx).preparer.worker.is_none());
        f.project.update(cx, |project, cx| {
            project.allow(ScriptKind::JavaScript, crate::project::Grant::Once);
            cx.notify();
        });
    });
    selected(&mut f);
    assert_eq!((f.submitted(), f.notice()), (2, None));
    assert_eq!(f.newest()[0], "[Number(1.0), Number(1.0)]");
}
