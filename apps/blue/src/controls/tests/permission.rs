use super::*;
use crate::controls::permission::{allowed, set};
use crate::engine::{LauncherStatus, TestJob};
use crate::script_permission::store;
use crate::test_support::open_score_in_app;
use blue_data::project::{
    ArrangementEdit, PianoRollEdit, ProjectDocument, ProjectOperation, ScriptKind,
};
use blue_host::engine::{ClipResultCode, ClipSessionState, ScheduledTransport};
use blue_host::mcp::edit::{Applied, Permission};
use gpui_kit::{Entity, Modifiers, VisualTestContext};
use std::sync::{Arc, Mutex, mpsc::Receiver};
use std::time::{Duration, Instant};

const DENY: &str = "mcp-deny";
const ONCE: &str = "mcp-once";
const ALWAYS: &str = "mcp-until-stop";

/// An MCP server and one active project.
struct Fixture {
    _settings: tempfile::TempDir,
    dir: tempfile::TempDir,
    shell: Entity<Workbench>,
    view: VisualTestContext,
    key: String,
}

fn fixture(cx: &mut TestAppContext, xml: &str) -> Fixture {
    let (_settings, _, _) = prepare(cx);
    enable(Service::Mcp, cx);
    let key = key(cx);
    let (dir, shell, mut view) = open_score_in_app(cx, xml, true);
    activate(&shell, &mut view);
    Fixture {
        _settings,
        dir,
        shell,
        view,
        key,
    }
}

fn activate(shell: &Entity<Workbench>, view: &mut VisualTestContext) {
    view.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.select_for_control(window.window_handle(), cx)
        });
    });
}

impl Fixture {
    fn receipt(&mut self) -> Value {
        let shell = self.shell.clone();
        self.view
            .update(|_, cx| inspect(shell.read(cx), Query::ProjectSummary, cx)["receipt"].clone())
    }

    fn summary(&mut self) -> Value {
        let shell = self.shell.clone();
        self.view
            .update(|_, cx| inspect(shell.read(cx), Query::ProjectSummary, cx))
    }

    fn undo_label(&mut self) -> Option<&'static str> {
        let shell = self.shell.clone();
        self.view.update(|_, cx| {
            let project = shell.read(cx).script_project().unwrap();
            project.read(cx).history().unwrap().undo_label()
        })
    }

    /// Ask for a tool over the current receipt.
    fn send(&mut self, tool: &str, mut arguments: Value) -> TcpStream {
        arguments["expected"] = self.receipt();
        self.send_as(tool, arguments)
    }

    fn send_as(&mut self, tool: &str, arguments: Value) -> TcpStream {
        let params = json!({"name": tool, "arguments": arguments});
        post("tools/call", params, &self.key, &mut self.view.cx)
    }

    fn title(&mut self, title: &str) -> TcpStream {
        self.send(
            "set_project_properties",
            json!({"changes": {"title": title}}),
        )
    }

    fn stop(&mut self) -> TcpStream {
        self.send("transport_stop", json!({}))
    }

    /// Serve the interface until `done`.
    fn pump(&mut self, what: &str, mut done: impl FnMut(&mut VisualTestContext) -> bool) {
        let token = self
            .view
            .update(|_, cx| cx.global::<Services>().monitor.clone().unwrap());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done(&mut self.view) {
            assert!(Instant::now() < deadline, "{what}");
            self.view.cx.update(|cx| assert!(poll(&token, cx)));
            self.view.run_until_parked();
        }
    }

    fn prompted(&mut self) {
        self.pump("no prompt", |view| view.debug_bounds(DENY).is_some());
    }

    fn open(&mut self) -> bool {
        self.view.debug_bounds(DENY).is_some()
    }

    fn click(&mut self, id: &'static str) {
        let at = self.view.debug_bounds(id).unwrap_or_else(|| panic!("{id}"));
        self.view.simulate_click(at.center(), Modifiers::default());
        self.view.run_until_parked();
    }

    fn wait_offline_finished(&mut self) {
        self.pump("the job did not finish", |view| {
            view.executor().advance_clock(Duration::from_millis(75));
            view.run_until_parked();
            view.update(|_, cx| crate::workbench::offline::idle(cx))
        });
    }

    fn dismiss_offline(&mut self) {
        self.wait_offline_finished();
        self.click("offline-dismiss");
        assert!(self.view.debug_bounds("offline-dismiss").is_none());
    }

    fn result(&mut self, stream: TcpStream) -> Value {
        let (status, mut answer) = receive(stream, &mut self.view.cx);
        assert_eq!(status, 200, "{answer}");
        answer["result"]["structuredContent"].take()
    }

    fn code(&mut self, stream: TcpStream) -> String {
        let result = self.result(stream);
        result["code"]
            .as_str()
            .unwrap_or_else(|| panic!("{result}"))
            .to_owned()
    }

    /// Wait until the app holds this many calls, the asking one included.
    fn held(&mut self, count: usize) {
        self.pump("calls did not arrive", |view| {
            view.update(|_, cx| cx.global::<Services>().permissions.held() == count)
        });
    }

    fn pass(&mut self, seconds: u64) {
        self.view
            .executor()
            .advance_clock(Duration::from_secs(seconds));
        self.view.run_until_parked();
    }

    fn allow(&mut self, permission: Permission) {
        self.view.cx.update(|cx| set(permission, true, cx));
    }

    fn asked(&mut self) -> Vec<String> {
        self.view
            .update(|_, cx| cx.global::<Services>().permissions.asked.clone())
    }

    fn player(&mut self) -> Entity<crate::engine::Player> {
        let shell = self.shell.clone();
        self.view.update(|_, cx| shell.read(cx).script_player())
    }

    fn document(&mut self) -> ProjectDocument {
        let shell = self.shell.clone();
        self.view.update(|_, cx| {
            let project = shell.read(cx).script_project().unwrap();
            project.read(cx).history().unwrap().document().clone()
        })
    }

    /// Serve requests until `done`, without letting work that they started
    /// in the background run.
    fn spin(&mut self, what: &str, mut done: impl FnMut(&mut gpui_kit::App) -> bool) {
        let token = self
            .view
            .cx
            .read(|cx| cx.global::<Services>().monitor.clone().unwrap());
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self.view.cx.update(|cx| {
            assert!(poll(&token, cx));
            done(cx)
        }) {
            assert!(Instant::now() < deadline, "{what}");
            std::thread::yield_now();
        }
    }

    /// Ask for Play and stop where the pass is still being prepared.
    fn prepare_play(&mut self) -> TcpStream {
        let player = self.player();
        let call = self.send("transport_play", json!({}));
        self.spin("no preparation", |cx| player.read(cx).preparing());
        call
    }

    /// Whether a pass was ever handed to the engine, which is missing.
    fn started(&mut self) -> bool {
        let player = self.player();
        self.view.run_until_parked();
        self.view
            .update(|_, cx| player.read(cx).active() || player.read(cx).failed)
    }

    fn no_engine(&mut self) {
        let missing = self.dir.path().join("no-engine").display().to_string();
        self.view.update(|_, cx| {
            crate::settings::save_control(|all| all.runtime.engine = missing, cx).unwrap();
        });
    }

    /// Move a note in the window, as a drag does.
    fn move_note(&mut self) {
        let document = self.document();
        let roll = document.piano_roll_targets()[0].id.clone();
        let note = document.piano_roll(&roll).unwrap().notes[1].clone();
        let patch = document.piano_roll_patch(
            roll,
            PianoRollEdit::MoveNote {
                index: 1,
                start: note.start + 1.,
                octave: note.octave,
                scale_degree: note.scale_degree,
            },
        );
        let shell = self.shell.clone();
        self.view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                assert!(shell.script_edit(ProjectOperation::PianoRoll(patch), window, cx));
            });
        });
        self.view.run_until_parked();
    }

    /// Call a tool that must change the project while a pass goes on, and
    /// say whether it warned.
    fn edit_playing(&mut self, tool: &str, arguments: Value) -> bool {
        !self.warning_playing(tool, arguments).is_empty()
    }

    /// `edit_playing` that returns the warning.
    fn warning_playing(&mut self, tool: &str, arguments: Value) -> String {
        let revision = self.receipt()["revision"].as_u64().unwrap();
        let call = self.send(tool, arguments);
        let result = self.result(call);
        assert_eq!(result["changed"], true, "{tool} {result}");
        assert_eq!(result["receipt"]["revision"], revision + 1, "{tool}");
        let player = self.player();
        self.view.update(|_, cx| {
            let player = player.read(cx);
            assert!(player.elapsed().is_some(), "{tool} {}", player.messages());
        });
        let warnings = result["warnings"].as_array().unwrap();
        assert!(
            warnings
                .iter()
                .all(|warning| warning.as_str().unwrap().contains("next Play")),
            "{result}"
        );
        warnings
            .first()
            .map_or_else(String::new, |warning| warning.as_str().unwrap().into())
    }

    fn serve(&mut self, orchestra: bool) {
        let document = self.document();
        let player = self.player();
        self.view.update(|_, cx| {
            player.update(cx, |player, _| {
                player.install_test_schedule(&document, orchestra)
            });
        });
    }

    fn operate(
        &mut self,
        operation: impl FnOnce(&ProjectDocument) -> blue_data::project::ProjectOperation,
    ) {
        let operation = Box::new(operation(&self.document()));
        let shell = self.shell.clone();
        self.view.update(|window, cx| {
            shell.update(cx, |shell, cx| {
                let command = crate::project::Command::Operation(operation, "Test Edit");
                shell.project_command(command, window, cx);
            })
        });
        self.view.run_until_parked();
    }

    fn pending(&mut self) -> usize {
        let player = self.player();
        self.view
            .update(|_, cx| player.read(cx).test_pending_edits())
    }
}

#[gpui::test]
fn orchestra_edits_keep_mixer_gates_working_with_unlinked_channels(cx: &mut TestAppContext) {
    use blue_data::project::{ArrangementEdit, MixerEdit, ProjectOperation};

    // Its one instrument channel has no link, as older projects write it.
    let study = include_str!("../../../../../rust/fixtures/mixer-insert-study.blue");
    for case in ["rename", "add", "disable"] {
        let mut f = fixture(cx, study);
        f.allow(Permission::Edit);
        let document = f.document();
        let player = f.player();
        f.view.update(|_, cx| {
            player.update(cx, |player, _| player.enable_preview_test(&document));
        });
        // Where the pass has the gate of the Bus output.
        let plan = document.to_realtime_engine_plan().unwrap();
        let bindings = plan.playback.mixer_gate_bindings.unwrap();
        let bus = bindings
            .gates
            .iter()
            .find(|gate| gate.locator.route == "output" && gate.locator.channel_kind == "sub")
            .unwrap()
            .ordinal;
        match case {
            "disable" => {
                let target = document.instrument_targets()[0].id.clone();
                f.operate(|doc| {
                    let edit = ArrangementEdit::SetEnabled {
                        target,
                        enabled: false,
                    };
                    ProjectOperation::Arrangement(doc.arrangement_patch(edit))
                });
            }
            _ => {
                let id = if case == "add" { "9" } else { "1" };
                let arguments = json!({"instrumentId": id, "changes": {"name": "Agent"}});
                let call = f.send("upsert_instrument", arguments);
                assert_eq!(f.result(call)["changed"], true);
            }
        }
        f.view.update(|_, cx| {
            let player = player.read(cx);
            assert!(player.elapsed().is_some(), "{case} {}", player.messages());
            player.take_gate_writes();
        });
        f.operate(|doc| {
            let channels = doc.mixer_snapshot().channels;
            let bus = channels.iter().find(|c| c.name == "Bus").unwrap();
            ProjectOperation::Mixer(doc.mixer_patch(MixerEdit::SetChannelGates {
                target: bus.id.clone(),
                muted: Some(true),
                solo: None,
            }))
        });
        let gates = f.view.update(|_, cx| player.read(cx).take_gate_writes());
        assert!(
            gates.iter().any(|vector| vector[bus] == 0),
            "{case} {gates:?}"
        );
    }
}

const MIXER: &str = include_str!("../../../../../rust/fixtures/scheduled-parameter-mixer.blue");

/// A project whose one instrument a live Orchestra can replace.
const LIVE: &str = include_str!("../../../../../rust/fixtures/scheduled-piano-roll.blue");

fn body(text: &str) -> Value {
    json!({"instrumentId": "1", "changes": {"text": text}})
}

#[gpui::test]
fn nothing_happens_before_yes_and_each_choice_lasts_as_it_says(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    f.view.simulate_accessibility_activation();
    f.view
        .simulate_resize(gpui::size(gpui::px(480.), gpui::px(420.)));
    f.view.run_until_parked();
    let title = f.summary()["title"].clone();

    let probe = crate::style::probe::Probe::start();
    let call = f.title("One");
    f.prompted();
    f.view
        .update(|window, _| probe.assert_dialog(window, "Allow MCP Client?", "permission-message"));
    probe.assert_permission_choices(&mut f.view, [DENY, ONCE, ALWAYS], "Allow Until MCP Stops");
    drop(probe);
    let messages = f.asked();
    assert_eq!(messages.len(), 2);
    for message in messages {
        assert_eq!(
            crate::style::probe::named_nodes(&mut f.view, gpui::Role::Label, &message).len(),
            1,
            "{message}"
        );
    }
    assert_eq!(f.summary()["title"], title);
    assert_eq!(f.undo_label(), None);
    // Escape is Don't Allow, and so is Return on the focused button.
    f.view.simulate_keystrokes("escape");
    assert_eq!(f.code(call), "ACCESS_DENIED");
    assert_eq!(f.summary()["title"], title);

    // Refused calls do not ask again for a while.
    let call = f.title("Two");
    assert_eq!(f.code(call), "ACCESS_DENIED");
    assert!(!f.open());
    f.pass(29);
    let call = f.title("Two");
    assert_eq!(f.code(call), "ACCESS_DENIED");
    f.pass(1);

    let call = f.title("Three");
    f.prompted();
    crate::test_support::press_key(&mut f.view, "enter");
    assert_eq!(f.code(call), "ACCESS_DENIED");
    f.pass(30);

    let call = f.title("Four");
    f.prompted();
    f.click(ONCE);
    assert_eq!(f.result(call)["changed"], true);
    assert_eq!(f.summary()["title"], "Four");

    let call = f.title("Five");
    f.prompted();
    f.click(ALWAYS);
    assert_eq!(f.result(call)["changed"], true);
    let call = f.title("Six");
    assert_eq!(f.result(call)["changed"], true);
    assert!(!f.open());

    // Only this permission was given.
    let call = f.stop();
    f.prompted();
    f.click(DENY);
    assert_eq!(f.code(call), "ACCESS_DENIED");

    // A stale receipt is refused without a question.
    f.view.cx.update(|cx| set(Permission::Edit, false, cx));
    let receipt = f.receipt();
    let stale = json!({"documentId": receipt["documentId"], "revision": 0, "stateId": "old"});
    let call = f.send_as(
        "set_project_properties",
        json!({"expected": stale, "changes": {"title": "Stale"}}),
    );
    assert_eq!(f.code(call), "CONFLICT");
    assert!(!f.open());
}

#[gpui::test]
fn silence_a_leaving_client_and_an_ended_run_or_project_refuse(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    let title = f.summary()["title"].clone();

    let call = f.title("Late");
    f.prompted();
    f.pass(59);
    assert!(f.open());
    f.pass(1);
    assert!(!f.open());
    assert_eq!(f.code(call), "ACCESS_DENIED");
    f.pass(30);

    let call = f.title("Gone");
    f.prompted();
    drop(call);
    f.pump("the prompt stayed", |view| {
        view.debug_bounds(DENY).is_none()
    });
    f.pass(30);

    // A grant ends with the server run.
    f.allow(Permission::Edit);
    f.view
        .update(|_, cx| set_enabled(Service::Mcp, false, None, cx));
    f.view
        .update(|_, cx| set_enabled(Service::Mcp, true, None, cx));
    f.view.run_until_parked();
    assert_eq!(f.view.update(|_, cx| allowed(cx)), [false; 3]);
    let call = f.title("Restarted");
    f.prompted();
    // Stopping the server with a prompt open closes it.
    f.view
        .update(|_, cx| set_enabled(Service::Mcp, false, None, cx));
    f.view.run_until_parked();
    assert!(!f.open());
    drop(call);
    f.view
        .update(|_, cx| set_enabled(Service::Mcp, true, None, cx));
    f.view.run_until_parked();

    // Rotating the key ends it too.
    f.allow(Permission::Edit);
    f.view.cx.update(rotate);
    f.view.run_until_parked();
    f.key = key(&mut f.view.cx);
    assert_eq!(f.view.update(|_, cx| allowed(cx)), [false; 3]);

    // Another project becoming active ends the grant and the prompt.
    f.allow(Permission::Playback);
    let call = f.title("Switched");
    f.prompted();
    let (_dir, other, mut view) = open_score_in_app(&mut f.view.cx, TARGETS, true);
    activate(&other, &mut view);
    assert_eq!(f.code(call), "ACCESS_DENIED");
    assert!(!f.open());
    assert_eq!(f.view.update(|_, cx| allowed(cx)), [false; 3]);
    assert_eq!(f.summary()["title"], title);
}

#[gpui::test]
fn lifecycle_shutdown_revokes_captured_flags_and_drains_pending_calls(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    f.allow(Permission::Render);
    let _prompt = f.stop();
    f.prompted();
    let _queued = f.title("Must not apply");
    f.held(2);
    let before = f.summary()["title"].clone();
    f.view.cx.update(|cx| {
        let flags = [Permission::Playback, Permission::Edit, Permission::Render]
            .map(|permission| crate::controls::permission::revoked(permission, cx));
        assert!(
            flags
                .iter()
                .all(|flag| !flag.load(std::sync::atomic::Ordering::Acquire))
        );
        crate::controls::shutdown(cx).detach();
        assert!(
            flags
                .iter()
                .all(|flag| flag.load(std::sync::atomic::Ordering::Acquire))
        );
        assert_eq!(allowed(cx), [false; 3]);
        assert_eq!(cx.global::<Services>().permissions.held(), 0);
    });
    f.view.run_until_parked();
    assert!(!f.open());
    assert_eq!(f.summary()["title"], before);
}

#[gpui::test]
fn waiting_calls_share_one_prompt_and_allow_once_covers_one(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    let first = f.stop();
    f.prompted();
    let second = f.stop();
    f.held(2);
    f.click(ONCE);
    assert_eq!(f.result(first)["status"], "already_stopped");
    // The second call asks for itself.
    f.prompted();
    let third = f.stop();
    f.held(2);
    f.click(DENY);
    assert_eq!(f.code(second), "ACCESS_DENIED");
    assert_eq!(f.code(third), "ACCESS_DENIED");
    assert!(!f.open());
    f.pass(30);

    let first = f.stop();
    f.prompted();
    let second = f.stop();
    // A call for another permission waits for its own question.
    let edit = f.title("Waiting");
    f.held(3);
    f.click(ALWAYS);
    assert_eq!(f.result(first)["status"], "already_stopped");
    assert_eq!(f.result(second)["status"], "already_stopped");
    f.prompted();
    let asked = f
        .view
        .update(|_, cx| cx.global::<Services>().permissions.asked.clone());
    assert!(asked[0].contains("Csound code"), "{asked:?}");
    f.click(ONCE);
    assert_eq!(f.result(edit)["changed"], true);
}

#[gpui::test]
fn the_prompt_bounds_and_escapes_what_a_client_calls_itself(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    let receipt = f.receipt();
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
        "name": "transport_stop", "arguments": {"expected": receipt}
    }})
    .to_string();
    let name = format!("Codex\n\u{202e}\"\u{ad}\u{e0041}{}", "x".repeat(100));
    let session: String = name.bytes().map(|byte| format!("{byte:02x}")).collect();
    let port = port(Service::Mcp, &mut f.view.cx).unwrap();
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    write!(
        stream,
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {}\r\nMcp-Session-Id: {session}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        f.key,
        body.len(),
    )
    .unwrap();
    f.prompted();
    let asked = f
        .view
        .update(|_, cx| cx.global::<Services>().permissions.asked.clone());
    let line = asked.last().unwrap();
    assert!(
        line.starts_with(
            "An MCP client with the self-reported name \"Codex\\u{a}\\u{202e}'\\u{ad}\\u{e0041}xxx"
        ) && line.contains("\u{2026}\" wants to"),
        "{line}"
    );
    assert!(
        line.len() < 200 && !line.contains(['\n', '\u{202e}', '\u{ad}', '\u{e0041}']),
        "{line}"
    );
    drop(stream);
}

#[gpui::test]
fn each_edit_is_one_undo_step_and_a_refused_one_changes_nothing(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    f.allow(Permission::Edit);
    let before = f.summary();
    let layer = json!({"layerGroupPath": [0], "layerIndex": 0, "objectIndex": 0});

    for (tool, arguments, label) in [
        (
            "upsert_instrument",
            json!({"instrumentId": "lead", "changes": {"name": "Lead", "enabled": false}}),
            "MCP: Add Instrument",
        ),
        (
            "update_instrument_code",
            json!({"instrumentId": "1", "changes": {"text": "a1 = 0", "globalSco": "f0 1"}}),
            "MCP: Update Instrument",
        ),
        (
            "update_score_object",
            json!({"locator": layer, "changes": {"name": "Moved", "start": 3, "duration": 5, "text": "i1 0 1"}}),
            "MCP: Update Score Object",
        ),
        (
            "set_project_properties",
            json!({"changes": {"title": "New", "ksmps": 16, "nchnls": 4}}),
            "MCP: Set Project Properties",
        ),
    ] {
        let old = f.receipt();
        let call = f.send(tool, arguments.clone());
        let result = f.result(call);
        assert_eq!(result["changed"], true, "{tool} {result}");
        assert_eq!(result["receipt"], f.receipt(), "{tool}");
        assert_eq!(f.undo_label(), Some(label), "{tool}");
        let after = f.summary();
        // The same change again changes nothing and adds no step.
        let call = f.send(tool, arguments.clone());
        assert_eq!(f.result(call)["changed"], false, "{tool}");
        // The receipt read before the edit is stale now.
        let mut stale = arguments.clone();
        stale["expected"] = old;
        let call = f.send_as(tool, stale);
        assert_eq!(f.code(call), "CONFLICT", "{tool}");
        // One Undo takes the whole call back, and Redo returns it.
        f.view.dispatch_action(crate::UndoProject);
        f.view.run_until_parked();
        assert_ne!(f.summary()["receipt"], after["receipt"], "{tool}");
        assert_ne!(f.undo_label(), Some(label), "{tool}");
        f.view.dispatch_action(crate::RedoProject);
        f.view.run_until_parked();
        assert_eq!(f.undo_label(), Some(label), "{tool}");
        let redone = f.summary();
        for key in ["title", "instruments", "soundLayers"] {
            assert_eq!(redone[key], after[key], "{tool} {key}");
        }
    }
    assert_eq!(f.summary()["instruments"][1]["name"], "Lead");
    for _ in 0..4 {
        f.view.dispatch_action(crate::UndoProject);
        f.view.run_until_parked();
    }
    for key in ["title", "instruments", "soundLayers"] {
        assert_eq!(f.summary()[key], before[key], "{key}");
    }

    let receipt = f.receipt();
    for (tool, arguments, code) in [
        (
            "upsert_instrument",
            json!({"instrumentId": "9", "changes": {"enabled": false}}),
            "INVALID_INPUT",
        ),
        (
            "update_instrument_code",
            json!({"instrumentId": "9", "changes": {"text": ""}}),
            "NOT_FOUND",
        ),
        (
            "update_instrument_code",
            json!({"instrumentId": "1", "changes": {"instrumentText": ""}}),
            "INVALID_INPUT",
        ),
        // The second field is refused after the first was applied to the copy.
        (
            "update_score_object",
            json!({"locator": layer, "changes": {"name": "Half", "text": "bad\u{0}"}}),
            "INVALID_INPUT",
        ),
        (
            "set_project_properties",
            json!({"changes": {"ksmps": 2147483647, "nchnls": 2}}),
            "INVALID_INPUT",
        ),
    ] {
        let call = f.send(tool, arguments);
        assert_eq!(f.code(call), code, "{tool}");
        assert_eq!(f.receipt(), receipt, "{tool}");
    }
}

#[gpui::test]
fn an_unapplied_editor_or_an_open_dialog_refuses_without_a_question(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    f.view.dispatch_action(crate::ShowProjectProperties);
    f.view.run_until_parked();
    f.click("project-properties-title");
    f.view.simulate_keystrokes(if cfg!(target_os = "macos") {
        "cmd-a"
    } else {
        "ctrl-a"
    });
    f.view.simulate_input("Typed by the user");
    f.view.run_until_parked();
    let call = f.title("Overwrite");
    assert_eq!(f.code(call), "BUSY");
    assert!(!f.open());
    f.allow(Permission::Edit);
    let call = f.title("Overwrite");
    assert_eq!(f.code(call), "BUSY");
    assert_eq!(f.undo_label(), None);

    let mut f = fixture(cx, SINE);
    f.view.update(|window, cx| {
        use gpui_kit::component::WindowExt as _;
        window.open_dialog(cx, |dialog, _, _| dialog.title("Working"));
    });
    let call = f.title("Behind a dialog");
    assert_eq!(f.code(call), "BUSY");
    assert!(!f.open());
}

#[gpui::test]
fn a_script_that_a_tool_changes_needs_permission_again(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    let shell = f.shell.clone();
    f.view.update(|window, cx| {
        let project = shell.read(cx).script_project().unwrap();
        project.update(cx, |editor, _| {
            editor.allow(ScriptKind::JavaScript, crate::project::Grant::Once);
            editor.allow(ScriptKind::Java, crate::project::Grant::Once);
        });
        let mut document = project.read(cx).history().unwrap().document().clone();
        let patch = document.arrangement_patch(ArrangementEdit::AddJavaScript {});
        let change = document
            .submit(ProjectOperation::Arrangement(patch))
            .unwrap()
            .unwrap();
        let applied = Applied {
            document,
            inverse: vec![change.inverse],
            kinds: vec![change.kind],
            label: "MCP: Update Instrument",
            silent: false,
        };
        shell.update(cx, |shell, cx| {
            shell.control_publish(applied, window, cx).unwrap();
        });
        let editor = project.read(cx);
        assert_eq!(editor.grant(ScriptKind::JavaScript), None);
        assert!(editor.grant(ScriptKind::Java).is_some());
        assert!(store::entries(cx).is_empty());
    });
}

#[gpui::test]
fn transport_runs_no_script_that_was_not_allowed_and_asks_nothing_more(cx: &mut TestAppContext) {
    let javascript = SINE.replace("GenericScore", "JavaScriptObject").replace(
        "<score>i1 0 2 440 0.2</score>",
        "<javaScriptCode>score = 'i1 0 2 440 0.2'</javaScriptCode>",
    );
    let mut f = fixture(cx, &javascript);
    f.allow(Permission::Edit);
    f.allow(Permission::Playback);
    let call = f.send("transport_play", json!({}));
    assert_eq!(f.code(call), "EXECUTION_REQUIRED");
    let shell = f.shell.clone();
    f.view.update(|_, cx| {
        let shell = shell.read(cx);
        assert!(!shell.script_prompt_open(cx));
        assert!(!shell.script_player().read(cx).active());
    });
    let call = f.stop();
    assert_eq!(f.result(call)["status"], "already_stopped");
}

#[gpui::test]
fn external_mcp_play_refuses_without_prompt_and_edit_revokes_grant(cx: &mut TestAppContext) {
    let external = SINE.replace("GenericScore", "External").replace(
        "<score>i1 0 2 440 0.2</score>",
        "<commandLine>cat $infile</commandLine><text>i1 0 2 440 0.2</text>",
    );
    let mut f = fixture(cx, &external);
    f.allow(Permission::Edit);
    f.allow(Permission::Playback);
    let call = f.send("transport_play", json!({}));
    assert_eq!(f.code(call), "EXECUTION_REQUIRED");
    let shell = f.shell.clone();
    f.view.update(|window, cx| {
        let shell_ref = shell.read(cx);
        assert!(!shell_ref.script_prompt_open(cx));
        assert!(!shell_ref.script_player().read(cx).active());

        // Now grant External Once and apply an MCP edit that changes the External command.
        let project = shell_ref.script_project().unwrap();
        project.update(cx, |editor, _| {
            editor.allow(ScriptKind::External, crate::project::Grant::Once);
            editor.allow(ScriptKind::JavaScript, crate::project::Grant::Once);
        });
        let mut document = project.read(cx).history().unwrap().document().clone();
        let target = document.keyed_score_timeline()[0].layers[0].objects[0]
            .key
            .to_opaque_id();
        let patch = document.sound_object_patch(
            target,
            blue_data::project::SoundObjectEdit::SetContent {
                content: blue_data::project::SoundObjectContent::External {
                    command_line: "tac $infile".into(),
                    score_text: "i1 0 2 440 0.2".into(),
                    syntax_type: "None".into(),
                },
            },
        );
        let change = document
            .submit(ProjectOperation::SoundObject(patch))
            .unwrap()
            .unwrap();
        let applied = Applied {
            document,
            inverse: vec![change.inverse],
            kinds: vec![change.kind],
            label: "MCP: Update External",
            silent: false,
        };
        shell.update(cx, |shell, cx| {
            shell.control_publish(applied, window, cx).unwrap();
        });
        let editor = project.read(cx);
        assert_eq!(editor.grant(ScriptKind::External), None);
        assert!(editor.grant(ScriptKind::JavaScript).is_some());
    });
}

#[gpui::test]
fn play_reports_an_engine_that_cannot_start(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    let missing = f.dir.path().join("no-engine").display().to_string();
    f.view.update(|_, cx| {
        crate::settings::save_control(|all| all.runtime.engine = missing, cx).unwrap();
    });
    f.allow(Permission::Playback);
    let mut call = f.send("transport_play", json!({}));
    // The answer waits on the engine, which the interface follows by timers.
    let mut answer = String::new();
    f.pump("no answer", |view| {
        view.executor().advance_clock(Duration::from_millis(25));
        call.read_to_string(&mut answer).is_ok()
    });
    assert!(answer.contains("ENGINE_UNAVAILABLE"), "{answer}");
}

fn render(f: &mut Fixture, filename: &str, destination: &str) -> TcpStream {
    f.send(
        "render_to_disk",
        json!({"filename": filename, "destination": destination}),
    )
}

#[gpui::test]
fn a_render_never_replaces_a_file_or_leaves_its_folder(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    let folder = f.dir.path().to_owned();
    std::fs::write(folder.join("kept.wav"), "kept").unwrap();
    let outside = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path().join("out.wav"), folder.join("link.wav")).unwrap();
    f.allow(Permission::Render);
    for name in ["kept.wav", "link.wav"] {
        if name == "link.wav" && !cfg!(unix) {
            continue;
        }
        let call = render(&mut f, name, "project");
        let result = f.result(call);
        assert_eq!(result["code"], "OUTPUT_REJECTED", "{name} {result}");
        assert!(
            result["message"]
                .as_str()
                .unwrap()
                .contains("already exists"),
            "{result}"
        );
        // The job's dialog stays until the user closes it.
        f.wait_offline_finished();
        let call = render(&mut f, "next.wav", "project");
        assert_eq!(f.code(call), "BUSY");
        f.dismiss_offline();
    }
    assert_eq!(
        std::fs::read_to_string(folder.join("kept.wav")).unwrap(),
        "kept"
    );
    assert!(!outside.path().join("out.wav").exists());

    // The folder that the user picks is held to the same rule.
    std::fs::write(outside.path().join("there.wav"), "there").unwrap();
    let call = render(&mut f, "there.wav", "choose");
    f.pump("no folder picker", |view| view.cx.did_prompt_for_paths());
    let picked = outside.path().to_owned();
    f.view.cx.simulate_path_prompt_response(|options| {
        assert!(options.directories && !options.files);
        Some(vec![picked])
    });
    assert_eq!(f.code(call), "OUTPUT_REJECTED");
    f.dismiss_offline();

    let call = render(&mut f, "none.wav", "choose");
    f.pump("no folder picker", |view| view.cx.did_prompt_for_paths());
    f.view.cx.simulate_path_prompt_response(|_| None);
    assert_eq!(f.code(call), "CANCELLED");

    // A fresh grant cannot revive an earlier picker.
    let call = render(&mut f, "late.wav", "choose");
    f.pump("no folder picker", |view| view.cx.did_prompt_for_paths());
    f.view.cx.update(|cx| set(Permission::Render, false, cx));
    f.view.cx.update(|cx| set(Permission::Render, true, cx));
    let picked = outside.path().to_owned();
    f.view
        .cx
        .simulate_path_prompt_response(|_| Some(vec![picked]));
    assert_eq!(f.code(call), "ACCESS_DENIED");
    assert!(!outside.path().join("late.wav").exists());
}

#[gpui::test]
fn a_render_needs_a_saved_folder_and_allowed_scripts(cx: &mut TestAppContext) {
    let javascript = SINE.replace("GenericScore", "JavaScriptObject").replace(
        "<score>i1 0 2 440 0.2</score>",
        "<javaScriptCode>score = 'i1 0 2 440 0.2'</javaScriptCode>",
    );
    let mut f = fixture(cx, &javascript);
    f.allow(Permission::Render);
    let call = render(&mut f, "scripted.wav", "project");
    assert_eq!(f.code(call), "EXECUTION_REQUIRED");
    let shell = f.shell.clone();
    f.view
        .update(|_, cx| assert!(!shell.read(cx).script_prompt_open(cx)));

    let (_dir, _, _) = prepare(cx);
    enable(Service::Mcp, cx);
    let (shell, mut view) =
        crate::test_support::open(cx, crate::project::ProjectEditor::untitled().into());
    activate(&shell, &mut view);
    f.key = key(cx);
    f.shell = shell;
    f.view = view;
    f.allow(Permission::Render);
    let call = render(&mut f, "unsaved.wav", "project");
    assert_eq!(f.code(call), "OUTPUT_REJECTED");
}

/// The whole job, with a real engine: publication, cancel and a changed
/// project.
#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH and Csound 7; writes disposable WAV files only"]
fn an_allowed_render_publishes_a_new_file_and_can_be_cancelled(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let mut f = fixture(cx, SINE);
    let folder = f.dir.path().to_owned();
    f.view.update(|_, cx| {
        let disk = crate::engine::offline::command::DiskOutput {
            open_command: "/no/such/program $outfile".into(),
            ..Default::default()
        };
        crate::settings::install_disk_output(disk, cx);
    });
    let call = render(&mut f, "mix.wav", "project");
    f.prompted();
    assert!(!folder.join("mix.wav").exists());
    f.click(ONCE);
    let result = f.result(call);
    let published = result["outputPath"]
        .as_str()
        .unwrap_or_else(|| panic!("{result}"));
    assert!(std::fs::metadata(published).unwrap().len() > 44);
    assert_eq!(result["receipt"], f.receipt());
    f.dismiss_offline();

    f.allow(Permission::Render);
    f.view.update(|_, cx| {
        crate::workbench::offline::cancel_before_publication(cx);
    });
    let call = render(&mut f, "cancelled.wav", "project");
    assert_eq!(f.code(call), "CANCELLED");
    assert!(!folder.join("cancelled.wav").exists());
}

#[gpui::test]
fn settings_allows_ahead_and_withdraws(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    let main = f.view.cx.windows();
    f.view.cx.update(crate::settings::show);
    f.view.run_until_parked();
    let window = f.view.cx.windows().into_iter().find(|w| !main.contains(w));
    let mut settings = VisualTestContext::from_window(window.unwrap(), &f.view.cx);
    settings.simulate_resize(gpui_kit::size(gpui_kit::px(1100.), gpui_kit::px(2000.)));
    let click = |view: &mut VisualTestContext, id: &'static str| {
        let at = view.debug_bounds(id).unwrap_or_else(|| panic!("{id}"));
        view.simulate_click(at.center(), Modifiers::default());
        view.run_until_parked();
    };
    click(&mut settings, "settings-mcp");

    click(&mut settings, "settings-mcp-edit");
    assert_eq!(f.view.cx.update(|cx| allowed(cx)), [true, false, false]);
    let asked = f.title("Allowed ahead");
    f.result(asked);
    assert!(!f.open());

    click(&mut settings, "settings-mcp-edit");
    assert_eq!(f.view.cx.update(|cx| allowed(cx)), [false; 3]);
    let asked = f.title("Withdrawn");
    f.prompted();
    f.click(DENY);
    assert_eq!(f.code(asked), "ACCESS_DENIED");
}

#[gpui::test]
fn a_code_edit_the_schedule_refuses_leaves_playback_running(cx: &mut TestAppContext) {
    // Writable controls: the pass has no live Orchestra.
    let mut f = fixture(cx, MIXER);
    f.allow(Permission::Edit);
    f.serve(false);
    let arguments = json!({"instrumentId": "1", "changes": {"instrumentText": "a1 = 0"}});
    assert!(f.edit_playing("update_instrument_code", arguments));

    // Permission to edit the project does not grant Apply to Audio, even
    // when this pass supports live replacement. Keep the note queue free.
    const PENDING: &str = "until Apply to Audio or the next Play";
    const LATER: &str = "cannot be applied";
    let mut f = fixture(cx, LIVE);
    f.allow(Permission::Edit);
    f.serve(true);
    let player = f.player();
    for n in 0..9 {
        let text = format!("aTone poscil p5, p4 + {n}\nouts aTone, aTone");
        let warning = f.warning_playing("update_instrument_code", body(&text));
        assert!(warning.contains(PENDING), "{n} {warning}");
        assert!(!warning.contains("sent to the running pass"), "{warning}");
        assert_eq!(f.pending(), 0);
        let doc = f.document();
        let row = doc.instrument_targets().remove(0);
        assert_eq!(row.text.as_deref(), Some(text.as_str()));
        f.view.update(|_, cx| {
            let player = player.read(cx);
            assert!(!player.orchestra_apply_busy());
            assert_eq!(
                player.orchestra_apply_status(&doc, &row.id, &text),
                crate::engine::OrchestraApplyStatus::Modified
            );
        });
    }
    for expected in 1..=8 {
        f.move_note();
        assert_eq!(f.pending(), expected);
    }
    f.move_note();
    assert_eq!(f.pending(), 8, "the scheduled queue stays bounded");
    let warning = f.warning_playing(
        "update_instrument_code",
        body("aTone poscil p5, p4\nouts aTone, aTone"),
    );
    assert!(warning.contains(PENDING), "{warning}");
    assert_eq!(f.pending(), 8);

    // What the worker would refuse is not sent to it.
    for (tool, arguments) in [
        (
            "update_instrument_code",
            body("aBlue poscil p5, p4\nouts aBlue, aBlue"),
        ),
        ("set_project_properties", json!({"changes": {"ksmps": 16}})),
        (
            "upsert_instrument",
            json!({"instrumentId": "9", "changes": {"name": "Second"}}),
        ),
    ] {
        let mut f = fixture(cx, LIVE);
        f.allow(Permission::Edit);
        f.serve(true);
        let first = f.warning_playing(tool, arguments);
        let message = if tool == "update_instrument_code" {
            PENDING
        } else {
            LATER
        };
        assert!(first.contains(message), "{tool} {first}");
        assert_eq!(f.pending(), 0, "{tool}");
        // A later eligible body cannot publish structural changes either.
        if tool == "update_instrument_code" {
            continue;
        }
        let warning = f.warning_playing(
            "update_instrument_code",
            body("aTone poscil p5, p4 + 1\nouts aTone, aTone"),
        );
        assert!(warning.contains(LATER), "{tool} {warning}");
        assert_eq!(f.pending(), 0, "{tool}");
    }

    // Names and notes make no sound.
    let mut f = fixture(cx, LIVE);
    f.allow(Permission::Edit);
    f.serve(true);
    let arguments = json!({"instrumentId": "1", "changes": {"name": "Renamed"}});
    assert!(!f.edit_playing("upsert_instrument", arguments));
    let arguments = json!({"changes": {"title": "Quiet", "notes": "n"}});
    assert!(!f.edit_playing("set_project_properties", arguments));
    assert!(f.edit_playing("set_project_properties", json!({"changes": {"ksmps": 16}})));
}

#[gpui::test]
fn an_edit_of_several_fields_keeps_the_schedule_in_step(cx: &mut TestAppContext) {
    let mut f = fixture(cx, MIXER);
    f.allow(Permission::Edit);
    f.serve(false);
    let locator = json!({"layerGroupPath": [0], "layerIndex": 0, "objectIndex": 0});
    let arguments = json!({"locator": locator, "changes": {"name": "Moved", "duration": 40}});
    assert!(f.edit_playing("update_score_object", arguments));
    f.move_note();
    assert_eq!(f.pending(), 1, "the next note move reaches the pass");
    let arguments = json!({"instrumentId": "7", "changes": {"name": "Seven", "enabled": false}});
    assert!(f.edit_playing("upsert_instrument", arguments));
    f.move_note();
    assert_eq!(f.pending(), 2);
    // Undo and Redo of such a step move one revision too.
    f.view.dispatch_action(crate::UndoProject);
    f.view.run_until_parked();
    let revision = f.receipt()["revision"].as_u64().unwrap();
    f.view.dispatch_action(crate::UndoProject);
    f.view.run_until_parked();
    assert_eq!(f.receipt()["revision"], revision + 1);
    f.view.dispatch_action(crate::RedoProject);
    f.view.run_until_parked();
    assert_eq!(f.receipt()["revision"], revision + 2);
}

#[gpui::test]
fn an_edit_during_preparation_lets_the_pass_start(cx: &mut TestAppContext) {
    let mut f = fixture(cx, MIXER);
    f.no_engine();
    f.allow(Permission::Edit);
    f.allow(Permission::Playback);
    let _play = f.prepare_play();
    let player = f.player();
    // Two edits while it compiles.
    let mut warnings = Vec::new();
    for ksmps in [16, 32] {
        let edit = f.send(
            "set_project_properties",
            json!({"changes": {"ksmps": ksmps}}),
        );
        let receipt = f.document().revision();
        let shell = f.shell.clone();
        f.spin("no edit", |cx| {
            let project = shell.read(cx).script_project().unwrap();
            let history = project.read(cx).history().unwrap();
            history.document().revision() != receipt
        });
        assert!(f.view.cx.read(|cx| player.read(cx).preparing()));
        warnings.push(edit);
    }
    assert!(f.started(), "the prepared pass was cancelled");
    for edit in warnings {
        let result = f.result(edit);
        assert!(
            result["warnings"][0]
                .as_str()
                .unwrap()
                .contains("next Play")
        );
    }
    // The pass knows the revision that it has to follow.
    f.view
        .update(|_, cx| player.update(cx, |player, _| player.serve_test_schedule(false)));
    f.move_note();
    assert_eq!(f.pending(), 1);
}

#[gpui::test]
fn a_join_answers_what_the_engine_did(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    f.allow(Permission::Playback);
    let document = f.document();
    let player = f.player();
    let install = |f: &mut Fixture, document: &ProjectDocument| {
        f.view.update(|_, cx| {
            player.update(cx, |player, _| {
                let (jobs, status) =
                    player.install_test_clips_launcher(document, true, false, 44100., 64, vec![1]);
                status.lock().unwrap().score_end = Some(16.);
                player.poll_test_server();
                (jobs, status)
            })
        })
    };

    // A run of another revision refuses at once, without an alert.
    let mut other = ProjectDocument::default();
    assert!(other.load_xml(SINE, "other.blue", "other").ok);
    let _run = install(&mut f, &other);
    let call = f.send("transport_play", json!({}));
    assert_eq!(f.code(call), "ENGINE_UNAVAILABLE");
    assert!(f.view.cx.pending_prompt().is_none());

    for (applied, expected) in [(false, "ENGINE_UNAVAILABLE"), (true, "started")] {
        let (jobs, status) = install(&mut f, &document);
        let call = f.send("transport_play", json!({}));
        let mut request = None;
        f.spin("no join", |_| {
            request = jobs.try_recv().ok().map(|job| job.1);
            request.is_some()
        });
        let request = request.expect("the join");
        status
            .lock()
            .unwrap()
            .results
            .push(crate::engine::LauncherResult {
                request,
                native_id: None,
                code: if applied {
                    ClipResultCode::Applied
                } else {
                    ClipResultCode::Rejected
                },
                message: None,
            });
        f.view
            .update(|_, cx| player.update(cx, |player, _| player.poll_test_server()));
        f.view.executor().advance_clock(Duration::from_millis(25));
        let result = f.result(call);
        assert_eq!(result[if applied { "status" } else { "code" }], expected);
    }

    // The Score that already sounds beside Clips plays on.
    let (_jobs, status) = install(&mut f, &document);
    let set = |f: &mut Fixture, participating: bool| {
        status.lock().unwrap().state = Some(std::sync::Arc::new(ClipSessionState {
            frame: 0,
            run_token: 1,
            beat: 0.,
            pass: 0,
            applied_revision: document.revision(),
            applied_wire_revision: u64::from(document.revision()) + 1,
            limits: blue_host::engine::ClipLimits::default(),
            retained_clips: vec![],
            commands_in_flight: false,
            sample_rate: 44100.,
            ksmps: 64,
            transport: ScheduledTransport::Parked,
            score_participating: participating,
            audition_active: false,
            loop_range: None,
            tracks: vec![],
            results: vec![],
            effects: vec![],
            output: vec![],
            meters: None,
            meters_unavailable: false,
        }));
        f.view
            .update(|_, cx| player.update(cx, |player, _| player.poll_test_server()));
    };
    set(&mut f, true);
    let call = f.send("transport_play", json!({}));
    assert_eq!(f.result(call)["status"], "already_playing");
    // Project Audio that only waits plays nothing.
    set(&mut f, false);
    let call = f.stop();
    assert_eq!(f.result(call)["status"], "already_stopped");
}

#[gpui::test]
fn the_prompts_say_what_code_can_do(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    let call = f.title("One");
    f.prompted();
    let asked = f.asked();
    assert!(asked[0].contains("Csound code"), "{asked:?}");
    f.click(ONCE);
    assert_eq!(f.result(call)["changed"], true);
    // The edit that was allowed once stays in the project.
    let call = f.stop();
    f.prompted();
    assert_eq!(f.asked()[0], crate::controls::RUN_WARNING);
    f.click(DENY);
    assert_eq!(f.code(call), "ACCESS_DENIED");

    let call = render(&mut f, "mix.wav", "project");
    f.prompted();
    let asked = f.asked();
    assert_eq!(asked[0], crate::controls::RUN_WARNING);
    assert!(
        asked[1].contains("to a new file \"mix.wav\" in the project folder"),
        "{asked:?}"
    );
    f.click(DENY);
    assert_eq!(f.code(call), "ACCESS_DENIED");
    f.pass(30);
    let call = render(&mut f, "mix.wav", "choose");
    f.prompted();
    assert!(f.asked()[1].contains("in a folder that you pick"));
    f.click(DENY);
    assert_eq!(f.code(call), "ACCESS_DENIED");
}

#[gpui::test]
fn play_that_loses_its_permission_or_project_does_not_start(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    f.no_engine();
    for end in ["withdraw", "stop", "switch"] {
        // Opening parks, which would finish a preparation.
        let mut switched = (end == "switch").then(|| {
            let opened = open_score_in_app(&mut f.view.cx, TARGETS, true);
            let shell = f.shell.clone();
            activate(&shell, &mut f.view);
            opened
        });
        f.allow(Permission::Playback);
        let call = f.prepare_play();
        match end {
            "withdraw" => f.view.cx.update(|cx| set(Permission::Playback, false, cx)),
            "stop" => f
                .view
                .cx
                .update(|cx| set_enabled(Service::Mcp, false, None, cx)),
            _ => {
                let (_, other, view) = switched.as_mut().unwrap();
                activate(other, view);
            }
        }
        assert!(!f.started(), "{end}");
        if end == "stop" {
            f.view
                .update(|_, cx| set_enabled(Service::Mcp, true, None, cx));
            f.view.run_until_parked();
        } else {
            f.view.executor().advance_clock(Duration::from_millis(25));
            assert_eq!(f.code(call), "ACCESS_DENIED", "{end}");
        }
        if switched.is_some() {
            let shell = f.shell.clone();
            activate(&shell, &mut f.view);
        }
    }
    // A call that was allowed once may still start.
    let call = f.send("transport_play", json!({}));
    f.prompted();
    f.click(ONCE);
    assert!(f.started());
    drop(call);
}

#[gpui::test]
fn a_render_that_loses_its_permission_or_project_publishes_nothing(cx: &mut TestAppContext) {
    for end in ["withdraw", "switch"] {
        let mut f = fixture(cx, SINE);
        f.allow(Permission::Render);
        let release = f.view.cx.update(crate::workbench::offline::hold_next_job);
        let call = render(&mut f, "never.wav", "project");
        f.pump("no job", |view| {
            view.debug_bounds("offline-dismiss").is_some()
        });
        if end == "withdraw" {
            f.view.cx.update(|cx| set(Permission::Render, false, cx));
        } else {
            let (_dir, other, mut view) = open_score_in_app(&mut f.view.cx, TARGETS, true);
            activate(&other, &mut view);
        }
        drop(release);
        assert_eq!(f.code(call), "ACCESS_DENIED", "{end}");
        assert!(!f.dir.path().join("never.wav").exists());
    }
}

#[gpui::test]
fn disk_advanced_settings_refuse_a_render(cx: &mut TestAppContext) {
    let advanced = SINE.replace(
        "<useAudioOut>",
        "<diskAdvancedSettings>-b1024</diskAdvancedSettings><useAudioOut>",
    );
    let mut f = fixture(cx, &advanced);
    f.allow(Permission::Render);
    let call = render(&mut f, "mix.wav", "project");
    assert_eq!(f.code(call), "UNSUPPORTED_CONTENT");
}

#[gpui::test]
fn property_and_object_changes_follow_electron(cx: &mut TestAppContext) {
    let odd = SINE
        .replace("<ksmps>64</ksmps>", "<ksmps>abc</ksmps>")
        .replace(
            "</soundLayer>",
            "<soundObject type=\"blue.soundObject.Instance\"><startTime type=\"BEATS\"><csoundBeats>2</csoundBeats></startTime><subjectiveDuration type=\"BEATS\"><csoundBeats>2</csoundBeats></subjectiveDuration><soundObjectReference soundObjectLibraryID=\"null\"/></soundObject></soundLayer>",
        );
    let mut f = fixture(cx, &odd);
    f.allow(Permission::Edit);
    let call = f.send("set_project_properties", json!({"changes": {"nchnls": 4}}));
    assert_eq!(f.code(call), "INVALID_INPUT");
    let arguments = json!({"changes": {"sampleRate": 48000.0, "ksmps": 16.0}});
    let call = f.send("set_project_properties", arguments);
    assert_eq!(f.result(call)["changed"], true);

    let object = |index, changes: Value| {
        json!({
            "locator": {"layerGroupPath": [0], "layerIndex": 0, "objectIndex": index},
            "changes": changes,
        })
    };
    let call = f.send(
        "update_score_object",
        object(0, json!({"name": "Sine Phrase"})),
    );
    assert_eq!(f.result(call)["changed"], false);
    let call = f.send("update_score_object", object(1, json!({"start": 6})));
    assert_eq!(f.result(call)["changed"], true);
    let document = f.document();
    let entries = document.score_layer_entries(&[0], 0, 8).unwrap();
    assert_eq!(entries[1].start_beat, 6.);
}

#[gpui::test]
fn an_audio_clip_takes_a_new_duration(cx: &mut TestAppContext) {
    let mut f = fixture(cx, crate::test_support::TRACK_MEDIA);
    // Editing clip placement does not require access to the backing audio.
    assert!(f.view.pending_prompt().unwrap().0.contains("local audio"));
    f.view.simulate_prompt_answer("Cancel");
    f.view.run_until_parked();
    f.allow(Permission::Edit);
    let document = f.document();
    let path = (0..document.score_timeline().len())
        .find(|&group| {
            document
                .score_layer_entries(&[group], 0, 8)
                .is_ok_and(|entries| entries.iter().any(|e| e.kind.ends_with("AudioClip")))
        })
        .expect("an audio clip");
    let locator = json!({"layerGroupPath": [path], "layerIndex": 0, "objectIndex": 0});
    let call = f.send(
        "update_score_object",
        json!({"locator": locator, "changes": {"duration": 0.5}}),
    );
    assert_eq!(f.result(call)["changed"], true);
    let document = f.document();
    let entries = document.score_layer_entries(&[path], 0, 8).unwrap();
    assert_eq!(entries[0].duration_beats, 0.5);
}

#[gpui::test]
fn a_client_that_leaves_cancels_its_play_and_render(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    f.no_engine();
    f.allow(Permission::Playback);
    let player = f.player();
    drop(f.prepare_play());
    f.spin("the client is still there", |cx| {
        !player.read(cx).score_allowed()
    });
    assert!(!f.started());

    f.allow(Permission::Render);
    let release = f.view.cx.update(crate::workbench::offline::hold_next_job);
    let call = render(&mut f, "never.wav", "project");
    f.pump("no job", |view| {
        view.debug_bounds("offline-dismiss").is_some()
    });
    drop(call);
    let shell = f.shell.clone();
    f.spin("the client is still there", |cx| {
        !shell.read(cx).render_allowed()
    });
    drop(release);
    f.pump("the job did not finish", |view| {
        view.executor().advance_clock(Duration::from_millis(75));
        view.update(|_, cx| crate::workbench::offline::idle(cx))
    });
    assert!(!f.dir.path().join("never.wav").exists());
}

#[gpui::test]
#[ignore = "requires BLUE_ENGINE_PATH, BLUE_ZMQ_LIBRARY and Csound 7, paced null audio only"]
fn play_and_stop_answer_what_the_engine_did(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let mut f = fixture(cx, MIXER);
    let player = f.player();
    let pcm = f.dir.path().join("out.pcm");
    f.view
        .update(|_, cx| player.update(cx, |p, _| p.test_capture_path = Some(pcm)));
    f.allow(Permission::Playback);
    f.allow(Permission::Edit);
    // An edit made while preparing lets the pass start.
    let play = f.prepare_play();
    let edit = f.send(
        "set_project_properties",
        json!({"changes": {"ksmps": 16, "nchnls": 2, "title": "Renamed"}}),
    );
    let revision = f.document().revision();
    let shell = f.shell.clone();
    f.spin("no edit", |cx| {
        let project = shell.read(cx).script_project().unwrap();
        let history = project.read(cx).history().unwrap();
        history.document().revision() != revision
    });
    assert!(f.view.cx.read(|cx| player.read(cx).preparing()));
    f.pump("the pass did not start", |view| {
        view.executor().advance_clock(Duration::from_millis(25));
        view.update(|_, cx| {
            let player = player.read(cx);
            assert!(!player.failed, "{:?}", player.failure());
            player.elapsed().is_some()
        })
    });
    let edited = f.result(edit);
    assert_eq!(edited["changed"], true, "{edited}");
    assert_eq!(f.result(play)["status"], "started");
    // The started pass knows about that edit, so the window still works.
    f.move_note();
    f.view.run_until_parked();
    f.view.update(|_, cx| {
        let player = player.read(cx);
        assert!(player.active() && !player.failed, "{:?}", player.failure());
    });
    for (tool, status) in [
        ("transport_play", "already_playing"),
        ("transport_stop", "stopped"),
        ("transport_stop", "already_stopped"),
    ] {
        let call = f.send(tool, json!({}));
        assert_eq!(f.result(call)["status"], status);
    }
}

/// An installed Clips run that the Score can join.
fn joinable(f: &mut Fixture) -> (Receiver<TestJob>, Arc<Mutex<LauncherStatus>>) {
    let document = f.document();
    let player = f.player();
    f.view.update(|_, cx| {
        player.update(cx, |player, _| {
            let (jobs, status) =
                player.install_test_clips_launcher(&document, true, false, 44100., 64, vec![1]);
            status.lock().unwrap().score_end = Some(16.);
            player.poll_test_server();
            (jobs, status)
        })
    })
}

fn taken(f: &mut Fixture, jobs: &Receiver<TestJob>) -> TestJob {
    let mut job = None;
    f.spin("no join", |_| {
        job = jobs.try_recv().ok();
        job.is_some()
    });
    job.unwrap()
}

#[gpui::test]
fn a_waiting_join_is_given_up_with_its_permission(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    for end in ["withdraw", "stop", "switch", "leave"] {
        // Opening parks, which would let the call run on.
        let mut other = (end == "switch").then(|| {
            let opened = open_score_in_app(&mut f.view.cx, TARGETS, true);
            let shell = f.shell.clone();
            activate(&shell, &mut f.view);
            opened
        });
        f.allow(Permission::Playback);
        let (jobs, _) = joinable(&mut f);
        let call = f.send("transport_play", json!({}));
        let job = taken(&mut f, &jobs);
        let recall = job.2.expect("a join that can be recalled");
        let mut call = Some(call);
        match end {
            "withdraw" => f.view.cx.update(|cx| set(Permission::Playback, false, cx)),
            "stop" => f
                .view
                .cx
                .update(|cx| set_enabled(Service::Mcp, false, None, cx)),
            "switch" => {
                let (_, shell, view) = other.as_mut().unwrap();
                activate(shell, view);
            }
            _ => drop(call.take()),
        }
        if end == "leave" {
            f.spin("the join is still wanted", |_| !recall.wanted());
        }
        assert!(!recall.send(), "{end}: the engine must not get it");
        if end == "stop" {
            f.view
                .update(|_, cx| set_enabled(Service::Mcp, true, None, cx));
            f.view.run_until_parked();
        } else if let Some(call) = call {
            f.view.executor().advance_clock(Duration::from_millis(25));
            assert_eq!(f.code(call), "ACCESS_DENIED", "{end}");
        }
        if other.is_some() {
            let shell = f.shell.clone();
            activate(&shell, &mut f.view);
        }
        let player = f.player();
        f.view.update(|_, cx| {
            player.update(cx, |player, _| player.stop());
        });
    }

    // What the engine already has cannot be taken back.
    f.allow(Permission::Playback);
    let (jobs, status) = joinable(&mut f);
    let call = f.send("transport_play", json!({}));
    let job = taken(&mut f, &jobs);
    assert!(job.2.expect("a recall").send());
    f.view.cx.update(|cx| set(Permission::Playback, false, cx));
    f.view.executor().advance_clock(Duration::from_millis(25));
    f.view.run_until_parked();
    let player = f.player();
    status
        .lock()
        .unwrap()
        .results
        .push(crate::engine::LauncherResult {
            request: job.1,
            native_id: None,
            code: ClipResultCode::Applied,
            message: None,
        });
    f.view
        .update(|_, cx| player.update(cx, |player, _| player.poll_test_server()));
    f.view.executor().advance_clock(Duration::from_millis(25));
    assert_eq!(f.result(call)["status"], "started");
}

#[gpui::test]
fn an_audition_is_not_the_score(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    f.allow(Permission::Playback);
    let player = f.player();
    // A Test or a detached audition, which is no Score pass.
    f.view
        .update(|_, cx| player.update(cx, |player, _| player.set_test_pass(0.5)));
    let call = f.send("transport_play", json!({}));
    assert_eq!(f.code(call), "BUSY");
}

#[gpui::test]
fn only_an_audible_edit_while_preparing_gives_a_notice(cx: &mut TestAppContext) {
    for (changes, notice) in [
        (json!({"title": "Quiet", "notes": "n"}), false),
        (json!({"ksmps": 16}), true),
    ] {
        let mut f = fixture(cx, MIXER);
        f.no_engine();
        f.allow(Permission::Edit);
        f.allow(Permission::Playback);
        let _play = f.prepare_play();
        let player = f.player();
        let revision = f.document().revision();
        let _edit = f.send("set_project_properties", json!({"changes": changes}));
        let shell = f.shell.clone();
        f.spin("no edit", |cx| {
            let project = shell.read(cx).script_project().unwrap();
            let history = project.read(cx).history().unwrap();
            history.document().revision() != revision
        });
        assert!(f.started());
        let messages = f
            .view
            .update(|_, cx| player.update(cx, |player, _| player.test_log()));
        assert_eq!(messages.contains("cannot be applied"), notice, "{messages}");
    }
}

#[gpui::test]
fn saving_under_a_new_name_keeps_the_warning(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    f.allow(Permission::Edit);
    let call = f.title("Changed");
    assert_eq!(f.result(call)["changed"], true);
    let copy = f.dir.path().join("copy.blue");
    f.view.dispatch_action(crate::SaveAsProject);
    f.view.run_until_parked();
    f.view.simulate_new_path_selection(|_| Some(copy.clone()));
    f.view.run_until_parked();
    assert!(copy.exists());
    let key = copy.display().to_string();
    let kept = f.view.cx.read(|cx| {
        let edited = &cx.global::<Services>().edited;
        edited.iter().any(|path| path.ends_with("copy.blue"))
    });
    assert!(kept, "{key}");
}

#[gpui::test]
fn play_compiles_waiting_audio_again_after_an_edit(cx: &mut TestAppContext) {
    let mut f = fixture(cx, SINE);
    f.no_engine();
    f.allow(Permission::Playback);
    let document = f.document();
    let player = f.player();
    let jobs = f.view.update(|_, cx| {
        player.update(cx, |player, _| {
            let (jobs, status) =
                player.install_test_clips_launcher(&document, true, false, 44100., 64, vec![1]);
            status.lock().unwrap().score_end = Some(16.);
            player.poll_test_server();
            jobs
        })
    });
    let edit = ArrangementEdit::Add {};
    let operation = ProjectOperation::Arrangement(document.arrangement_patch(edit));
    let shell = f.shell.clone();
    f.view.update(|window, cx| {
        assert!(shell.update(cx, |shell, cx| shell.script_edit(operation, window, cx)));
    });
    let _call = f.send("transport_play", json!({}));
    // The waiting session is replaced rather than joined.
    f.spin("joined the old session", |_| {
        matches!(
            jobs.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Disconnected)
        )
    });
}

/// Ask for Play on waiting Project Audio that must be compiled again, have
/// the new session refuse the Score, and run `then` before the Score starts.
/// Returns the one answer.
fn play_of_a_refused_score(cx: &mut TestAppContext, then: fn(&mut Fixture)) -> String {
    let mut f = fixture(cx, SINE);
    let missing = f.dir.path().join("no-engine").display().to_string();
    f.view.update(|_, cx| {
        crate::settings::save_control(|all| all.runtime.engine = missing, cx).unwrap();
    });
    f.allow(Permission::Playback);
    let (document, player, shell) = (f.document(), f.player(), f.shell.clone());
    f.view.update(|_, cx| {
        player.update(cx, |player, cx| {
            let (_, status) =
                player.install_test_clips_launcher(&document, true, false, 48_000., 64, vec![]);
            status.lock().unwrap().score_end = Some(16.);
            player.poll_test_server();
            cx.notify();
        })
    });
    let patch = document.arrangement_patch(ArrangementEdit::Add {});
    f.view.update(|window, cx| {
        let operation = ProjectOperation::Arrangement(patch);
        assert!(shell.update(cx, |shell, cx| shell.script_edit(operation, window, cx)));
    });
    let old = f
        .view
        .cx
        .read(|cx| player.read(cx).clips_status().unwrap().run);
    // spin holds back GPUI tasks, not the restarted launcher's OS thread.
    // Keep that worker from failing on the missing engine before we inject
    // the refusal and the workbench hands Play to the ordinary pass.
    let generation = f.view.cx.read(|cx| player.read(cx).generation.clone());
    let held = generation.lock().unwrap();
    let mut call = f.send("transport_play", json!({}));
    let mut run = old;
    f.spin("not compiled again", |cx| {
        run = player.read(cx).clips_status().unwrap().run;
        run != old
    });
    f.view.update(|_, cx| {
        player.update(cx, |player, cx| {
            player.refuse_test_score("No events.");
            cx.notify();
        })
    });
    f.view
        .cx
        .read(|cx| assert!(player.read(cx).replaced_by(run).is_some()));
    then(&mut f);
    drop(held);
    let mut answer = String::new();
    f.pump("no answer", |view| {
        view.executor().advance_clock(Duration::from_millis(25));
        call.read_to_string(&mut answer).is_ok()
    });
    assert_eq!(answer.matches("HTTP/1.1").count(), 1, "{answer}");
    f.view.run_until_parked();
    answer
}

#[gpui::test]
fn play_answers_from_the_ordinary_pass_when_the_score_is_refused(cx: &mut TestAppContext) {
    let answer = play_of_a_refused_score(cx, |_| {});
    // What the pass that replaced the join says, not the refusal.
    assert!(answer.contains("no-engine"), "{answer}");
}

#[gpui::test]
fn play_is_answered_when_permission_ends_before_the_ordinary_pass(cx: &mut TestAppContext) {
    let answer = play_of_a_refused_score(cx, |f| {
        let player = f.player();
        f.view.cx.update(|cx| {
            assert!(player.read(cx).score_allowed());
            set(Permission::Playback, false, cx);
            // The ordinary pass must already own the original permission
            // without polling the pending MCP response first.
            assert!(!player.read(cx).score_allowed());
        });
    });
    assert!(answer.contains("ACCESS_DENIED"), "{answer}");
}
